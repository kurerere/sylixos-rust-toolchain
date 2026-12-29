use std::collections::HashMap;
use std::env;
use std::ffi::{CStr, CString};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once, OnceLock, RwLock, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std_suite_macros::{SuiteMarker, suite_magic};

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<fs::Metadata>();
};

#[derive(SuiteMarker)]
struct SuiteProbe;

fn check_build_and_macros() {
    assert_eq!(env!("STD_SUITE_BUILD_TARGET"), "aarch64-unknown-sylixos");
    assert_eq!(env!("STD_SUITE_BUILD_MARKER"), "sylixos-m2-ok");
    assert_eq!(suite_magic!(), 0x5359_4c58u32);
    let probe = SuiteProbe;
    assert_eq!(probe.suite_marker(), "SuiteProbe:ok");
    println!("[PASS] build.rs + proc-macro");
}

fn check_env_and_paths() {
    assert_eq!(env::consts::OS, "sylixos");
    assert_eq!(env::consts::FAMILY, "unix");
    let exe = env::current_exe().expect("current_exe");
    assert!(exe.exists(), "current_exe does not exist: {exe:?}");
    let orig_cwd = env::current_dir().expect("current_dir");
    assert!(orig_cwd.is_absolute());
    let key = "SYLIXOS_STD_SUITE_ENV_TEST";
    unsafe {
        env::set_var(key, "value_123");
    }
    assert_eq!(env::var(key).as_deref(), Ok("value_123"));
    unsafe {
        env::remove_var(key);
    }
    assert!(env::var(key).is_err());
    println!("[PASS] env + current_exe ({exe:?})");
}

fn check_fs_and_times() {
    let base = PathBuf::from(format!("/tmp/std_suite_fs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("sub/nested")).expect("create_dir_all");

    let file_path = base.join("data.txt");
    {
        let mut f = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(true)
            .open(&file_path)
            .expect("open write");
        f.write_all(b"hello-sylixos-fs").expect("write_all");
        f.seek(SeekFrom::Start(6)).expect("seek");
        let mut part = [0u8; 7];
        f.read_exact(&mut part).expect("read_exact");
        assert_eq!(&part, b"sylixos");

        let target_mtime = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let target_atime = UNIX_EPOCH + Duration::from_secs(1_700_000_123);
        let times = FileTimes::new().set_accessed(target_atime).set_modified(target_mtime);
        f.set_times(times).expect("File::set_times (futimes)");

        f.lock().expect("flock lock");
        f.unlock().expect("flock unlock");
    }

    let meta = fs::metadata(&file_path).expect("metadata");
    assert_eq!(meta.len(), 16);
    assert!(meta.is_file());
    let mtime_secs = meta.modified().expect("modified").duration_since(UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(mtime_secs, 1_700_000_000);

    let utime_target = UNIX_EPOCH + Duration::from_secs(1_700_100_000);
    fs::set_times(&file_path, FileTimes::new().set_modified(utime_target)).expect("fs::set_times (utimes)");
    let meta2 = fs::metadata(&file_path).expect("metadata after utimes");
    assert_eq!(
        meta2.modified().expect("modified2").duration_since(UNIX_EPOCH).unwrap().as_secs(),
        1_700_100_000
    );

    let renamed = base.join("sub/data_renamed.txt");
    fs::rename(&file_path, &renamed).expect("rename");
    assert!(!file_path.exists());
    assert!(renamed.exists());

    let mut entries = Vec::new();
    for entry in fs::read_dir(&base).expect("read_dir") {
        let entry = entry.expect("dir entry");
        entries.push(entry.file_name().to_string_lossy().into_owned());
    }
    assert!(entries.contains(&"sub".to_string()));

    let sym_meta = fs::symlink_metadata(&renamed).expect("symlink_metadata");
    assert!(sym_meta.is_file());

    let sym_file = base.join("sym_to_file");
    std::os::unix::fs::symlink(&renamed, &sym_file).expect("symlink file");
    assert_eq!(fs::canonicalize(&sym_file).unwrap(), fs::canonicalize(&renamed).unwrap());
    let err_reg = fs::canonicalize(renamed.join(".")).unwrap_err();
    assert_eq!(err_reg.kind(), ErrorKind::NotADirectory);
    let err_sym = fs::canonicalize(sym_file.join(".")).unwrap_err();
    assert_eq!(err_sym.kind(), ErrorKind::NotADirectory);
    let sub_dir = base.join("sub");
    assert_eq!(fs::canonicalize(sub_dir.join(".")).unwrap(), fs::canonicalize(&sub_dir).unwrap());

    let mut s = String::new();
    File::open(&renamed).unwrap().read_to_string(&mut s).unwrap();
    assert_eq!(s, "hello-sylixos-fs");

    fs::remove_dir_all(&base).expect("remove_dir_all");
    assert!(!base.exists());
    println!("[PASS] fs + futimes/utimes + flock + read_dir + remove_dir_all");
}

fn check_time_and_random() {
    let sys_now = SystemTime::now();
    assert!(sys_now > UNIX_EPOCH);
    let t0 = Instant::now();
    thread::sleep(Duration::from_millis(25));
    let dt = t0.elapsed();
    assert!(dt >= Duration::from_millis(15), "elapsed too short: {dt:?}");

    let mut seen = HashMap::new();
    for i in 0..128u32 {
        seen.insert(format!("k{i}"), i * 3);
    }
    assert_eq!(seen.len(), 128);
    assert_eq!(seen.get("k42"), Some(&126));
    println!("[PASS] time + random + HashMap");
}

#[inline(never)]
fn inner_backtrace_capture() -> std::backtrace::Backtrace {
    std::backtrace::Backtrace::force_capture()
}

fn check_backtrace() {
    let bt = inner_backtrace_capture();
    assert_eq!(bt.status(), std::backtrace::BacktraceStatus::Captured);
    let text = format!("{bt}");
    assert!(!text.is_empty(), "backtrace string was empty");
    let lines = text.lines().count();
    assert!(lines >= 1, "backtrace lines empty");
    println!("[PASS] backtrace ({lines} lines)");
}

fn check_thread_and_tls() {
    let par = thread::available_parallelism().expect("available_parallelism");
    assert!(par.get() >= 1);

    static TLS_DROPS: AtomicUsize = AtomicUsize::new(0);
    struct DropCounter;
    impl Drop for DropCounter {
        fn drop(&mut self) {
            TLS_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }
    thread_local! {
        static TL_OBJ: std::cell::RefCell<Option<DropCounter>> = const { std::cell::RefCell::new(None) };
    }

    let handles: Vec<_> = (0..4)
        .map(|i| {
            thread::Builder::new()
                .name(format!("tls-worker-{i}"))
                .spawn(move || {
                    TL_OBJ.with(|cell| {
                        *cell.borrow_mut() = Some(DropCounter);
                    });
                    i * 2
                })
                .expect("spawn thread")
        })
        .collect();

    let sum: u32 = handles.into_iter().map(|h| h.join().unwrap()).sum();
    assert_eq!(sum, 12);
    assert_eq!(TLS_DROPS.load(Ordering::SeqCst), 4);
    println!("[PASS] thread + thread_local destructors (parallelism={par})");
}

fn check_sync_and_vutex_stress() {
    static INIT: Once = Once::new();
    static INIT_VAL: AtomicUsize = AtomicUsize::new(0);
    static CELL: OnceLock<u64> = OnceLock::new();

    let workers: Vec<_> = (0..8)
        .map(|_| {
            thread::spawn(|| {
                INIT.call_once(|| {
                    INIT_VAL.fetch_add(1, Ordering::SeqCst);
                });
                *CELL.get_or_init(|| 999)
            })
        })
        .collect();
    for h in workers {
        assert_eq!(h.join().unwrap(), 999);
    }
    assert_eq!(INIT_VAL.load(Ordering::SeqCst), 1);

    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let pair2 = Arc::clone(&pair);
    let (_guard, timed_res) = pair.1.wait_timeout(pair.0.lock().unwrap(), Duration::from_millis(10)).unwrap();
    assert!(timed_res.timed_out());
    drop(_guard);

    for _ in 0..20 {
        let t0 = Instant::now();
        let (g, r) = pair.1.wait_timeout(pair.0.lock().unwrap(), Duration::from_millis(1)).unwrap();
        let elapsed = t0.elapsed();
        drop(g);
        assert!(r.timed_out(), "1ms wait did not time out");
        assert!(elapsed >= Duration::from_millis(1), "1ms wait returned early: {elapsed:?}");
    }

    let t = thread::spawn(move || {
        thread::sleep(Duration::from_millis(15));
        let mut ready = pair2.0.lock().unwrap();
        *ready = true;
        pair2.1.notify_all();
    });
    {
        let mut ready = pair.0.lock().unwrap();
        while !*ready {
            let (g, res) = pair.1.wait_timeout(ready, Duration::from_secs(2)).unwrap();
            assert!(!res.timed_out(), "condvar timed out unexpectedly");
            ready = g;
        }
    }
    t.join().unwrap();

    let rw = Arc::new(RwLock::new(0u64));
    let mut rw_handles = Vec::new();
    for _ in 0..4 {
        let rw = Arc::clone(&rw);
        rw_handles.push(thread::spawn(move || {
            for _ in 0..500 {
                let mut w = rw.write().unwrap();
                *w += 1;
            }
        }));
    }
    for _ in 0..4 {
        let rw = Arc::clone(&rw);
        rw_handles.push(thread::spawn(move || {
            for _ in 0..500 {
                let r = rw.read().unwrap();
                let _ = *r;
            }
        }));
    }
    for h in rw_handles {
        h.join().unwrap();
    }
    assert_eq!(*rw.read().unwrap(), 2000);

    let (tx, rx) = mpsc::channel();
    for i in 0..16 {
        let tx = tx.clone();
        thread::spawn(move || {
            tx.send(i).unwrap();
        });
    }
    drop(tx);
    let recv_sum: i32 = rx.iter().sum();
    assert_eq!(recv_sum, 120);

    let mtx = Arc::new(Mutex::new(0usize));
    let mut stress = Vec::new();
    for _ in 0..8 {
        let mtx = Arc::clone(&mtx);
        stress.push(thread::spawn(move || {
            for _ in 0..10_000 {
                let mut g = mtx.lock().unwrap();
                *g += 1;
            }
        }));
    }
    for h in stress {
        h.join().unwrap();
    }
    assert_eq!(*mtx.lock().unwrap(), 80_000);

    let futex_var = Arc::new(AtomicU32::new(0));
    let fv2 = Arc::clone(&futex_var);
    let waiter = thread::spawn(move || {
        unsafe {
            let ptr = &*fv2 as *const AtomicU32 as *mut libc::c_int;
            loop {
                if fv2.load(Ordering::Acquire) == 1 {
                    break;
                }
                let r = libc::API_VutexPendEx(
                    ptr,
                    libc::LW_OPTION_VUTEX_NOT_EQU,
                    0,
                    libc::LW_OPTION_WAIT_INFINITE,
                );
                if r >= 0 || *libc::__errno() != libc::EINTR {
                    continue;
                }
            }
        }
    });
    thread::sleep(Duration::from_millis(10));
    futex_var.store(1, Ordering::Release);
    unsafe {
        let ptr = &*futex_var as *const AtomicU32 as *mut libc::c_int;
        let flags = libc::LW_OPTION_VUTEX_FLAG_DONTSET
            | libc::LW_OPTION_VUTEX_FLAG_DEEPWAKE
            | libc::LW_OPTION_VUTEX_FLAG_WAKEALL;
        libc::API_VutexPostEx(ptr, 0, flags);
    }
    waiter.join().unwrap();

    println!("[PASS] Mutex + Condvar + RwLock + Once + mpsc + vutex stress");
}

fn check_net_tcp_udp() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("TcpListener::bind");
    let addr = listener.local_addr().expect("listener local_addr");
    listener.set_nonblocking(true).expect("listener set_nonblocking");
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
    listener.set_nonblocking(false).expect("listener blocking");

    let srv = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buf = [0u8; 5];
        stream.read_exact(&mut buf).expect("srv read_exact");
        assert_eq!(&buf, b"ping!");
        stream.write_all(b"pong!").expect("srv write_all");
    });

    let mut client = TcpStream::connect(addr).expect("TcpStream::connect");
    client.set_nonblocking(true).expect("client set_nonblocking");
    let mut tmp = [0u8; 8];
    assert_eq!(client.read(&mut tmp).unwrap_err().kind(), ErrorKind::WouldBlock);
    client.set_nonblocking(false).expect("client blocking");
    client.write_all(b"ping!").expect("client write_all");
    let mut resp = [0u8; 5];
    client.read_exact(&mut resp).expect("client read_exact");
    assert_eq!(&resp, b"pong!");
    srv.join().unwrap();

    let udp_a = UdpSocket::bind("127.0.0.1:0").expect("udp_a bind");
    let udp_b = UdpSocket::bind("127.0.0.1:0").expect("udp_b bind");
    udp_b.set_nonblocking(true).expect("udp_b nonblocking");
    let mut ubuf = [0u8; 16];
    assert_eq!(udp_b.recv_from(&mut ubuf).unwrap_err().kind(), ErrorKind::WouldBlock);
    udp_b.set_nonblocking(false).expect("udp_b blocking");
    udp_a.send_to(b"udp-ok", udp_b.local_addr().unwrap()).expect("udp send_to");
    let (n, _) = udp_b.recv_from(&mut ubuf).expect("udp recv_from");
    assert_eq!(&ubuf[..n], b"udp-ok");

    println!("[PASS] TcpListener + TcpStream + UdpSocket + O_NONBLOCK");
}

fn check_process_spawn() {
    let fork_ret = unsafe { libc::fork() };
    assert_eq!(fork_ret, -1);
    let fork_err = unsafe { *libc::__errno() };
    assert_eq!(fork_err, libc::ENOSYS);

    let exe = env::current_exe().expect("current_exe");
    let exe_dir = exe.parent().expect("exe parent");
    let exe_name = exe.file_name().expect("exe file_name");
    let rel_exe = Path::new(".").join(exe_name);

    let mut pre_exec_cmd = Command::new(&exe);
    unsafe {
        pre_exec_cmd.pre_exec(|| Ok(()));
    }
    let pre_exec_err = pre_exec_cmd.status().unwrap_err();
    assert_eq!(pre_exec_err.kind(), ErrorKind::Unsupported);

    let mut child = Command::new(&rel_exe)
        .arg("--child-echo")
        .current_dir(exe_dir)
        .env("SUITE_CHILD_TOKEN", "sylixos_spawn_ok")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn relative child with current_dir");

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        stdin.write_all(b"hello-pipe\n").expect("write child stdin");
    }
    let out = child.wait_with_output().expect("wait_with_output");
    assert!(out.status.success(), "child failed: {:?}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("ECHO:hello-pipe"), "unexpected stdout: {stdout}");
    assert!(stdout.contains("TOKEN:sylixos_spawn_ok"), "unexpected stdout: {stdout}");
    assert!(stderr.contains("ERR:ok"), "unexpected stderr: {stderr}");

    let status42 = Command::new(&exe)
        .args(["--child-echo", "--exit42"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn exit42");
    assert_eq!(status42.code(), Some(42));

    let prev_cwd = env::current_dir().expect("save cwd");
    let rel_root = PathBuf::from(format!("/tmp/std_suite_rel_cwd_{}", std::process::id()));
    let rel_sub = rel_root.join("sub");
    let _ = fs::remove_dir_all(&rel_root);
    fs::create_dir_all(&rel_sub).expect("create rel_sub");
    let rel_child = rel_sub.join(exe_name);
    fs::copy(&exe, &rel_child).expect("copy exe for relative cwd test");
    env::set_current_dir(&rel_root).expect("chdir rel_root");
    let rel_out = Command::new(&rel_exe)
        .arg("--child-echo")
        .current_dir("sub")
        .env("SUITE_CHILD_TOKEN", "rel_cwd_ok")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut c| {
            c.stdin.as_mut().unwrap().write_all(b"rel-msg\n").unwrap();
            c.wait_with_output()
        })
        .expect("spawn relative current_dir child");
    env::set_current_dir(&prev_cwd).expect("restore cwd");
    let _ = fs::remove_dir_all(&rel_root);
    assert!(rel_out.status.success(), "relative current_dir child failed: {:?}", rel_out.status);
    let rel_stdout = String::from_utf8_lossy(&rel_out.stdout);
    assert!(rel_stdout.contains("ECHO:rel-msg"), "unexpected rel stdout: {rel_stdout}");
    assert!(rel_stdout.contains("TOKEN:rel_cwd_ok"), "unexpected rel stdout: {rel_stdout}");
    assert!(rel_stdout.contains("sub"), "unexpected rel cwd stdout: {rel_stdout}");

    let exit_t0 = Instant::now();
    let exit_bg_status = Command::new(&exe)
        .arg("--child-exit-with-bg")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("spawn child-exit-with-bg");
    let exit_elapsed = exit_t0.elapsed();
    {
        use std::os::unix::process::ExitStatusExt;
        let raw_st = exit_bg_status.into_raw();
        assert!(
            exit_bg_status.code() == Some(42)
                || (exit_bg_status.signal() == Some(libc::SIGKILL) && (raw_st & 0xff) == 42),
            "unexpected exit_bg_status: {exit_bg_status:?} raw=0x{raw_st:x}"
        );
    }
    assert!(
        exit_elapsed < Duration::from_secs(1),
        "std::process::exit(42) blocked on bg thread: {exit_elapsed:?}"
    );

    println!("[PASS] Command posix_spawn + current_dir + pipes + pre_exec Unsupported + fork ENOSYS");
}

fn run_child_exit_with_bg() {
    unsafe {
        libc::vprocExitModeSet(libc::getpid(), 0);
    }
    let started = Arc::new(AtomicBool::new(false));
    let started2 = Arc::clone(&started);
    thread::spawn(move || {
        started2.store(true, Ordering::Release);
        thread::sleep(Duration::from_secs(5));
    });
    while !started.load(Ordering::Acquire) {
        thread::yield_now();
    }
    std::process::exit(42);
}

fn run_child_echo(exit42: bool) {
    if exit42 {
        std::process::exit(42);
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    let tok = env::var("SUITE_CHILD_TOKEN").unwrap_or_default();
    let cwd = env::current_dir().unwrap();
    println!("ECHO:{}", input.trim());
    println!("TOKEN:{tok}");
    println!("CWD:{}", cwd.display());
    eprintln!("ERR:ok");
}

fn run_exit_force_joined() {
    let mut mode: libc::c_int = -1;
    unsafe {
        libc::vprocExitModeGet(libc::getpid(), &mut mode);
    }
    let shared = Arc::new(Mutex::new(0usize));
    let mut handles = Vec::new();
    for i in 0..4 {
        let shared = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            thread_local! {
                static VAL: std::cell::Cell<u32> = const { std::cell::Cell::new(7) };
            }
            VAL.with(|v| v.set(v.get() + i));
            let mut g = shared.lock().unwrap();
            *g += 1;
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(*shared.lock().unwrap(), 4);
    println!("[PASS] VPROC_EXIT_FORCE joined mode={mode}");
}

fn run_exit_force_daemon() {
    let ready = Arc::new(AtomicBool::new(false));
    let ready2 = Arc::clone(&ready);
    thread::spawn(move || {
        thread_local! {
            static DAEMON_SLOT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
        }
        DAEMON_SLOT.with(|s| *s.borrow_mut() = "daemon-active".to_string());
        ready2.store(true, Ordering::Release);
        loop {
            thread::sleep(Duration::from_millis(50));
        }
    });
    while !ready.load(Ordering::Acquire) {
        thread::yield_now();
    }
    let worker = thread::spawn(|| 77u32);
    assert_eq!(worker.join().unwrap(), 77);
    println!("[PASS] VPROC_EXIT_FORCE daemon safe exit");
}

fn run_cdylib_test(so_path: &str) {
    let c_path = CString::new(so_path).expect("CString so_path");
    unsafe {
        let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        assert!(!handle.is_null(), "dlopen failed for {so_path}");
        let sym_compute = CStr::from_bytes_with_nul_unchecked(b"plugin_compute\0");
        let ptr_compute = libc::dlsym(handle, sym_compute.as_ptr());
        assert!(!ptr_compute.is_null(), "dlsym plugin_compute failed");
        let fn_compute: extern "C" fn(u64, u64) -> u64 = std::mem::transmute(ptr_compute);
        assert_eq!(fn_compute(3, 4), 17);
        assert_eq!(fn_compute(5, 5), 27);

        let sym_tls = CStr::from_bytes_with_nul_unchecked(b"plugin_tls_check\0");
        let ptr_tls = libc::dlsym(handle, sym_tls.as_ptr());
        assert!(!ptr_tls.is_null(), "dlsym plugin_tls_check failed");
        let fn_tls: extern "C" fn(u32) -> u32 = std::mem::transmute(ptr_tls);
        assert_eq!(fn_tls(5), 0x105);
        assert_eq!(fn_tls(2), 0x107);
    }
    println!("[PASS] cdylib dlopen + dlsym ({so_path})");
}

fn run_vutex_shm_worker(shm_path: &str, iters: usize) {
    let fd = unsafe {
        let c_path = CString::new(shm_path).unwrap();
        libc::open(c_path.as_ptr(), libc::O_RDWR, 0)
    };
    assert!(fd >= 0, "open shm file failed: errno={}", unsafe { *libc::__errno() });
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    assert_ne!(ptr, libc::MAP_FAILED, "mmap MAP_SHARED failed: errno={}", unsafe { *libc::__errno() });
    let lock_word = unsafe { &*(ptr as *const AtomicU32) };
    let counter = unsafe { &*((ptr as *const u8).add(64) as *const AtomicU32) };
    let lock_raw = ptr as *mut libc::c_int;
    let wake_flags = libc::LW_OPTION_VUTEX_FLAG_DONTSET
        | libc::LW_OPTION_VUTEX_FLAG_DEEPWAKE
        | libc::LW_OPTION_VUTEX_FLAG_WAKEALL;

    for _ in 0..iters {
        loop {
            if lock_word.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_ok() {
                break;
            }
            unsafe {
                libc::API_VutexPendEx(
                    lock_raw,
                    libc::LW_OPTION_VUTEX_NOT_EQU,
                    1,
                    libc::LW_OPTION_WAIT_INFINITE,
                );
            }
        }
        let v = counter.load(Ordering::Relaxed);
        counter.store(v + 1, Ordering::Relaxed);
        lock_word.store(0, Ordering::Release);
        unsafe {
            libc::API_VutexPostEx(lock_raw, 0, wake_flags);
        }
    }
    unsafe {
        libc::munmap(ptr, 4096);
        libc::close(fd);
    }
}

fn check_multiprocess_vutex() {
    let shm_path = format!("/tmp/std_suite_vutex_{}.shm", std::process::id());
    {
        let f = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(true)
            .open(&shm_path)
            .expect("create shm file");
        f.set_len(4096).expect("set_len shm file");
    }
    let fd = unsafe {
        let c_path = CString::new(shm_path.as_str()).unwrap();
        libc::open(c_path.as_ptr(), libc::O_RDWR, 0)
    };
    assert!(fd >= 0);
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        let err = unsafe { *libc::__errno() };
        unsafe {
            libc::close(fd);
        }
        let _ = fs::remove_file(&shm_path);
        println!("[INFO] MAP_SHARED file mmap unsupported (errno={err}), skipping shm worker");
        return;
    }
    unsafe {
        std::ptr::write_bytes(ptr, 0, 4096);
    }
    let exe = env::current_exe().unwrap();
    let procs = 4usize;
    let iters = 2000usize;
    let mut children = Vec::new();
    for _ in 0..procs {
        children.push(
            Command::new(&exe)
                .args(["--vutex-shm-worker", &shm_path, &iters.to_string()])
                .spawn()
                .expect("spawn vutex worker"),
        );
    }
    for mut c in children {
        let st = c.wait().expect("wait vutex worker");
        assert!(st.success(), "vutex worker failed: {st:?}");
    }
    let counter = unsafe { &*((ptr as *const u8).add(64) as *const AtomicU32) };
    let total = counter.load(Ordering::Acquire);
    assert_eq!(total as usize, procs * iters, "multiprocess vutex counter mismatch: {total}");
    unsafe {
        libc::munmap(ptr, 4096);
        libc::close(fd);
    }
    let _ = fs::remove_file(&shm_path);
    println!("[PASS] multi-process shared vutex ({procs} procs x {iters} iters = {total})");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 {
        match args[1].as_str() {
            "--child-echo" => {
                let exit42 = args.get(2).is_some_and(|a| a == "--exit42");
                run_child_echo(exit42);
                return;
            }
            "--child-exit-with-bg" => {
                run_child_exit_with_bg();
                return;
            }
            "--exit-force-joined" => {
                run_exit_force_joined();
                return;
            }
            "--exit-force-daemon" => {
                run_exit_force_daemon();
                return;
            }
            "--cdylib-test" => {
                let so_path = args.get(2).expect("missing .so path");
                run_cdylib_test(so_path);
                return;
            }
            "--vutex-shm-worker" => {
                let shm_path = args.get(2).expect("missing shm path");
                let iters: usize = args.get(3).expect("missing iters").parse().unwrap();
                run_vutex_shm_worker(shm_path, iters);
                return;
            }
            other => panic!("unknown arg: {other}"),
        }
    }

    check_build_and_macros();
    check_env_and_paths();
    check_fs_and_times();
    check_time_and_random();
    check_backtrace();
    check_thread_and_tls();
    check_sync_and_vutex_stress();
    check_net_tcp_udp();
    check_process_spawn();
    check_multiprocess_vutex();
    println!("ALL STD-SUITE CHECKS PASSED");
}
