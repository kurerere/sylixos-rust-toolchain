use core::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

fn vutex_tick_hz() -> u64 {
    static HZ: AtomicU64 = AtomicU64::new(0);
    let cached = HZ.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    let raw = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    let hz = if raw > 0 { raw as u64 } else { 1000 };
    HZ.store(hz, Ordering::Relaxed);
    hz
}

pub struct ThreadParker {
    futex: AtomicI32,
}

impl super::ThreadParkerT for ThreadParker {
    type UnparkHandle = UnparkHandle;

    const IS_CHEAP_TO_CONSTRUCT: bool = true;

    #[inline]
    fn new() -> ThreadParker {
        ThreadParker {
            futex: AtomicI32::new(0),
        }
    }

    #[inline]
    unsafe fn prepare_park(&self) {
        self.futex.store(1, Ordering::Relaxed);
    }

    #[inline]
    unsafe fn timed_out(&self) -> bool {
        self.futex.load(Ordering::Relaxed) != 0
    }

    #[inline]
    unsafe fn park(&self) {
        while self.futex.load(Ordering::Acquire) != 0 {
            self.vutex_wait(None);
        }
    }

    #[inline]
    unsafe fn park_until(&self, timeout: Instant) -> bool {
        while self.futex.load(Ordering::Acquire) != 0 {
            let now = Instant::now();
            if timeout <= now {
                return false;
            }
            self.vutex_wait(Some(timeout - now));
        }
        true
    }

    #[inline]
    unsafe fn unpark_lock(&self) -> UnparkHandle {
        self.futex.store(0, Ordering::Release);
        UnparkHandle { futex: &self.futex }
    }
}

impl ThreadParker {
    #[inline]
    fn vutex_wait(&self, timeout: Option<Duration>) {
        let ptr = &self.futex as *const AtomicI32 as *mut libc::c_int;
        let ul_timeout = match timeout {
            None => libc::LW_OPTION_WAIT_INFINITE,
            Some(d) => {
                if d.is_zero() {
                    return;
                }
                let hz = vutex_tick_hz() as u128;
                let max_finite = (libc::c_ulong::MAX - 1) as u128;
                let ticks = d
                    .as_nanos()
                    .saturating_mul(hz)
                    .div_ceil(1_000_000_000)
                    .saturating_add(1)
                    .clamp(1, max_finite);
                ticks as libc::c_ulong
            }
        };
        let _ = unsafe {
            libc::API_VutexPendEx(ptr, libc::LW_OPTION_VUTEX_NOT_EQU, 1, ul_timeout)
        };
    }
}

pub struct UnparkHandle {
    futex: *const AtomicI32,
}

impl super::UnparkHandleT for UnparkHandle {
    #[inline]
    unsafe fn unpark(self) {
        let flags = libc::LW_OPTION_VUTEX_FLAG_DONTSET
            | libc::LW_OPTION_VUTEX_FLAG_DEEPWAKE
            | libc::LW_OPTION_VUTEX_FLAG_WAKEALL;
        let _ = libc::API_VutexPostEx(self.futex as *mut libc::c_int, 0, flags);
    }
}

#[inline]
pub fn thread_yield() {
    thread::yield_now();
}
