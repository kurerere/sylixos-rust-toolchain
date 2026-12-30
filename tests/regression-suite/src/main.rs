#![feature(float_gamma)]

use std::alloc::{alloc, alloc_zeroed, dealloc, realloc, Layout};
use std::collections::BTreeSet;
use std::env;
use std::ffi::{c_char, c_int, CString};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::mem::{self, MaybeUninit};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::symlink;
use std::os::unix::net::{UnixListener, UnixStream as StdUnixStream};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

use mio::net::UnixStream as MioUnixStream;
use mio::{Events, Interest, Poll, Token};
use nix::errno::Errno;
use nix::fcntl::OFlag;
use nix::sys::signal::Signal;
use nix::sys::socket::{accept4 as nix_accept4, socket as nix_socket, socketpair as nix_socketpair, AddressFamily as NixAddressFamily, SockFlag as NixSockFlag, SockType as NixSockType};
use nix::sys::termios::{InputFlags, LocalFlags, OutputFlags};
use nix::sys::wait::WaitStatus as NixWaitStatus;
use nix::unistd::{pipe2 as nix_pipe2, Pid};
use rustix::event::{eventfd, EventfdFlags};
use rustix::net::{
    accept as rx_accept, accept_with as rx_accept_with, acceptfrom as rx_acceptfrom,
    acceptfrom_with as rx_acceptfrom_with, socket_with as rx_socket_with,
    socketpair as rx_socketpair, AddressFamily as RxAddressFamily, SocketFlags as RxSocketFlags,
    SocketType as RxSocketType,
};
use rustix::pipe::{pipe_with as rx_pipe_with, PipeFlags};
use rustix::process::WaitStatus as RxWaitStatus;
use socket2::{Domain, SockAddr, Socket, Type};

extern "C" {
    fn reg_atomic_add_test(init: c_int, delta: c_int) -> c_int;
    fn reg_regex_match_test(pattern: *const c_char, text: *const c_char) -> c_int;
}

struct CleanupPath(PathBuf);

impl Drop for CleanupPath {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_file(&self.0);
    }
}

fn temp_path(tag: &str) -> PathBuf {
    PathBuf::from(format!("/tmp/reg_{}_{}", tag, std::process::id()))
}

fn get_fl(fd: c_int) -> c_int {
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    assert!(flags >= 0, "fcntl(F_GETFL) failed for fd={fd}");
    flags
}

fn get_fd_flags(fd: c_int) -> c_int {
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    assert!(flags >= 0, "fcntl(F_GETFD) failed for fd={fd}");
    flags
}

fn set_nonblock(fd: c_int) {
    let cur = get_fl(fd);
    let rc = unsafe { libc::fcntl(fd, libc::F_SETFL, cur | libc::O_NONBLOCK) };
    assert_eq!(rc, 0, "fcntl(F_SETFL, O_NONBLOCK) failed for fd={fd}");
}

fn fill_pattern(slice: &mut [u8], seed: u8) {
    for (i, b) in slice.iter_mut().enumerate() {
        *b = seed.wrapping_add((i & 0xff) as u8).wrapping_mul(37);
    }
}

fn verify_pattern(slice: &[u8], seed: u8) {
    for (i, &b) in slice.iter().enumerate() {
        let expected = seed.wrapping_add((i & 0xff) as u8).wrapping_mul(37);
        assert_eq!(b, expected, "pattern mismatch at byte {i}");
    }
}

fn run_alloc_matrix_worker(seed_base: u8) {
    const ALIGNS: &[usize] = &[1, 2, 4, 8, 16, 32, 64, 4096, 131072];
    const SIZES: &[usize] = &[1, 7, 16, 64, 4096, 163840];
    const MMAP_GROW_SIZE: usize = 163840;
    const SHRINK_SIZE: usize = 64;

    for (ai, &align) in ALIGNS.iter().enumerate() {
        for (si, &size) in SIZES.iter().enumerate() {
            let seed = seed_base.wrapping_add((ai as u8).wrapping_mul(13)).wrapping_add(si as u8);
            let layout = Layout::from_size_align(size, align).expect("layout");

            unsafe {
                let zp = alloc_zeroed(layout);
                assert!(!zp.is_null());
                assert_eq!((zp as usize) % align, 0, "alloc_zeroed align={align} size={size}");
                let zslice = std::slice::from_raw_parts(zp, size);
                let check_len = size.min(4096);
                assert!(zslice[..check_len].iter().all(|&b| b == 0));
                if size > check_len {
                    assert!(zslice[size - 64..].iter().all(|&b| b == 0));
                }
                dealloc(zp, layout);

                let p = alloc(layout);
                assert!(!p.is_null());
                assert_eq!((p as usize) % align, 0, "alloc align={align} size={size}");
                fill_pattern(std::slice::from_raw_parts_mut(p, size), seed);
                verify_pattern(std::slice::from_raw_parts(p, size), seed);

                let mid_size = if size < MMAP_GROW_SIZE { MMAP_GROW_SIZE } else { SHRINK_SIZE };
                let preserved_mid = size.min(mid_size);
                let p2 = realloc(p, layout, mid_size);
                assert!(!p2.is_null());
                assert_eq!((p2 as usize) % align, 0, "realloc1 align={align} size={mid_size}");
                verify_pattern(std::slice::from_raw_parts(p2, preserved_mid), seed);
                if mid_size > size {
                    fill_pattern(std::slice::from_raw_parts_mut(p2, mid_size), seed.wrapping_add(3));
                }
                let mid_seed = if mid_size > size { seed.wrapping_add(3) } else { seed };
                let mid_layout = Layout::from_size_align(mid_size, align).expect("mid_layout");

                let final_size = if mid_size == MMAP_GROW_SIZE { size.min(SHRINK_SIZE).max(1) } else { MMAP_GROW_SIZE };
                let preserved_final = mid_size.min(final_size);
                let p3 = realloc(p2, mid_layout, final_size);
                assert!(!p3.is_null());
                assert_eq!((p3 as usize) % align, 0, "realloc2 align={align} size={final_size}");
                verify_pattern(std::slice::from_raw_parts(p3, preserved_final), mid_seed);
                let final_layout = Layout::from_size_align(final_size, align).expect("final_layout");
                dealloc(p3, final_layout);
            }
        }
    }
}

fn check_alloc_matrix() {
    run_alloc_matrix_worker(1);
    let mut handles = Vec::new();
    for tid in 0..6u8 {
        handles.push(thread::spawn(move || run_alloc_matrix_worker(tid.wrapping_mul(29).wrapping_add(7))));
    }
    for h in handles {
        h.join().expect("alloc worker join");
    }
    println!("[PASS] alloc_matrix");
}

fn set_errno(val: c_int) {
    unsafe {
        *libc::__errno() = val;
    }
}

fn get_errno() -> c_int {
    unsafe { *libc::__errno() }
}

fn check_gamma_and_errno() {
    let p_zero_64 = (0.0f64).gamma();
    assert!(p_zero_64.is_infinite() && p_zero_64.is_sign_positive());
    let n_zero_64 = (-0.0f64).gamma();
    assert!(n_zero_64.is_infinite() && n_zero_64.is_sign_negative());
    assert!((-1.0f64).gamma().is_nan());
    assert!((-2.0f64).gamma().is_nan());
    assert!(f64::NEG_INFINITY.gamma().is_nan());
    let p_inf_64 = f64::INFINITY.gamma();
    assert!(p_inf_64.is_infinite() && p_inf_64.is_sign_positive());
    assert!(f64::NAN.gamma().is_nan());

    let sqrt_pi_64 = std::f64::consts::PI.sqrt();
    let finite_64: &[(f64, f64)] = &[
        (1.0, 1.0),
        (2.0, 1.0),
        (3.0, 2.0),
        (4.0, 6.0),
        (5.0, 24.0),
        (0.5, sqrt_pi_64),
        (-0.5, -2.0 * sqrt_pi_64),
        (-1.5, (4.0 / 3.0) * sqrt_pi_64),
    ];
    for &(x, expected) in finite_64 {
        set_errno(0);
        let y = x.gamma();
        assert_eq!(get_errno(), 0, "tgamma({x}) dirtied errno");
        assert!((y - expected).abs() <= 1e-10, "tgamma({x}) = {y}, expected {expected}");
    }

    let p_zero_32 = (0.0f32).gamma();
    assert!(p_zero_32.is_infinite() && p_zero_32.is_sign_positive());
    let n_zero_32 = (-0.0f32).gamma();
    assert!(n_zero_32.is_infinite() && n_zero_32.is_sign_negative());
    assert!((-1.0f32).gamma().is_nan());
    assert!((-2.0f32).gamma().is_nan());
    assert!(f32::NEG_INFINITY.gamma().is_nan());
    let p_inf_32 = f32::INFINITY.gamma();
    assert!(p_inf_32.is_infinite() && p_inf_32.is_sign_positive());
    assert!(f32::NAN.gamma().is_nan());

    let sqrt_pi_32 = std::f32::consts::PI.sqrt();
    let finite_32: &[(f32, f32)] = &[
        (1.0, 1.0),
        (2.0, 1.0),
        (3.0, 2.0),
        (4.0, 6.0),
        (5.0, 24.0),
        (0.5, sqrt_pi_32),
        (-0.5, -2.0 * sqrt_pi_32),
        (-1.5, (4.0 / 3.0) * sqrt_pi_32),
    ];
    for &(x, expected) in finite_32 {
        set_errno(0);
        let y = x.gamma();
        assert_eq!(get_errno(), 0, "tgammaf({x}) dirtied errno");
        assert!((y - expected).abs() <= 1e-4, "tgammaf({x}) = {y}, expected {expected}");
    }
    println!("[PASS] gamma_and_errno");
}

fn check_mio_poll_rotation() {
    {
        let mut poll = Poll::new().expect("mio Poll::new");
        let (mut r, mut w) = MioUnixStream::pair().expect("mio pair");
        w.write_all(b"x").expect("mio write");
        poll.registry().register(&mut r, Token(0), Interest::READABLE).expect("mio reg");

        let mut zero_events = Events::with_capacity(0);
        poll.poll(&mut zero_events, Some(Duration::from_millis(50))).expect("mio poll 0");
        assert!(zero_events.is_empty());

        let mut one_event = Events::with_capacity(1);
        poll.poll(&mut one_event, Some(Duration::from_millis(50))).expect("mio poll 1");
        assert_eq!(one_event.iter().count(), 1);
        assert_eq!(one_event.iter().next().unwrap().token(), Token(0));
    }

    {
        let mut poll = Poll::new().expect("mio Poll::new batch");
        let mut pairs = Vec::new();
        for i in 0..5usize {
            let (mut r, mut w) = MioUnixStream::pair().expect("mio pair");
            w.write_all(&[b'0' + i as u8]).expect("mio write");
            poll.registry().register(&mut r, Token(i), Interest::READABLE).expect("mio reg");
            pairs.push((r, w));
        }

        let mut events = Events::with_capacity(2);
        let mut counts = Vec::new();
        let mut seen = BTreeSet::new();
        for _ in 0..3 {
            poll.poll(&mut events, Some(Duration::from_millis(100))).expect("mio poll batch");
            assert_eq!(events.capacity(), 2);
            let mut n = 0usize;
            for ev in events.iter() {
                n += 1;
                seen.insert(ev.token().0);
            }
            counts.push(n);
        }
        assert_eq!(counts, vec![2, 2, 1]);
        assert_eq!(seen.len(), 5);

        poll.poll(&mut events, Some(Duration::from_millis(20))).expect("mio poll empty");
        assert!(events.is_empty());
        drop(pairs);
    }

    {
        let mut poll = Poll::new().expect("mio Poll::new rotate");
        let mut pairs = Vec::new();
        for i in 0..5usize {
            let (mut r, mut w) = MioUnixStream::pair().expect("mio pair");
            w.write_all(b"r").expect("mio write");
            poll.registry().register(&mut r, Token(i), Interest::READABLE).expect("mio reg");
            pairs.push((r, w));
        }

        let mut events = Events::with_capacity(2);
        let mut served = [0usize; 5];
        for _ in 0..5 {
            poll.poll(&mut events, Some(Duration::from_millis(100))).expect("mio poll rotate");
            assert_eq!(events.iter().count(), 2);
            let tokens: Vec<usize> = events.iter().map(|ev| ev.token().0).collect();
            for tid in tokens {
                served[tid] += 1;
                poll.registry()
                    .reregister(&mut pairs[tid].0, Token(tid), Interest::READABLE)
                    .expect("mio reregister");
            }
        }
        assert_eq!(served, [2, 2, 2, 2, 2]);
        drop(pairs);
    }
    println!("[PASS] mio_poll_rotation");
}

fn check_exit_status_bits() {
    let cases: &[(i32, bool, Option<i32>, Option<i32>)] = &[
        (0x0000, true, Some(0), None),
        (0x002a, false, Some(42), None),
        (0x0900, true, Some(0), None),
        (0x0932, false, Some(50), None),
        (0x0901, false, None, Some(9)),
        (0x0f00, true, Some(0), None),
        (0x0f32, false, Some(50), None),
        (0x0f65, false, Some(101), None),
        (0x0f01, false, None, Some(15)),
        (0x0601, false, None, Some(6)),
    ];
    for &(raw, ok, code, sig) in cases {
        let st = ExitStatus::from_raw(raw);
        assert_eq!(st.success(), ok, "raw=0x{raw:04x} success");
        assert_eq!(st.code(), code, "raw=0x{raw:04x} code");
        assert_eq!(st.signal(), sig, "raw=0x{raw:04x} signal");
        assert_eq!(st.stopped_signal(), None, "raw=0x{raw:04x} stopped_signal");
    }
    println!("[PASS] exit_status_bits");
}

fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    unsafe {
        let ptr = aws_lc_sys::SHA256(input.as_ptr(), input.len(), out.as_mut_ptr());
        assert!(!ptr.is_null());
    }
    out
}

fn check_aws_lc_sys() {
    const EMPTY_SHA256: [u8; 32] = [
        0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14,
        0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9, 0x24,
        0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c,
        0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52, 0xb8, 0x55,
    ];
    const ABC_SHA256: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea,
        0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
        0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c,
        0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
    ];

    unsafe {
        aws_lc_sys::CRYPTO_library_init();
    }

    let mut r1 = [0u8; 32];
    let mut r2 = [0u8; 32];
    unsafe {
        assert_eq!(aws_lc_sys::RAND_bytes(r1.as_mut_ptr(), r1.len()), 1);
        assert_eq!(aws_lc_sys::RAND_bytes(r2.as_mut_ptr(), r2.len()), 1);
    }
    assert!(r1.iter().any(|&b| b != 0));
    assert_ne!(r1, r2);

    assert_eq!(sha256_bytes(b""), EMPTY_SHA256);
    assert_eq!(sha256_bytes(b"abc"), ABC_SHA256);

    let key = [0x42u8; 32];
    let nonce = [0x24u8; 12];
    let ad = b"sylixos-regression-ad";
    let plaintext = b"aes-256-gcm round-trip payload for sylixos";
    let mut ciphertext = vec![0u8; plaintext.len() + 16];
    let mut ct_len = 0usize;
    let mut decrypted = vec![0u8; ciphertext.len()];
    let mut pt_len = 0usize;

    unsafe {
        let aead = aws_lc_sys::EVP_aead_aes_256_gcm();
        assert!(!aead.is_null());
        let ctx = aws_lc_sys::EVP_AEAD_CTX_new(aead, key.as_ptr(), key.len(), 16);
        assert!(!ctx.is_null());
        let seal_ok = aws_lc_sys::EVP_AEAD_CTX_seal(
            ctx,
            ciphertext.as_mut_ptr(),
            &mut ct_len,
            ciphertext.len(),
            nonce.as_ptr(),
            nonce.len(),
            plaintext.as_ptr(),
            plaintext.len(),
            ad.as_ptr(),
            ad.len(),
        );
        assert_eq!(seal_ok, 1);
        assert_eq!(ct_len, plaintext.len() + 16);

        let open_ok = aws_lc_sys::EVP_AEAD_CTX_open(
            ctx,
            decrypted.as_mut_ptr(),
            &mut pt_len,
            decrypted.len(),
            nonce.as_ptr(),
            nonce.len(),
            ciphertext.as_ptr(),
            ct_len,
            ad.as_ptr(),
            ad.len(),
        );
        assert_eq!(open_ok, 1);
        assert_eq!(&decrypted[..pt_len], plaintext);

        ciphertext[0] ^= 0x01;
        let bad_ok = aws_lc_sys::EVP_AEAD_CTX_open(
            ctx,
            decrypted.as_mut_ptr(),
            &mut pt_len,
            decrypted.len(),
            nonce.as_ptr(),
            nonce.len(),
            ciphertext.as_ptr(),
            ct_len,
            ad.as_ptr(),
            ad.len(),
        );
        assert_eq!(bad_ok, 0);
        aws_lc_sys::EVP_AEAD_CTX_free(ctx);
    }

    let mut handles = Vec::new();
    for _ in 0..4 {
        handles.push(thread::spawn(|| {
            let mut rnd = [0u8; 32];
            for _ in 0..64 {
                unsafe {
                    assert_eq!(aws_lc_sys::RAND_bytes(rnd.as_mut_ptr(), rnd.len()), 1);
                }
                let h = sha256_bytes(&rnd);
                assert!(h.iter().any(|&b| b != 0));
                assert_eq!(sha256_bytes(b"abc"), ABC_SHA256);
            }
        }));
    }
    for h in handles {
        h.join().expect("aws-lc-sys worker join");
    }
    println!("[PASS] aws_lc_sys");
}

fn decode_ttyname_r_sim(ret: usize, buf: &mut [c_char], errno_val: c_int) -> c_int {
    if buf.is_empty() {
        return libc::EINVAL;
    }
    if ret == buf.as_mut_ptr() as usize {
        0
    } else if ret == 0 {
        if buf[0] != 0 {
            0
        } else if errno_val != 0 {
            errno_val
        } else {
            libc::ENOTTY
        }
    } else {
        ret as c_int
    }
}

fn check_ttyname_r() {
    let mut small = [0 as c_char; 64];
    unsafe {
        assert_eq!(libc::ttyname_r(0, ptr::null_mut(), 64), libc::EINVAL);
        assert_eq!(libc::ttyname_r(0, small.as_mut_ptr(), 0), libc::EINVAL);
        assert_eq!(libc::ttyname_r(-1, small.as_mut_ptr(), small.len()), libc::ENOTTY);
        assert_eq!(libc::ttyname_r(9999, small.as_mut_ptr(), small.len()), libc::ENOTTY);
    }

    let mut fds = [0 as c_int; 2];
    unsafe {
        assert_eq!(libc::pipe(fds.as_mut_ptr()), 0);
        let rc = libc::ttyname_r(fds[0], small.as_mut_ptr(), small.len());
        libc::close(fds[0]);
        libc::close(fds[1]);
        assert_eq!(rc, libc::ENOTTY);
    }

    let devnull = File::open("/dev/null").expect("open /dev/null");
    unsafe {
        assert_eq!(libc::ttyname_r(devnull.as_raw_fd(), small.as_mut_ptr(), small.len()), libc::ENOTTY);
    }

    let mut sim_buf = [0 as c_char; 32];
    let buf_addr = sim_buf.as_mut_ptr() as usize;
    assert_eq!(decode_ttyname_r_sim(buf_addr, &mut sim_buf, 0), 0);
    sim_buf[0] = b'/' as c_char;
    assert_eq!(decode_ttyname_r_sim(0, &mut sim_buf, 0), 0);
    sim_buf[0] = 0;
    assert_eq!(decode_ttyname_r_sim(0, &mut sim_buf, libc::ERANGE), libc::ERANGE);
    sim_buf[0] = 0;
    assert_eq!(decode_ttyname_r_sim(0, &mut sim_buf, 0), libc::ENOTTY);
    assert_eq!(decode_ttyname_r_sim(libc::ENOTTY as usize, &mut sim_buf, 0), libc::ENOTTY);
    assert_eq!(decode_ttyname_r_sim(libc::ERANGE as usize, &mut sim_buf, 0), libc::ERANGE);
    assert_eq!(decode_ttyname_r_sim(libc::EINVAL as usize, &mut [], 0), libc::EINVAL);
    println!("[PASS] ttyname_r");
}

fn check_wait_status() {
    let pid = Pid::from_raw(123);
    let stopped = NixWaitStatus::from_raw(pid, 0x110000).expect("nix stopped");
    match stopped {
        NixWaitStatus::Stopped(_, sig) => assert_eq!(sig, Signal::SIGSTOP),
        other => panic!("unexpected nix WaitStatus for 0x110000: {other:?}"),
    }
    assert!(!matches!(stopped, NixWaitStatus::Exited(_, _)));

    let exited = NixWaitStatus::from_raw(pid, 0x002a).expect("nix exited");
    assert_eq!(exited, NixWaitStatus::Exited(pid, 42));

    let signaled = NixWaitStatus::from_raw(pid, 0x0901).expect("nix signaled");
    match signaled {
        NixWaitStatus::Signaled(_, sig, _) => assert_eq!(sig, Signal::SIGKILL),
        other => panic!("unexpected nix WaitStatus for 0x0901: {other:?}"),
    }

    let rx_stopped: RxWaitStatus = unsafe { mem::transmute(0x110000i32) };
    assert!(rx_stopped.stopped());
    assert!(!rx_stopped.exited());
    assert!(!rx_stopped.signaled());
    assert_eq!(rx_stopped.stopping_signal(), Some(libc::SIGSTOP));

    let rx_exited: RxWaitStatus = unsafe { mem::transmute(0x002ai32) };
    assert!(rx_exited.exited());
    assert!(!rx_exited.stopped());
    assert!(!rx_exited.signaled());
    assert_eq!(rx_exited.exit_status(), Some(42));

    let rx_signaled: RxWaitStatus = unsafe { mem::transmute(0x0901i32) };
    assert!(rx_signaled.signaled());
    assert!(!rx_signaled.stopped());
    assert!(!rx_signaled.exited());
    assert_eq!(rx_signaled.terminating_signal(), Some(libc::SIGKILL));
    println!("[PASS] wait_status");
}

fn check_command_spawn() {
    let mut cmd_argv = Command::new("/usr/local/bin/wc");
    for _ in 0..128 {
        cmd_argv.arg("/dev/null");
    }
    let err_argv = cmd_argv.spawn().expect_err("129 argv must fail");
    assert_eq!(err_argv.raw_os_error(), Some(libc::E2BIG));

    let mut cmd_env = Command::new("/usr/local/bin/wc");
    cmd_env.arg("/dev/null").env_clear();
    for i in 0..129 {
        cmd_env.env(format!("K{i}"), "V");
    }
    let err_env = cmd_env.spawn().expect_err("129 envp must fail");
    assert_eq!(err_env.raw_os_error(), Some(libc::E2BIG));

    let mut cmd_ok = Command::new("/usr/local/bin/wc");
    for _ in 0..119 {
        cmd_ok.arg("/dev/null");
    }
    let out = cmd_ok.output().expect("120 argv wc spawn");
    assert_eq!(out.status.code(), Some(0));
    println!("[PASS] command_spawn");
}

fn check_canonicalize() {
    let base = temp_path("canon");
    let _guard = CleanupPath(base.clone());
    let _ = fs::remove_dir_all(&base);
    let real = base.join("real");
    let link = base.join("link");
    let item = real.join("item.txt");
    fs::create_dir_all(&real).expect("mkdir real");
    fs::write(&item, b"ok").expect("write item");
    symlink(&real, &link).expect("symlink");

    let orig_cwd = env::current_dir().expect("orig cwd");
    env::set_current_dir(&link).expect("chdir link");
    let canon_item = fs::canonicalize("item.txt");
    let canon_dot = fs::canonicalize(".");
    let _ = env::set_current_dir(&orig_cwd);

    let expected_real = fs::canonicalize(&real).expect("canonicalize real");
    let expected_item = fs::canonicalize(&item).expect("canonicalize item");
    let actual_dot = canon_dot.expect("canonicalize dot");
    let actual_item = canon_item.expect("canonicalize relative item");
    assert_eq!(actual_dot, expected_real);
    assert_eq!(actual_item, expected_item);
    assert!(!actual_item.to_string_lossy().contains("/link/"));
    println!("[PASS] canonicalize");
}

fn check_std_uds() {
    let sock_path = temp_path("std_uds");
    let _guard = CleanupPath(sock_path.clone());
    let _ = fs::remove_file(&sock_path);

    let listener = UnixListener::bind(&sock_path).expect("uds bind");
    let local = listener.local_addr().expect("uds local_addr");
    assert_eq!(local.as_pathname(), Some(sock_path.as_path()));

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("uds accept");
        let mut buf = [0u8; 4];
        stream.read_exact(&mut buf).expect("uds server read");
        assert_eq!(&buf, b"ping");
        stream.write_all(b"pong").expect("uds server write");
    });

    let mut client = StdUnixStream::connect(&sock_path).expect("uds connect");
    client.write_all(b"ping").expect("uds client write");
    let mut reply = [0u8; 4];
    client.read_exact(&mut reply).expect("uds client read");
    assert_eq!(&reply, b"pong");
    server.join().expect("uds server join");
    println!("[PASS] std_uds");
}

fn unix_sockaddr(path: &Path) -> SockAddr {
    SockAddr::unix(path).expect("SockAddr::unix")
}

fn retry_accept<T, F: FnMut() -> std::io::Result<T>>(mut f: F) -> T {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match f() {
            Ok(val) => return val,
            Err(err) if err.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(2));
            }
            Err(err) => panic!("accept failed: {err}"),
        }
    }
}

fn spawn_uds_clients(path: PathBuf, count: usize) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        for _ in 0..count {
            let mut s = StdUnixStream::connect(&path).expect("client connect");
            let _ = s.write_all(b"c");
            thread::sleep(Duration::from_millis(10));
        }
    })
}

fn check_socket2_accept() {
    let sock_path = temp_path("sock2");
    let _guard = CleanupPath(sock_path.clone());
    let _ = fs::remove_file(&sock_path);

    let listener = Socket::new(Domain::UNIX, Type::STREAM, None).expect("socket2 new");
    listener.bind(&unix_sockaddr(&sock_path)).expect("socket2 bind");
    listener.listen(8).expect("socket2 listen");
    listener.set_nonblocking(true).expect("socket2 set_nonblocking");
    assert_ne!(get_fl(listener.as_raw_fd()) & libc::O_NONBLOCK, 0);

    let clients = spawn_uds_clients(sock_path.clone(), 3);

    let (s1, _) = retry_accept(|| listener.accept());
    assert_eq!(get_fl(s1.as_raw_fd()) & libc::O_NONBLOCK, 0);
    drop(s1);

    let (s2, _) = retry_accept(|| listener.accept4(0));
    assert_eq!(get_fl(s2.as_raw_fd()) & libc::O_NONBLOCK, 0);
    drop(s2);

    let (s3, _) = retry_accept(|| listener.accept4(libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC));
    assert_ne!(get_fl(s3.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(s3.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(s3);

    clients.join().expect("socket2 clients join");
    println!("[PASS] socket2_accept");
}

fn check_rustix_apis() {
    let s = rx_socket_with(
        RxAddressFamily::UNIX,
        RxSocketType::STREAM,
        RxSocketFlags::NONBLOCK | RxSocketFlags::CLOEXEC,
        None,
    )
    .expect("rustix socket_with");
    assert_ne!(get_fl(s.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(s.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(s);

    let (p1, p2) = rx_socketpair(
        RxAddressFamily::UNIX,
        RxSocketType::STREAM,
        RxSocketFlags::NONBLOCK | RxSocketFlags::CLOEXEC,
        None,
    )
    .expect("rustix socketpair");
    assert_ne!(get_fl(p1.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(p1.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    assert_ne!(get_fl(p2.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(p2.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop((p1, p2));

    let (pr, pw) = rx_pipe_with(PipeFlags::NONBLOCK | PipeFlags::CLOEXEC).expect("rustix pipe_with");
    assert_ne!(get_fl(pr.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(pr.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    assert_ne!(get_fl(pw.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(pw.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    let mut pr_file: File = pr.into();
    let mut pw_file: File = pw.into();
    pw_file.write_all(b"rx").expect("rx pipe write");
    let mut pbuf = [0u8; 2];
    pr_file.read_exact(&mut pbuf).expect("rx pipe read");
    assert_eq!(&pbuf, b"rx");

    let efd = eventfd(1, EventfdFlags::NONBLOCK | EventfdFlags::CLOEXEC).expect("rustix eventfd");
    assert_ne!(get_fl(efd.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(efd.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    let mut efile: File = efd.into();
    let mut ebuf = [0u8; 8];
    efile.read_exact(&mut ebuf).expect("eventfd read 1");
    assert_eq!(u64::from_ne_bytes(ebuf), 1);
    set_errno(0);
    let n = unsafe { libc::read(efile.as_raw_fd(), ebuf.as_mut_ptr().cast(), ebuf.len()) };
    let e_err = get_errno();
    assert!(
        (n == -1 || n == 0) && e_err == libc::EAGAIN,
        "eventfd second read expected EAGAIN (n={n}, errno={e_err})"
    );

    let sock_path = temp_path("rustix_uds");
    let _guard = CleanupPath(sock_path.clone());
    let _ = fs::remove_file(&sock_path);

    let listener = UnixListener::bind(&sock_path).expect("rx uds bind");
    set_nonblock(listener.as_raw_fd());

    let clients = spawn_uds_clients(sock_path.clone(), 4);

    let a1 = retry_accept(|| rx_accept(&listener).map_err(std::io::Error::from));
    assert_eq!(get_fl(a1.as_raw_fd()) & libc::O_NONBLOCK, 0);
    drop(a1);

    let (a2, _) = retry_accept(|| rx_acceptfrom(&listener).map_err(std::io::Error::from));
    assert_eq!(get_fl(a2.as_raw_fd()) & libc::O_NONBLOCK, 0);
    drop(a2);

    let a3 = retry_accept(|| {
        rx_accept_with(&listener, RxSocketFlags::NONBLOCK | RxSocketFlags::CLOEXEC)
            .map_err(std::io::Error::from)
    });
    assert_ne!(get_fl(a3.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(a3.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(a3);

    let (a4, _) = retry_accept(|| {
        rx_acceptfrom_with(&listener, RxSocketFlags::NONBLOCK | RxSocketFlags::CLOEXEC)
            .map_err(std::io::Error::from)
    });
    assert_ne!(get_fl(a4.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(a4.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(a4);

    clients.join().expect("rustix clients join");
    println!("[PASS] rustix_apis");
}

fn check_nix_apis() {
    let (pr, pw) = nix_pipe2(OFlag::O_NONBLOCK | OFlag::O_CLOEXEC).expect("nix pipe2");
    assert_ne!(get_fl(pr.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(pr.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    assert_ne!(get_fl(pw.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(pw.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop((pr, pw));

    let s = nix_socket(
        NixAddressFamily::Unix,
        NixSockType::Stream,
        NixSockFlag::SOCK_NONBLOCK | NixSockFlag::SOCK_CLOEXEC,
        None,
    )
    .expect("nix socket");
    assert_ne!(get_fl(s.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(s.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(s);

    let (sp1, sp2) = nix_socketpair(
        NixAddressFamily::Unix,
        NixSockType::Stream,
        None,
        NixSockFlag::SOCK_NONBLOCK | NixSockFlag::SOCK_CLOEXEC,
    )
    .expect("nix socketpair");
    assert_ne!(get_fl(sp1.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(sp1.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    assert_ne!(get_fl(sp2.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(sp2.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop((sp1, sp2));

    let sock_path = temp_path("nix_uds");
    let _guard = CleanupPath(sock_path.clone());
    let _ = fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).expect("nix uds bind");
    set_nonblock(listener.as_raw_fd());

    let clients = spawn_uds_clients(sock_path.clone(), 2);

    let a1 = retry_accept(|| {
        nix_accept4(&listener, NixSockFlag::empty()).map_err(|e| std::io::Error::from_raw_os_error(e as i32))
    });
    assert_eq!(get_fl(a1.as_raw_fd()) & libc::O_NONBLOCK, 0);
    drop(a1);

    let a2 = retry_accept(|| {
        nix_accept4(&listener, NixSockFlag::SOCK_NONBLOCK | NixSockFlag::SOCK_CLOEXEC)
            .map_err(|e| std::io::Error::from_raw_os_error(e as i32))
    });
    assert_ne!(get_fl(a2.as_raw_fd()) & libc::O_NONBLOCK, 0);
    assert_ne!(get_fd_flags(a2.as_raw_fd()) & libc::FD_CLOEXEC, 0);
    drop(a2);
    clients.join().expect("nix clients join");

    assert_eq!(OutputFlags::ONLCR.bits(), libc::ONLCR);
    assert_eq!(OutputFlags::OCRNL.bits(), libc::OCRNL);
    assert_eq!(OutputFlags::ONOCR.bits(), libc::ONOCR);
    assert_eq!(OutputFlags::ONLRET.bits(), libc::ONLRET);
    assert_eq!(LocalFlags::TOSTOP.bits(), libc::TOSTOP);
    assert_eq!(LocalFlags::FLUSHO.bits(), libc::FLUSHO);
    assert_eq!(LocalFlags::PENDIN.bits(), libc::PENDIN);
    assert_eq!(LocalFlags::NOFLSH.bits(), libc::NOFLSH);
    assert_eq!(InputFlags::IMAXBEL.bits(), libc::IMAXBEL);

    let mut term = MaybeUninit::<libc::termios>::zeroed();
    let stdin_fd = 0;
    let tc_rc = unsafe { libc::tcgetattr(stdin_fd, term.as_mut_ptr()) };
    if tc_rc != 0 {
        let e = Errno::last();
        assert!(matches!(e, Errno::ENOTTY | Errno::ENOSYS), "unexpected tcgetattr(stdin) errno: {e:?}");
    }
    let devnull = File::open("/dev/null").expect("open /dev/null");
    let raw_null = unsafe { OwnedFd::from_raw_fd(libc::dup(devnull.as_raw_fd())) };
    let rc_null = unsafe { libc::tcgetattr(raw_null.as_raw_fd(), term.as_mut_ptr()) };
    assert_eq!(rc_null, -1);
    let e_null = Errno::last();
    assert!(matches!(e_null, Errno::ENOTTY | Errno::ENOSYS), "unexpected tcgetattr(/dev/null) errno: {e_null:?}");
    println!("[PASS] nix_apis");
}

fn check_cc_atomic_regex() {
    let sum = unsafe { reg_atomic_add_test(40, 2) };
    assert_eq!(sum, 42);

    let pat = CString::new("^sylixos-[0-9]+$").expect("pat");
    let good = CString::new("sylixos-390").expect("good");
    let bad = CString::new("linux-6").expect("bad");
    unsafe {
        assert_eq!(reg_regex_match_test(pat.as_ptr(), good.as_ptr()), 1);
        assert_eq!(reg_regex_match_test(pat.as_ptr(), bad.as_ptr()), 0);
    }
    println!("[PASS] cc_atomic_regex");
}

fn check_panic_unwind() {
    struct DropFlag<'a>(&'a AtomicUsize, bool);
    impl Drop for DropFlag<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
            if self.1 {
                assert!(thread::panicking());
            }
        }
    }

    struct HookGuard;
    impl Drop for HookGuard {
        fn drop(&mut self) {
            let _ = std::panic::take_hook();
        }
    }

    std::panic::set_hook(Box::new(|_| {}));
    let _hook_guard = HookGuard;

    let drops = AtomicUsize::new(0);
    let res = catch_unwind(AssertUnwindSafe(|| {
        let _a = DropFlag(&drops, true);
        let _b = DropFlag(&drops, true);
        panic!("reg-single-unwind");
    }));
    let err = res.expect_err("catch_unwind single");
    assert_eq!(err.downcast_ref::<&str>().copied(), Some("reg-single-unwind"));
    assert_eq!(drops.load(Ordering::SeqCst), 2);

    let nested_drops = AtomicUsize::new(0);
    let outer = catch_unwind(AssertUnwindSafe(|| {
        let _o = DropFlag(&nested_drops, true);
        let inner = catch_unwind(AssertUnwindSafe(|| {
            let _i = DropFlag(&nested_drops, true);
            panic!("reg-nested-origin");
        }));
        resume_unwind(inner.expect_err("inner catch"));
    }));
    let o_err = outer.expect_err("outer catch");
    assert_eq!(o_err.downcast_ref::<&str>().copied(), Some("reg-nested-origin"));
    assert_eq!(nested_drops.load(Ordering::SeqCst), 2);

    let child_drops = Arc::new(AtomicUsize::new(0));
    let cd = Arc::clone(&child_drops);
    let h = thread::spawn(move || {
        let _g = DropFlag(&cd, true);
        panic!("reg-worker-unwind");
    });
    let jerr = h.join().expect_err("child panic join");
    assert_eq!(jerr.downcast_ref::<&str>().copied(), Some("reg-worker-unwind"));
    assert_eq!(child_drops.load(Ordering::SeqCst), 1);

    const THREADS: usize = 8;
    const ITERS: usize = 200;
    let total_drops = Arc::new(AtomicUsize::new(0));
    let total_caught = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(THREADS));
    let mut handles = Vec::with_capacity(THREADS);
    for tid in 0..THREADS {
        let td = Arc::clone(&total_drops);
        let tc = Arc::clone(&total_caught);
        let bar = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            bar.wait();
            let mut local_drops = 0usize;
            let mut local_caught = 0usize;
            for i in 0..ITERS {
                let d = AtomicUsize::new(0);
                let r = catch_unwind(AssertUnwindSafe(|| {
                    let _g1 = DropFlag(&d, false);
                    let _v = vec![tid as u8 ^ (i as u8); 64 + (i % 64)];
                    let _g2 = DropFlag(&d, false);
                    panic!("reg-stress-{tid}-{i}");
                }));
                assert!(r.is_err());
                let cnt = d.load(Ordering::Relaxed);
                assert_eq!(cnt, 2);
                local_drops += cnt;
                local_caught += 1;
            }
            td.fetch_add(local_drops, Ordering::Relaxed);
            tc.fetch_add(local_caught, Ordering::Relaxed);
        }));
    }
    for h in handles {
        h.join().expect("stress worker join");
    }
    assert_eq!(total_caught.load(Ordering::SeqCst), THREADS * ITERS);
    assert_eq!(total_drops.load(Ordering::SeqCst), THREADS * ITERS * 2);
    println!("[PASS] panic_unwind");
}

fn run_exec_test() -> ! {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(30));
    });
    thread::sleep(Duration::from_millis(20));
    let err = Command::new("/usr/local/bin/wc").arg("/dev/null").exec();
    panic!("exec failed: {err}");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.iter().any(|a| a == "--exec-test") {
        run_exec_test();
    }

    check_alloc_matrix();
    check_gamma_and_errno();
    check_mio_poll_rotation();
    check_exit_status_bits();
    check_aws_lc_sys();
    check_ttyname_r();
    check_wait_status();
    check_command_spawn();
    check_canonicalize();
    check_std_uds();
    check_socket2_accept();
    check_rustix_apis();
    check_nix_apis();
    check_cc_atomic_regex();
    check_panic_unwind();
    println!("[PASS] regression-suite ALL");
}
