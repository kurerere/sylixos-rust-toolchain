use crate::backend::c;

#[cfg(not(target_os = "sylixos"))]
pub(crate) use c::WIFCONTINUED;

#[cfg(target_os = "sylixos")]
#[allow(non_snake_case)]
#[inline]
pub(crate) fn WIFCONTINUED(_status: c::c_int) -> bool {
    false
}

pub(crate) use c::{WEXITSTATUS, WIFSTOPPED, WNOHANG, WSTOPSIG, WTERMSIG};

#[cfg(not(target_os = "sylixos"))]
pub(crate) use c::{WIFEXITED, WIFSIGNALED};

#[cfg(target_os = "sylixos")]
#[allow(non_snake_case)]
#[inline]
pub(crate) fn WIFEXITED(status: c::c_int) -> bool {
    !c::WIFSTOPPED(status) && c::WIFEXITED(status)
}

#[cfg(target_os = "sylixos")]
#[allow(non_snake_case)]
#[inline]
pub(crate) fn WIFSIGNALED(status: c::c_int) -> bool {
    !c::WIFSTOPPED(status) && c::WIFSIGNALED(status)
}

#[cfg(not(target_os = "horizon"))]
pub(crate) use c::{WCONTINUED, WUNTRACED};

#[cfg(not(any(
    target_os = "cygwin",
    target_os = "horizon",
    target_os = "openbsd",
    target_os = "redox",
    target_os = "wasi",
)))]
pub(crate) use c::{WEXITED, WSTOPPED};

#[cfg(not(any(
    target_os = "cygwin",
    target_os = "horizon",
    target_os = "openbsd",
    target_os = "redox",
    target_os = "sylixos",
    target_os = "wasi",
)))]
pub(crate) use c::WNOWAIT;
