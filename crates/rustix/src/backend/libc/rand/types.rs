#[cfg(any(linux_kernel, target_os = "sylixos"))]
use crate::backend::c;
#[cfg(any(linux_kernel, target_os = "sylixos"))]
use bitflags::bitflags;

#[cfg(any(linux_kernel, target_os = "sylixos"))]
bitflags! {
    /// `GRND_*` flags for use with [`getrandom`].
    ///
    /// [`getrandom`]: crate::rand::getrandom
    #[repr(transparent)]
    #[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
    pub struct GetRandomFlags: u32 {
        /// `GRND_RANDOM`
        const RANDOM = c::GRND_RANDOM;
        /// `GRND_NONBLOCK`
        const NONBLOCK = c::GRND_NONBLOCK;
        /// `GRND_INSECURE`
        #[cfg(not(target_os = "sylixos"))]
        const INSECURE = c::GRND_INSECURE;

        /// <https://docs.rs/bitflags/*/bitflags/#externally-defined-flags>
        const _ = !0;
    }
}
