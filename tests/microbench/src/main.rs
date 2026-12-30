use std::alloc::{alloc, dealloc, Layout};
use std::cell::{Cell, RefCell};
use std::env;
use std::hint::black_box;
#[cfg(target_os = "sylixos")]
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Condvar, Mutex};
use std::thread;
#[cfg(target_os = "sylixos")]
use std::time::Duration;
use std::time::Instant;

struct Stats {
    mean: f64,
    p50: f64,
    p95: f64,
    p99: f64,
}

fn summarize_ns(samples: &mut [u64]) -> Stats {
    if samples.is_empty() {
        return Stats {
            mean: 0.0,
            p50: 0.0,
            p95: 0.0,
            p99: 0.0,
        };
    }
    samples.sort_unstable();
    let sum: u128 = samples.iter().map(|&v| v as u128).sum();
    let n = samples.len();
    let pct = |num: usize, den: usize| -> f64 {
        let idx = (n.saturating_sub(1) * num) / den;
        samples[idx] as f64
    };
    Stats {
        mean: (sum as f64) / (n as f64),
        p50: pct(50, 100),
        p95: pct(95, 100),
        p99: pct(99, 100),
    }
}

struct PollCaseResult {
    requested_fds: usize,
    actual_fds: usize,
    status: &'static str,
    idle_mean_us: f64,
    idle_p50_us: f64,
    idle_p95_us: f64,
    idle_p99_us: f64,
    idle_us_per_fd: f64,
    ready1_mean_us: f64,
    ready1_p50_us: f64,
    ready1_p95_us: f64,
}

fn run_poll_bench(quick: bool) -> Vec<PollCaseResult> {
    let counts = [16usize, 128, 512, 1024];
    let iters = if quick { 60usize } else { 300usize };
    let warmup = if quick { 10usize } else { 30usize };
    let mut results = Vec::with_capacity(counts.len());

    for &target_fds in &counts {
        let pairs_needed = target_fds / 2;
        let mut fds: Vec<libc::c_int> = Vec::with_capacity(target_fds);
        let mut ok = true;
        for _ in 0..pairs_needed {
            let mut sv = [-1 as libc::c_int; 2];
            let rc = unsafe {
                libc::socketpair(
                    libc::AF_UNIX,
                    libc::SOCK_STREAM | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
                    0,
                    sv.as_mut_ptr(),
                )
            };
            if rc != 0 {
                ok = false;
                break;
            }
            fds.push(sv[0]);
            fds.push(sv[1]);
        }

        if !ok || fds.len() < target_fds {
            let actual = fds.len();
            for fd in fds {
                unsafe { libc::close(fd) };
            }
            results.push(PollCaseResult {
                requested_fds: target_fds,
                actual_fds: actual,
                status: "skipped_fd_limit",
                idle_mean_us: 0.0,
                idle_p50_us: 0.0,
                idle_p95_us: 0.0,
                idle_p99_us: 0.0,
                idle_us_per_fd: 0.0,
                ready1_mean_us: 0.0,
                ready1_p50_us: 0.0,
                ready1_p95_us: 0.0,
            });
            continue;
        }

        let mut pfds: Vec<libc::pollfd> = fds
            .iter()
            .map(|&fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();

        for _ in 0..warmup {
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 0) };
            assert!(rc >= 0, "poll warmup failed");
        }

        let mut idle_samples = Vec::with_capacity(iters);
        for _ in 0..iters {
            let t0 = Instant::now();
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 0) };
            let dt = t0.elapsed().as_nanos() as u64;
            assert_eq!(rc, 0, "expected 0 ready fds in idle poll");
            idle_samples.push(dt);
        }

        let last_write_fd = fds[fds.len() - 1];
        let byte = [0x5au8; 1];
        let wr = unsafe { libc::write(last_write_fd, byte.as_ptr().cast(), 1) };
        assert_eq!(wr, 1, "write to trigger ready1 poll failed");

        for _ in 0..warmup {
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 0) };
            assert!(rc >= 1, "ready1 poll warmup failed");
        }

        let mut ready1_samples = Vec::with_capacity(iters);
        for _ in 0..iters {
            let t0 = Instant::now();
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, 0) };
            let dt = t0.elapsed().as_nanos() as u64;
            assert!(rc >= 1, "expected >=1 ready fd in ready1 poll");
            ready1_samples.push(dt);
        }

        for fd in fds {
            unsafe { libc::close(fd) };
        }

        let idle_st = summarize_ns(&mut idle_samples);
        let ready_st = summarize_ns(&mut ready1_samples);
        results.push(PollCaseResult {
            requested_fds: target_fds,
            actual_fds: target_fds,
            status: "ok",
            idle_mean_us: idle_st.mean / 1000.0,
            idle_p50_us: idle_st.p50 / 1000.0,
            idle_p95_us: idle_st.p95 / 1000.0,
            idle_p99_us: idle_st.p99 / 1000.0,
            idle_us_per_fd: (idle_st.mean / 1000.0) / (target_fds as f64),
            ready1_mean_us: ready_st.mean / 1000.0,
            ready1_p50_us: ready_st.p50 / 1000.0,
            ready1_p95_us: ready_st.p95 / 1000.0,
        });
    }

    results
}

static TLS_DTOR_COUNT: AtomicUsize = AtomicUsize::new(0);
static ATOMIC_BASE: AtomicU64 = AtomicU64::new(0x1234_5678);

struct DtorGuard(u64);

impl Drop for DtorGuard {
    fn drop(&mut self) {
        black_box(self.0);
        TLS_DTOR_COUNT.fetch_add(1, Ordering::Relaxed);
    }
}

thread_local! {
    static TL_HOT: Cell<u64> = const { Cell::new(0x1234_5678) };
    static TL_D0: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D1: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D2: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D3: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D4: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D5: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D6: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
    static TL_D7: RefCell<Option<DtorGuard>> = const { RefCell::new(None) };
}

#[inline(never)]
fn read_tls_noinline() -> u64 {
    TL_HOT.with(|c| black_box(c.get()))
}

#[inline(never)]
fn rw_tls_noinline(delta: u64) -> u64 {
    TL_HOT.with(|c| {
        let v = c.get().wrapping_add(black_box(delta));
        c.set(v);
        black_box(v)
    })
}

#[inline(never)]
fn read_atomic_noinline() -> u64 {
    black_box(ATOMIC_BASE.load(Ordering::Relaxed))
}

#[inline(never)]
fn read_stack_noinline(c: &Cell<u64>) -> u64 {
    black_box(c.get())
}

struct EmutlsResult {
    ops: usize,
    tls_read_ns: f64,
    tls_read_write_ns: f64,
    atomic_relaxed_ns: f64,
    stack_cell_ns: f64,
    tls_vs_stack_ratio: f64,
    thread_iters: usize,
    bare_spawn_join_us: f64,
    tls_dtor_spawn_join_us: f64,
    dtor_overhead_us: f64,
    dtors_verified: usize,
}

fn run_emutls_bench(quick: bool) -> EmutlsResult {
    let ops = if quick { 200_000usize } else { 2_000_000usize };
    let thread_iters = if quick { 24usize } else { 80usize };

    let t0 = Instant::now();
    let mut acc = 0u64;
    for _ in 0..ops {
        acc = acc.wrapping_add(read_tls_noinline());
    }
    black_box(acc);
    let tls_read_ns = (t0.elapsed().as_nanos() as f64) / (ops as f64);

    let t1 = Instant::now();
    let mut acc_rw = 0u64;
    for i in 0..ops {
        acc_rw = acc_rw.wrapping_add(rw_tls_noinline((i as u64) & 1));
    }
    black_box(acc_rw);
    let tls_read_write_ns = (t1.elapsed().as_nanos() as f64) / (ops as f64);

    let t2 = Instant::now();
    let mut acc2 = 0u64;
    for _ in 0..ops {
        acc2 = acc2.wrapping_add(read_atomic_noinline());
    }
    black_box(acc2);
    let atomic_relaxed_ns = (t2.elapsed().as_nanos() as f64) / (ops as f64);

    let local_cell = Cell::new(0x1234_5678u64);
    let t3 = Instant::now();
    let mut acc3 = 0u64;
    for _ in 0..ops {
        acc3 = acc3.wrapping_add(read_stack_noinline(&local_cell));
    }
    black_box(acc3);
    let stack_cell_ns = (t3.elapsed().as_nanos() as f64) / (ops as f64);

    let tb0 = Instant::now();
    for i in 0..thread_iters {
        let h = thread::spawn(move || black_box(i as u64));
        black_box(h.join().expect("bare thread join"));
    }
    let bare_spawn_join_us = (tb0.elapsed().as_nanos() as f64) / (thread_iters as f64 * 1000.0);

    TLS_DTOR_COUNT.store(0, Ordering::SeqCst);
    let td0 = Instant::now();
    for i in 0..thread_iters {
        let h = thread::spawn(move || {
            let v = i as u64;
            TL_D0.with(|c| *c.borrow_mut() = Some(DtorGuard(v)));
            TL_D1.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 1)));
            TL_D2.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 2)));
            TL_D3.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 3)));
            TL_D4.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 4)));
            TL_D5.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 5)));
            TL_D6.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 6)));
            TL_D7.with(|c| *c.borrow_mut() = Some(DtorGuard(v + 7)));
            black_box(TL_HOT.with(|c| c.get()))
        });
        black_box(h.join().expect("tls dtor thread join"));
    }
    let tls_dtor_spawn_join_us =
        (td0.elapsed().as_nanos() as f64) / (thread_iters as f64 * 1000.0);
    let dtors_verified = TLS_DTOR_COUNT.load(Ordering::SeqCst);
    assert_eq!(dtors_verified, thread_iters * 8, "TLS destructor count mismatch");

    EmutlsResult {
        ops,
        tls_read_ns,
        tls_read_write_ns,
        atomic_relaxed_ns,
        stack_cell_ns,
        tls_vs_stack_ratio: if stack_cell_ns > 0.0 {
            tls_read_ns / stack_cell_ns
        } else {
            0.0
        },
        thread_iters,
        bare_spawn_join_us,
        tls_dtor_spawn_join_us,
        dtor_overhead_us: tls_dtor_spawn_join_us - bare_spawn_join_us,
        dtors_verified,
    }
}

struct MutexContentionPoint {
    threads: usize,
    total_ops: usize,
    ns_per_op: f64,
    mops_per_sec: f64,
}

struct HerdPoint {
    waiters: usize,
    rounds: usize,
    post_mean_us: f64,
    post_p95_us: f64,
    first_wake_mean_us: f64,
    kernel_wakes_per_post: f64,
    user_wakeups_per_post: f64,
    herd_amplification: f64,
}

struct VutexResult {
    uncontended_mutex_ns: f64,
    condvar_pingpong_half_us: f64,
    mutex_contention: Vec<MutexContentionPoint>,
    herd: Vec<HerdPoint>,
}

fn bench_mutex_contention(threads: usize, ops_per_thread: usize) -> MutexContentionPoint {
    let lock = Arc::new(Mutex::new(0u64));
    let barrier = Arc::new(Barrier::new(threads));
    let t0 = Arc::new(Mutex::new(None::<Instant>));
    let mut handles = Vec::with_capacity(threads);

    for tid in 0..threads {
        let lock = Arc::clone(&lock);
        let barrier = Arc::clone(&barrier);
        let t0 = Arc::clone(&t0);
        handles.push(thread::spawn(move || {
            barrier.wait();
            if tid == 0 {
                *t0.lock().unwrap() = Some(Instant::now());
            }
            for _ in 0..ops_per_thread {
                let mut g = lock.lock().unwrap();
                *g = g.wrapping_add(1);
            }
        }));
    }
    for h in handles {
        h.join().expect("mutex contention thread join");
    }
    let elapsed_ns = t0.lock().unwrap().unwrap().elapsed().as_nanos() as f64;
    let total_ops = threads * ops_per_thread;
    assert_eq!(*lock.lock().unwrap(), total_ops as u64);
    let ns_per_op = elapsed_ns / (total_ops as f64);
    let mops_per_sec = (total_ops as f64) / (elapsed_ns / 1000.0);
    MutexContentionPoint {
        threads,
        total_ops,
        ns_per_op,
        mops_per_sec,
    }
}

fn bench_condvar_pingpong(rounds: usize) -> f64 {
    let pair = Arc::new((Mutex::new(0usize), Condvar::new()));
    let pair_bg = Arc::clone(&pair);
    let bg = thread::spawn(move || {
        let (mtx, cv) = &*pair_bg;
        let mut g = mtx.lock().unwrap();
        for r in 0..rounds {
            while *g != 2 * r + 1 {
                g = cv.wait(g).unwrap();
            }
            *g = 2 * r + 2;
            cv.notify_one();
        }
    });

    let (mtx, cv) = &*pair;
    let t0 = Instant::now();
    {
        let mut g = mtx.lock().unwrap();
        for r in 0..rounds {
            *g = 2 * r + 1;
            cv.notify_one();
            while *g != 2 * r + 2 {
                g = cv.wait(g).unwrap();
            }
        }
    }
    let dt_us = (t0.elapsed().as_nanos() as f64) / 1000.0;
    bg.join().expect("condvar pingpong join");
    dt_us / ((rounds * 2) as f64)
}

#[cfg(target_os = "sylixos")]
fn bench_vutex_herd(waiters: usize, rounds: usize) -> HerdPoint {
    struct Shared {
        word: AtomicU32,
        sleeping: AtomicUsize,
        woke_this_round: AtomicUsize,
        token_taken: AtomicBool,
        done: AtomicBool,
        first_wake_ns: AtomicU64,
        round_start_base: Instant,
    }

    let shared = Arc::new(Shared {
        word: AtomicU32::new(0),
        sleeping: AtomicUsize::new(0),
        woke_this_round: AtomicUsize::new(0),
        token_taken: AtomicBool::new(false),
        done: AtomicBool::new(false),
        first_wake_ns: AtomicU64::new(0),
        round_start_base: Instant::now(),
    });

    let mut handles = Vec::with_capacity(waiters);
    for _ in 0..waiters {
        let s = Arc::clone(&shared);
        handles.push(thread::spawn(move || {
            let mut local_gen = 0u32;
            let ptr = &s.word as *const AtomicU32 as *mut libc::c_int;
            loop {
                if s.done.load(Ordering::Acquire) {
                    break;
                }
                let cur = s.word.load(Ordering::Acquire);
                if cur == local_gen {
                    s.sleeping.fetch_add(1, Ordering::AcqRel);
                    let _ = unsafe {
                        libc::API_VutexPendEx(
                            ptr,
                            libc::LW_OPTION_VUTEX_NOT_EQU,
                            local_gen as libc::c_int,
                            libc::LW_OPTION_WAIT_INFINITE,
                        )
                    };
                    s.sleeping.fetch_sub(1, Ordering::AcqRel);
                    if s.done.load(Ordering::Acquire) {
                        break;
                    }
                    let now_ns = s.round_start_base.elapsed().as_nanos() as u64;
                    if !s.token_taken.swap(true, Ordering::AcqRel) {
                        s.first_wake_ns.store(now_ns, Ordering::Release);
                    }
                    s.woke_this_round.fetch_add(1, Ordering::AcqRel);
                    local_gen = s.word.load(Ordering::Acquire);
                } else {
                    local_gen = cur;
                }
            }
        }));
    }

    let ptr = &shared.word as *const AtomicU32 as *mut libc::c_int;
    let wake_flags = libc::LW_OPTION_VUTEX_FLAG_DONTSET
        | libc::LW_OPTION_VUTEX_FLAG_DEEPWAKE
        | libc::LW_OPTION_VUTEX_FLAG_WAKEALL;

    let mut post_samples = Vec::with_capacity(rounds);
    let mut first_wake_samples = Vec::with_capacity(rounds);
    let mut total_kernel_wakes = 0usize;
    let mut total_user_wakeups = 0usize;

    for r in 0..rounds {
        let spin_deadline = Instant::now() + Duration::from_millis(200);
        while shared.sleeping.load(Ordering::Acquire) < waiters && Instant::now() < spin_deadline {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(2));

        shared.woke_this_round.store(0, Ordering::Release);
        shared.token_taken.store(false, Ordering::Release);
        shared.first_wake_ns.store(0, Ordering::Release);

        let before_ns = shared.round_start_base.elapsed().as_nanos() as u64;
        shared.word.store((r + 1) as u32, Ordering::Release);
        let t0 = Instant::now();
        let kw = unsafe { libc::API_VutexPostEx(ptr, 0, wake_flags) };
        let post_ns = t0.elapsed().as_nanos() as u64;
        post_samples.push(post_ns);
        if kw > 0 {
            total_kernel_wakes += kw as usize;
        }

        let wait_deadline = Instant::now() + Duration::from_millis(200);
        while shared.woke_this_round.load(Ordering::Acquire) < waiters
            && Instant::now() < wait_deadline
        {
            thread::yield_now();
        }
        let woke = shared.woke_this_round.load(Ordering::Acquire);
        total_user_wakeups += woke;
        let first_ns = shared.first_wake_ns.load(Ordering::Acquire);
        if first_ns >= before_ns {
            first_wake_samples.push(first_ns - before_ns);
        }
    }

    shared.done.store(true, Ordering::Release);
    shared.word.store((rounds + 999) as u32, Ordering::Release);
    let _ = unsafe { libc::API_VutexPostEx(ptr, 0, wake_flags) };
    for h in handles {
        h.join().expect("vutex herd waiter join");
    }

    let post_st = summarize_ns(&mut post_samples);
    let wake_st = summarize_ns(&mut first_wake_samples);
    let user_per_post = (total_user_wakeups as f64) / (rounds as f64);
    HerdPoint {
        waiters,
        rounds,
        post_mean_us: post_st.mean / 1000.0,
        post_p95_us: post_st.p95 / 1000.0,
        first_wake_mean_us: wake_st.mean / 1000.0,
        kernel_wakes_per_post: (total_kernel_wakes as f64) / (rounds as f64),
        user_wakeups_per_post: user_per_post,
        herd_amplification: user_per_post,
    }
}

#[cfg(not(target_os = "sylixos"))]
fn bench_vutex_herd(_waiters: usize, _rounds: usize) -> HerdPoint {
    HerdPoint {
        waiters: _waiters,
        rounds: 0,
        post_mean_us: 0.0,
        post_p95_us: 0.0,
        first_wake_mean_us: 0.0,
        kernel_wakes_per_post: 0.0,
        user_wakeups_per_post: 0.0,
        herd_amplification: 0.0,
    }
}

fn run_vutex_bench(quick: bool) -> VutexResult {
    let uncontended_ops = if quick { 100_000usize } else { 500_000usize };
    let mtx = Mutex::new(0u64);
    let t0 = Instant::now();
    for _ in 0..uncontended_ops {
        let mut g = mtx.lock().unwrap();
        *g = g.wrapping_add(1);
        black_box(*g);
    }
    let uncontended_mutex_ns = (t0.elapsed().as_nanos() as f64) / (uncontended_ops as f64);

    let pingpong_rounds = if quick { 200usize } else { 1000usize };
    let condvar_pingpong_half_us = bench_condvar_pingpong(pingpong_rounds);

    let ops_per_thread = if quick { 20_000usize } else { 100_000usize };
    let mut mutex_contention = Vec::new();
    for &t in &[2usize, 4, 8] {
        mutex_contention.push(bench_mutex_contention(t, ops_per_thread));
    }

    let mut herd = Vec::new();
    if cfg!(target_os = "sylixos") {
        let herd_rounds = if quick { 15usize } else { 40usize };
        for &w in &[2usize, 4, 8] {
            herd.push(bench_vutex_herd(w, herd_rounds));
        }
    }

    VutexResult {
        uncontended_mutex_ns,
        condvar_pingpong_half_us,
        mutex_contention,
        herd,
    }
}

#[repr(align(8))]
struct Align8Obj([u64; 4]);

#[repr(align(16))]
struct Align16Obj([u64; 4]);

struct AllocPoint {
    size: usize,
    iters: usize,
    align8_ns: f64,
    align16_ns: f64,
    align8_mops: f64,
    align16_mops: f64,
    penalty_ratio: f64,
}

struct AllocResult {
    sizes: Vec<AllocPoint>,
    box_align8_ns: f64,
    box_align16_ns: f64,
    box_penalty_ratio: f64,
}

fn bench_layout_pair(size: usize, align: usize, iters: usize) -> f64 {
    let layout = Layout::from_size_align(size, align).expect("valid layout");
    let t0 = Instant::now();
    for i in 0..iters {
        let p = unsafe { alloc(layout) };
        assert!(!p.is_null(), "alloc returned null");
        assert_eq!((p as usize) & (align - 1), 0, "misaligned pointer");
        unsafe {
            p.write_volatile((i & 0xff) as u8);
            black_box(p.read_volatile());
            dealloc(p, layout);
        }
    }
    (t0.elapsed().as_nanos() as f64) / (iters as f64)
}

fn run_alloc_bench(quick: bool) -> AllocResult {
    let iters = if quick { 50_000usize } else { 300_000usize };
    let sizes_list = [16usize, 64, 256, 4096];
    let mut sizes = Vec::with_capacity(sizes_list.len());

    for &sz in &sizes_list {
        let a8 = bench_layout_pair(sz, 8, iters);
        let a16 = bench_layout_pair(sz, 16, iters);
        sizes.push(AllocPoint {
            size: sz,
            iters,
            align8_ns: a8,
            align16_ns: a16,
            align8_mops: if a8 > 0.0 { 1000.0 / a8 } else { 0.0 },
            align16_mops: if a16 > 0.0 { 1000.0 / a16 } else { 0.0 },
            penalty_ratio: if a8 > 0.0 { a16 / a8 } else { 0.0 },
        });
    }

    let t0 = Instant::now();
    for i in 0..iters {
        let p = black_box(Box::into_raw(Box::new(Align8Obj([i as u64, 1, 2, 3]))));
        let b = unsafe { Box::from_raw(p) };
        black_box(b.0[0]);
    }
    let box_align8_ns = (t0.elapsed().as_nanos() as f64) / (iters as f64);

    let t1 = Instant::now();
    for i in 0..iters {
        let p = black_box(Box::into_raw(Box::new(Align16Obj([i as u64, 1, 2, 3]))));
        assert_eq!((p as usize) & 15, 0, "Align16Obj box misaligned");
        let b = unsafe { Box::from_raw(p) };
        black_box(b.0[0]);
    }
    let box_align16_ns = (t1.elapsed().as_nanos() as f64) / (iters as f64);

    AllocResult {
        sizes,
        box_align8_ns,
        box_align16_ns,
        box_penalty_ratio: if box_align8_ns > 0.0 {
            box_align16_ns / box_align8_ns
        } else {
            0.0
        },
    }
}

fn print_json(poll: &[PollCaseResult], emutls: &EmutlsResult, vutex: &VutexResult, alloc_res: &AllocResult) {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"os\": \"{os}\",\n"));
    out.push_str(&format!("  \"arch\": \"{arch}\",\n"));

    out.push_str("  \"poll\": [\n");
    for (i, p) in poll.iter().enumerate() {
        let comma = if i + 1 < poll.len() { "," } else { "" };
        out.push_str(&format!(
            "    {{\"requested_fds\": {}, \"actual_fds\": {}, \"status\": \"{}\", \"idle_mean_us\": {:.3}, \"idle_p50_us\": {:.3}, \"idle_p95_us\": {:.3}, \"idle_p99_us\": {:.3}, \"idle_us_per_fd\": {:.4}, \"ready1_mean_us\": {:.3}, \"ready1_p50_us\": {:.3}, \"ready1_p95_us\": {:.3}}}{comma}\n",
            p.requested_fds, p.actual_fds, p.status, p.idle_mean_us, p.idle_p50_us, p.idle_p95_us, p.idle_p99_us, p.idle_us_per_fd, p.ready1_mean_us, p.ready1_p50_us, p.ready1_p95_us
        ));
    }
    out.push_str("  ],\n");

    out.push_str(&format!(
        "  \"emutls\": {{\"ops\": {}, \"tls_read_ns\": {:.3}, \"tls_read_write_ns\": {:.3}, \"atomic_relaxed_ns\": {:.3}, \"stack_cell_ns\": {:.3}, \"tls_vs_stack_ratio\": {:.3}, \"thread_iters\": {}, \"bare_spawn_join_us\": {:.3}, \"tls_dtor_spawn_join_us\": {:.3}, \"dtor_overhead_us\": {:.3}, \"dtors_verified\": {}}},\n",
        emutls.ops, emutls.tls_read_ns, emutls.tls_read_write_ns, emutls.atomic_relaxed_ns, emutls.stack_cell_ns, emutls.tls_vs_stack_ratio, emutls.thread_iters, emutls.bare_spawn_join_us, emutls.tls_dtor_spawn_join_us, emutls.dtor_overhead_us, emutls.dtors_verified
    ));

    out.push_str("  \"vutex\": {\n");
    out.push_str(&format!(
        "    \"uncontended_mutex_ns\": {:.3},\n",
        vutex.uncontended_mutex_ns
    ));
    out.push_str(&format!(
        "    \"condvar_pingpong_half_us\": {:.3},\n",
        vutex.condvar_pingpong_half_us
    ));
    out.push_str("    \"mutex_contention\": [\n");
    for (i, m) in vutex.mutex_contention.iter().enumerate() {
        let comma = if i + 1 < vutex.mutex_contention.len() { "," } else { "" };
        out.push_str(&format!(
            "      {{\"threads\": {}, \"total_ops\": {}, \"ns_per_op\": {:.3}, \"mops_per_sec\": {:.3}}}{comma}\n",
            m.threads, m.total_ops, m.ns_per_op, m.mops_per_sec
        ));
    }
    out.push_str("    ],\n");
    out.push_str("    \"thundering_herd\": [\n");
    for (i, h) in vutex.herd.iter().enumerate() {
        let comma = if i + 1 < vutex.herd.len() { "," } else { "" };
        out.push_str(&format!(
            "      {{\"waiters\": {}, \"rounds\": {}, \"post_mean_us\": {:.3}, \"post_p95_us\": {:.3}, \"first_wake_mean_us\": {:.3}, \"kernel_wakes_per_post\": {:.3}, \"user_wakeups_per_post\": {:.3}, \"herd_amplification\": {:.3}}}{comma}\n",
            h.waiters, h.rounds, h.post_mean_us, h.post_p95_us, h.first_wake_mean_us, h.kernel_wakes_per_post, h.user_wakeups_per_post, h.herd_amplification
        ));
    }
    out.push_str("    ]\n");
    out.push_str("  },\n");

    out.push_str("  \"alloc_align\": {\n");
    out.push_str("    \"sizes\": [\n");
    for (i, a) in alloc_res.sizes.iter().enumerate() {
        let comma = if i + 1 < alloc_res.sizes.len() { "," } else { "" };
        out.push_str(&format!(
            "      {{\"size\": {}, \"iters\": {}, \"align8_ns\": {:.3}, \"align16_ns\": {:.3}, \"align8_mops\": {:.3}, \"align16_mops\": {:.3}, \"penalty_ratio\": {:.3}}}{comma}\n",
            a.size, a.iters, a.align8_ns, a.align16_ns, a.align8_mops, a.align16_mops, a.penalty_ratio
        ));
    }
    out.push_str("    ],\n");
    out.push_str(&format!(
        "    \"box_align8_ns\": {:.3},\n    \"box_align16_ns\": {:.3},\n    \"box_penalty_ratio\": {:.3}\n",
        alloc_res.box_align8_ns, alloc_res.box_align16_ns, alloc_res.box_penalty_ratio
    ));
    out.push_str("  }\n");
    out.push_str("}");
    println!("{out}");
}

fn print_human(poll: &[PollCaseResult], emutls: &EmutlsResult, vutex: &VutexResult, alloc_res: &AllocResult) {
    println!("=== microbench ({}/{}) ===", env::consts::OS, env::consts::ARCH);
    println!("[1] poll O(n) scaling:");
    for p in poll {
        if p.status != "ok" {
            println!("  fds={:<4} status={} (actual={})", p.requested_fds, p.status, p.actual_fds);
        } else {
            println!(
                "  fds={:<4} idle mean={:.2}us p50={:.2}us p95={:.2}us p99={:.2}us ({:.4}us/fd) | ready1 mean={:.2}us p50={:.2}us p95={:.2}us",
                p.requested_fds, p.idle_mean_us, p.idle_p50_us, p.idle_p95_us, p.idle_p99_us, p.idle_us_per_fd, p.ready1_mean_us, p.ready1_p50_us, p.ready1_p95_us
            );
        }
    }
    println!("[2] emutls read/write & thread lifecycle:");
    println!(
        "  ops={} tls_read={:.2}ns tls_rw={:.2}ns atomic_relaxed={:.2}ns stack_cell={:.2}ns (tls/stack={:.2}x)",
        emutls.ops, emutls.tls_read_ns, emutls.tls_read_write_ns, emutls.atomic_relaxed_ns, emutls.stack_cell_ns, emutls.tls_vs_stack_ratio
    );
    println!(
        "  threads={} bare_spawn_join={:.2}us tls_dtor_spawn_join={:.2}us dtor_overhead={:.2}us dtors_verified={}",
        emutls.thread_iters, emutls.bare_spawn_join_us, emutls.tls_dtor_spawn_join_us, emutls.dtor_overhead_us, emutls.dtors_verified
    );
    println!("[3] vutex / sync contention & thundering herd:");
    println!(
        "  uncontended_mutex={:.2}ns condvar_pingpong_half={:.2}us",
        vutex.uncontended_mutex_ns, vutex.condvar_pingpong_half_us
    );
    for m in &vutex.mutex_contention {
        println!(
            "  mutex_contention threads={} total_ops={} ns_per_op={:.2} ({:.3} Mops/s)",
            m.threads, m.total_ops, m.ns_per_op, m.mops_per_sec
        );
    }
    for h in &vutex.herd {
        println!(
            "  vutex_herd waiters={} rounds={} post_mean={:.2}us post_p95={:.2}us first_wake={:.2}us kern_wakes={:.2} user_wakes={:.2} amp={:.2}x",
            h.waiters, h.rounds, h.post_mean_us, h.post_p95_us, h.first_wake_mean_us, h.kernel_wakes_per_post, h.user_wakeups_per_post, h.herd_amplification
        );
    }
    println!("[4] alloc MIN_ALIGN=8 vs align(16):");
    for a in &alloc_res.sizes {
        println!(
            "  size={:<4} align8={:.2}ns ({:.2} Mops/s) align16={:.2}ns ({:.2} Mops/s) penalty={:.2}x",
            a.size, a.align8_ns, a.align8_mops, a.align16_ns, a.align16_mops, a.penalty_ratio
        );
    }
    println!(
        "  Box(32B) align8={:.2}ns align16={:.2}ns penalty={:.2}x",
        alloc_res.box_align8_ns, alloc_res.box_align16_ns, alloc_res.box_penalty_ratio
    );
}

fn main() {
    let mut json_mode = false;
    let mut quick = false;
    for arg in env::args().skip(1) {
        if arg == "--json" {
            json_mode = true;
        } else if arg == "--quick" {
            quick = true;
        }
    }
    let poll_res = run_poll_bench(quick);
    let emutls_res = run_emutls_bench(quick);
    let vutex_res = run_vutex_bench(quick);
    let alloc_res = run_alloc_bench(quick);

    if json_mode {
        print_json(&poll_res, &emutls_res, &vutex_res, &alloc_res);
    } else {
        print_human(&poll_res, &emutls_res, &vutex_res, &alloc_res);
    }
}
