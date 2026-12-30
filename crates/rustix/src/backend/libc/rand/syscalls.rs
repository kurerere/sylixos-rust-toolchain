//! libc syscalls supporting `rustix::rand`.

#[cfg(any(linux_kernel, target_os = "sylixos"))]
use {crate::backend::c, crate::backend::conv::ret_usize, crate::io, crate::rand::GetRandomFlags};

#[cfg(linux_kernel)]
pub(crate) unsafe fn getrandom(buf: (*mut u8, usize), flags: GetRandomFlags) -> io::Result<usize> {
    // `getrandom` wasn't supported in glibc until 2.25.
    weak_or_syscall! {
        fn getrandom(buf: *mut c::c_void, buflen: c::size_t, flags: c::c_uint) via SYS_getrandom -> c::ssize_t
    }

    ret_usize(getrandom(buf.0.cast(), buf.1, flags.bits()))
}

#[cfg(target_os = "sylixos")]
pub(crate) unsafe fn getrandom(buf: (*mut u8, usize), flags: GetRandomFlags) -> io::Result<usize> {
    ret_usize(c::getrandom(buf.0.cast(), buf.1, flags.bits()))
}
