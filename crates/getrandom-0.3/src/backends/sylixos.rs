use super::use_file;
use crate::Error;
use core::mem::MaybeUninit;

pub use crate::util::{inner_u32, inner_u64};

#[inline]
pub fn fill_inner(mut dest: &mut [MaybeUninit<u8>]) -> Result<(), Error> {
    while !dest.is_empty() {
        let res = unsafe {
            libc::getrandom(dest.as_mut_ptr().cast(), dest.len(), 0)
        };
        if res > 0 {
            let len = usize::try_from(res).map_err(|_| Error::UNEXPECTED)?;
            dest = dest.get_mut(len..).ok_or(Error::UNEXPECTED)?;
        } else if res == -1 {
            let err = use_file::util_libc::last_os_error();
            match err.raw_os_error() {
                Some(libc::EINTR) => continue,
                Some(libc::ENOSYS) | Some(libc::ENOTSUP) => {
                    return fill_getentropy_or_file(dest);
                }
                _ => return Err(err),
            }
        } else {
            return Err(Error::UNEXPECTED);
        }
    }
    Ok(())
}

fn fill_getentropy_or_file(dest: &mut [MaybeUninit<u8>]) -> Result<(), Error> {
    for chunk in dest.chunks_mut(256) {
        let res = unsafe {
            libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len())
        };
        if res == -1 {
            let err = use_file::util_libc::last_os_error();
            match err.raw_os_error() {
                Some(libc::ENOSYS) | Some(libc::ENOTSUP) => {
                    return use_file::fill_inner(dest);
                }
                _ => return Err(err),
            }
        } else if res != 0 {
            return Err(Error::UNEXPECTED);
        }
    }
    Ok(())
}
