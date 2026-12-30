// The code in this module is a direct translation of the corresponding C
// implementation in 'bfs' (https://github.com/tavianator/bfs), as of commit
// 9b50adaaaa4fedc8bda6fcf32595ecf7a682fa8b. bfs is licensed under the BSD
// Zero Clause License, copyright Tavian Barnes <tavianator@tavianator.com>.

#[cfg(not(target_os = "sylixos"))]
use std::env;
use std::ffi::OsStr;

use nix::unistd::{sysconf, SysconfVar};
use once_cell::sync::Lazy;

use crate::constants::POINTER_SIZE_CONSERVATIVE;

#[cfg(not(target_os = "sylixos"))]
const UPPER_BOUND_COMMAND_LINE_LENGTH: i64 = 16 * 1024 * 1024;
#[cfg(target_os = "sylixos")]
const SYLIXOS_ARG_MAX_BYTES: i64 = 64 * 1024;
#[cfg(target_os = "sylixos")]
const SYLIXOS_MAX_ARG_COUNT: usize = 120;

static PAGE_SIZE: Lazy<i64> = Lazy::new(|| {
    sysconf(SysconfVar::PAGE_SIZE)
        .ok()
        .flatten()
        // cast required on 32bit platforms
        .map(|page_size| page_size as i64)
        .filter(|&s| s >= 4096)
        .unwrap_or(4096)
});

// TODO: The following is probably Linux specific.
// See /usr/include/linux/binfmts.h for details.
pub static MAX_SINGLE_ARGUMENT_LENGTH: Lazy<i64> = Lazy::new(|| 32 * *PAGE_SIZE - 1);

/// Required size for a single KEY=VAR environment variable string and the
/// corresponding pointer in envp**.
#[cfg(not(target_os = "sylixos"))]
fn environment_variable_size<O: AsRef<OsStr>>(key: O, value: O) -> i64 {
    POINTER_SIZE_CONSERVATIVE // size for the pointer in envp**
      + key.as_ref().len() as i64     // size for the variable name
      + 1                             // size for the '=' sign
      + value.as_ref().len() as i64   // size for the value
      + 1 // terminating NULL
}

/// Required size to store all environment variables
#[cfg(not(target_os = "sylixos"))]
fn size_of_environment() -> i64 {
    env::vars_os()
        .map(|(key, value)| environment_variable_size(&key, &value))
        .sum()
}

/// Required size to store a single ARG argument and the corresponding
/// pointer in argv**.
pub(crate) fn arg_size<O: AsRef<OsStr>>(arg: O) -> i64 {
    POINTER_SIZE_CONSERVATIVE // size for the pointer in argv**
      + arg.as_ref().len() as i64     // size for argument string
      + 1 // terminating NULL
}

/// Total size that is available for arguments to a spawned child process.
pub(crate) fn available_argument_length<O: AsRef<OsStr>>(
    fixed_args: impl Iterator<Item = O>,
) -> Option<i64> {
    #[cfg(target_os = "sylixos")]
    {
        let mut arg_max = SYLIXOS_ARG_MAX_BYTES;
        arg_max -= fixed_args.map(|a| arg_size(a.as_ref())).sum::<i64>();
        arg_max -= POINTER_SIZE_CONSERVATIVE;
        arg_max -= 2048;
        if arg_max < 0 {
            arg_max = 0;
        }
        return Some(arg_max);
    }

    #[cfg(not(target_os = "sylixos"))]
    {
        let mut arg_max = sysconf(SysconfVar::ARG_MAX).ok().flatten()? as i64;

        if arg_max < 0 {
            arg_max = UPPER_BOUND_COMMAND_LINE_LENGTH;
        }

        if cfg!(all(target_os = "illumos", target_pointer_width = "64")) {
            arg_max /= 2;
        }

        arg_max -= size_of_environment();
        arg_max -= POINTER_SIZE_CONSERVATIVE;

        arg_max -= fixed_args.map(|a| arg_size(a.as_ref())).sum::<i64>();
        arg_max -= POINTER_SIZE_CONSERVATIVE;

        arg_max -= *PAGE_SIZE;

        arg_max -= 2048;

        if arg_max < 0 {
            arg_max = 0;
        } else if arg_max > UPPER_BOUND_COMMAND_LINE_LENGTH {
            arg_max = UPPER_BOUND_COMMAND_LINE_LENGTH;
        }

        Some(arg_max)
    }
}

pub(crate) fn max_single_argument_length() -> i64 {
    *MAX_SINGLE_ARGUMENT_LENGTH
}

pub(crate) const fn max_argument_count() -> Option<usize> {
    #[cfg(target_os = "sylixos")]
    {
        Some(SYLIXOS_MAX_ARG_COUNT)
    }
    #[cfg(not(target_os = "sylixos"))]
    {
        None
    }
}

#[cfg(all(test, not(target_os = "sylixos")))]
mod tests {
    use crate::experimental_limit::experimental_arg_limit;

    #[test]
    fn available_argument_length_is_smaller_than_experimental_limit() {
        use super::available_argument_length;
        use std::ffi::OsStr;

        let experimental_limit = experimental_arg_limit();
        println!("Experimental limit: {}", experimental_limit);

        let arg_size = 8 + 3 + 1;
        let experimental_size_limit = experimental_limit * arg_size + 8 + 1 + "echo".len() as i64;

        assert!(
            available_argument_length([OsStr::new("echo")].iter()).unwrap_or(0)
                <= experimental_size_limit
        );
    }
}
