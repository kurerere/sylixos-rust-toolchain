#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::panic::PanicInfo;

extern "C" {
    fn malloc(size: usize) -> *mut u8;
    fn free(ptr: *mut u8);
    fn realloc(ptr: *mut u8, new_size: usize) -> *mut u8;
    fn abort() -> !;
}

struct CdylibAlloc;

unsafe impl GlobalAlloc for CdylibAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { malloc(layout.size().max(1)) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if !ptr.is_null() {
            unsafe { free(ptr) };
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, _layout: Layout, new_size: usize) -> *mut u8 {
        unsafe { realloc(ptr, new_size.max(1)) }
    }
}

#[global_allocator]
static CDYLIB_ALLOC: CdylibAlloc = CdylibAlloc;

#[no_mangle]
pub extern "C" fn smoke_add(a: i32, b: i32) -> i32 {
    let boxed = Box::new(a);
    let mut v = Vec::new();
    v.push(*boxed);
    v.push(b);
    v.iter().sum()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { abort() }
}
