#![no_std]
#![no_main]
#![feature(thread_local)]

extern crate alloc;

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::cell::Cell;
use core::ffi::c_void;
use core::panic::PanicInfo;

const RTLD_NOW: i32 = 0x02;

extern "C" {
    fn malloc(size: usize) -> *mut u8;
    fn free(ptr: *mut u8);
    fn realloc(ptr: *mut u8, new_size: usize) -> *mut u8;
    fn puts(s: *const i8) -> i32;
    fn getpid() -> i32;
    fn vprocGetPath(pid: i32, pc_path: *mut i8, st_max_len: usize) -> i32;
    fn pthread_create(
        thread: *mut usize,
        attr: *const c_void,
        start_routine: extern "C" fn(*mut c_void) -> *mut c_void,
        arg: *mut c_void,
    ) -> i32;
    fn pthread_join(thread: usize, retval: *mut *mut c_void) -> i32;
    fn dlopen(filename: *const i8, flag: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const i8) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> i32;
    fn abort() -> !;
}

struct SylixosAlloc;

unsafe impl GlobalAlloc for SylixosAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() <= 16 {
            let size = layout.size().max(1);
            return unsafe { malloc(size) };
        }
        let align = layout.align();
        let size = layout.size().max(1);
        let total = size + align + core::mem::size_of::<usize>();
        let raw = unsafe { malloc(total) };
        if raw.is_null() {
            return raw;
        }
        let base = raw as usize + core::mem::size_of::<usize>();
        let aligned = (base + align - 1) & !(align - 1);
        unsafe {
            *((aligned - core::mem::size_of::<usize>()) as *mut usize) = raw as usize;
        }
        aligned as *mut u8
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ptr.is_null() {
            return;
        }
        if layout.align() <= 16 {
            unsafe { free(ptr) };
            return;
        }
        let raw = unsafe { *((ptr as usize - core::mem::size_of::<usize>()) as *const usize) };
        unsafe { free(raw as *mut u8) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= 16 {
            return unsafe { realloc(ptr, new_size.max(1)) };
        }
        let new_layout = match Layout::from_size_align(new_size, layout.align()) {
            Ok(l) => l,
            Err(_) => return core::ptr::null_mut(),
        };
        let new_ptr = unsafe { self.alloc(new_layout) };
        if !new_ptr.is_null() && !ptr.is_null() {
            let copy_len = layout.size().min(new_size);
            unsafe {
                core::ptr::copy_nonoverlapping(ptr, new_ptr, copy_len);
                self.dealloc(ptr, layout);
            }
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOCATOR: SylixosAlloc = SylixosAlloc;

#[thread_local]
static TLS_COUNTER: Cell<u64> = Cell::new(0x1122_3344_5566_7788);

fn log_str(s: &str) {
    let mut buf = String::with_capacity(s.len() + 1);
    buf.push_str(s);
    buf.push('\0');
    unsafe {
        puts(buf.as_ptr() as *const i8);
    }
}

extern "C" fn worker_entry(arg: *mut c_void) -> *mut c_void {
    let initial = TLS_COUNTER.get();
    TLS_COUNTER.set(initial.wrapping_add(0x100));
    let after = TLS_COUNTER.get();
    let expected = 0x1122_3344_5566_7888u64;
    let ok = if initial == 0x1122_3344_5566_7788 && after == expected {
        1usize
    } else {
        0usize
    };
    let out_ptr = arg as *mut usize;
    if !out_ptr.is_null() {
        unsafe { *out_ptr = ok };
    }
    ok as *mut c_void
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const i8) -> i32 {
    log_str("[m0-smoke] start");

    let boxed = Box::new(42u64);
    let mut vec = Vec::new();
    for i in 0..16u64 {
        vec.push(i * 3 + *boxed);
    }
    let sum: u64 = vec.iter().sum();
    if sum != 1032 {
        log_str("[m0-smoke] FAIL: heap alloc sum mismatch");
        return 1;
    }
    log_str(&format!("[m0-smoke] heap alloc ok: sum={}", sum));

    TLS_COUNTER.set(0xdead_beef_cafe_babe);
    let mut tid: usize = 0;
    let mut worker_ok: usize = 0;
    let rc = unsafe {
        pthread_create(
            &mut tid as *mut usize,
            core::ptr::null(),
            worker_entry,
            (&mut worker_ok as *mut usize) as *mut c_void,
        )
    };
    if rc != 0 {
        log_str(&format!("[m0-smoke] FAIL: pthread_create rc={}", rc));
        return 2;
    }
    let mut retval: *mut c_void = core::ptr::null_mut();
    let jrc = unsafe { pthread_join(tid, &mut retval as *mut *mut c_void) };
    if jrc != 0 || worker_ok != 1 || retval as usize != 1 {
        log_str(&format!(
            "[m0-smoke] FAIL: pthread_join jrc={} worker_ok={} retval={}",
            jrc, worker_ok, retval as usize
        ));
        return 3;
    }
    if TLS_COUNTER.get() != 0xdead_beef_cafe_babe {
        log_str("[m0-smoke] FAIL: main TLS_COUNTER corrupted");
        return 4;
    }
    log_str("[m0-smoke] emutls pthread ok");

    let mut path_buf = [0i8; 256];
    let pid = unsafe { getpid() };
    let prc = unsafe { vprocGetPath(pid, path_buf.as_mut_ptr(), path_buf.len()) };
    if prc != 0 {
        log_str(&format!("[m0-smoke] FAIL: vprocGetPath rc={}", prc));
        return 5;
    }
    let c_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_buf.len());
    let path_bytes = unsafe { core::slice::from_raw_parts(path_buf.as_ptr() as *const u8, c_len) };
    let path_str = core::str::from_utf8(path_bytes).unwrap_or("<non-utf8>");
    log_str(&format!("[m0-smoke] vprocGetPath pid={} path={}", pid, path_str));

    if argc >= 2 && !argv.is_null() {
        let so_path = unsafe { *argv.add(1) };
        if !so_path.is_null() {
            let handle = unsafe { dlopen(so_path, RTLD_NOW) };
            if handle.is_null() {
                log_str("[m0-smoke] FAIL: dlopen returned null");
                return 6;
            }
            let sym = unsafe { dlsym(handle, b"smoke_add\0".as_ptr() as *const i8) };
            if sym.is_null() {
                unsafe { dlclose(handle) };
                log_str("[m0-smoke] FAIL: dlsym smoke_add returned null");
                return 7;
            }
            let func: extern "C" fn(i32, i32) -> i32 = unsafe { core::mem::transmute(sym) };
            let res = func(20, 22);
            unsafe { dlclose(handle) };
            if res != 42 {
                log_str(&format!("[m0-smoke] FAIL: smoke_add returned {}", res));
                return 8;
            }
            log_str(&format!("[m0-smoke] cdylib dlopen ok: smoke_add(20,22)={}", res));
        }
    }

    log_str("[m0-smoke] PASS");
    0
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { abort() }
}
