//! Random-related operations.

#[cfg(any(linux_kernel, target_os = "sylixos"))]
mod getrandom;

#[cfg(any(linux_kernel, target_os = "sylixos"))]
pub use getrandom::{getrandom, GetRandomFlags};
