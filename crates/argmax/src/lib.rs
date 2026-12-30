//! `argmax` is a library that allows applications to avoid *Argument list too long* errors
//! (`E2BIG`) by providing a wrapper around [`std::process::Command`]. The [`Command::try_arg`]
//! function can be used to add as many arguments as possible. The function returns `false` if no
//! more arguments can be added (command execution would result in immediate failure).
//!
//! # Usage
//! ```
//! # #[cfg(unix)]
//! # {
//! use argmax::Command;
//!
//! let mut cmd = Command::new("echo");
//!
//! // Add as many arguments as possible
//! while cmd.try_arg("foo").is_ok() {}
//!
//! assert!(cmd.status().unwrap().success());
//! # }
//! ```

use std::ffi::OsStr;
use std::io;
use std::ops::Deref;
use std::path::Path;
use std::process::{self, Child, ExitStatus, Output, Stdio};

mod constants;
#[cfg(not(unix))]
mod other;
#[cfg(unix)]
mod unix;

#[cfg(not(unix))]
use other as platform;
#[cfg(unix)]
use unix as platform;

#[cfg(all(test, not(target_os = "sylixos")))]
mod experimental_limit;

#[derive(Debug)]
pub struct Command {
    inner: process::Command,
    remaining_argument_length: i64,
    remaining_argument_count: Option<usize>,
}

impl Command {
    /// See [`std::process::Command::new`][process::Command#method.new].
    pub fn new<S: AsRef<OsStr>>(program: S) -> Self {
        Command {
            inner: process::Command::new(&program),
            remaining_argument_length: platform::available_argument_length([program].iter())
                .unwrap_or(constants::REASONABLE_DEFAULT_LENGTH),
            remaining_argument_count: platform::max_argument_count()
                .map(|limit| limit.saturating_sub(1)),
        }
    }

    /// Return the appropriate error for a too-big command line.
    fn e2big() -> io::Error {
        // io::ErrorKind::ArgumentListTooLong is unstable, so get it manually
        #[cfg(unix)]
        return io::Error::from_raw_os_error(libc::E2BIG);
        #[cfg(not(unix))]
        return io::ErrorKind::Other.into();
    }

    fn check_size<I, S>(&self, args: I) -> io::Result<(i64, usize)>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut size = 0;
        let mut count = 0usize;
        for arg in args {
            let arg = arg.as_ref();
            if arg.len() as i64 > platform::max_single_argument_length() {
                return Err(Self::e2big());
            }
            size += platform::arg_size(arg);
            count = count.checked_add(1).ok_or_else(Self::e2big)?;
        }

        if size > self.remaining_argument_length {
            return Err(Self::e2big());
        }

        if let Some(remaining) = self.remaining_argument_count {
            if count > remaining {
                return Err(Self::e2big());
            }
        }

        Ok((size, count))
    }

    /// Check if an additional argument would fit in the command.
    pub fn arg_would_fit<S: AsRef<OsStr>>(&self, arg: S) -> bool {
        self.args_would_fit(&[arg])
    }

    /// Check if multiple additional arguments would all fit in the command.
    pub fn args_would_fit<I, S>(&self, args: I) -> bool
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.check_size(args).is_ok()
    }

    /// Like [`std::process::Command::arg`][process::Command#method.arg], add an argument to the
    /// command, but only if it will fit.
    pub fn try_arg<S: AsRef<OsStr>>(&mut self, arg: S) -> io::Result<&mut Self> {
        self.try_args(&[arg])
    }

    /// Like [`std::process::Command::arg`][process::Command#method.args], add multiple arguments to
    /// the command, but only if they will all fit.
    pub fn try_args<I, S>(&mut self, args: I) -> io::Result<&mut Self>
    where
        I: IntoIterator<Item = S> + Copy,
        S: AsRef<OsStr>,
    {
        let (size, count) = self.check_size(args)?;
        self.inner.args(args);
        self.remaining_argument_length -= size;
        if let Some(remaining) = self.remaining_argument_count.as_mut() {
            *remaining -= count;
        }
        Ok(self)
    }

    /// See [`std::process::Command::current_dir`][process::Command#method.current_dir].
    pub fn current_dir<P: AsRef<Path>>(&mut self, dir: P) -> &mut Self {
        self.inner.current_dir(dir);
        self
    }

    /// See [`std::process::Command::stdin`][process::Command#method.stdin].
    pub fn stdin<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Self {
        self.inner.stdin(cfg);
        self
    }

    /// See [`std::process::Command::stdout`][process::Command#method.stdout].
    pub fn stdout<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Self {
        self.inner.stdout(cfg);
        self
    }

    /// See [`std::process::Command::stderr`][process::Command#method.stderr].
    pub fn stderr<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Self {
        self.inner.stderr(cfg);
        self
    }

    /// See [`std::process::Command::spawn`][process::Command#method.spawn].
    pub fn spawn(&mut self) -> io::Result<Child> {
        self.inner.spawn()
    }

    /// See [`std::process::Command::output`][process::Command#method.output].
    pub fn output(&mut self) -> io::Result<Output> {
        self.inner.output()
    }

    /// See [`std::process::Command::status`][process::Command#method.status].
    pub fn status(&mut self) -> io::Result<ExitStatus> {
        self.inner.status()
    }
}

impl Deref for Command {
    type Target = process::Command;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api() {
        #[cfg(target_os = "sylixos")]
        let mut cmd = {
            let mut c = Command::new("/usr/local/bin/wc");
            c.try_arg("-c").expect("try_arg() to succeed");
            c.try_args(&["/etc/hosts", "/etc/hosts"])
                .expect("try_args() to succeed");
            c
        };
        #[cfg(not(target_os = "sylixos"))]
        let mut cmd = {
            let mut c = Command::new("echo");
            c.try_arg("Hello").expect("try_arg() to succeed");
            c.try_args(&["world", "!"])
                .expect("try_args() to succeed");
            c
        };

        cmd.current_dir(".");

        cmd.stdin(Stdio::inherit());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::null());

        let mut output = cmd
            .spawn()
            .expect("spawn() to succeed")
            .wait_with_output()
            .expect("wait_with_output() to succeed");
        assert!(output.stdout.len() > 13);
        assert!(output.status.success());

        output = cmd.output().expect("output() to succeed");
        assert!(output.stdout.len() > 13);
        assert!(output.status.success());

        let status = cmd.status().expect("status() to succeed");
        assert!(status.success());
    }

    #[test]
    fn test_argument_count_limit_atomic() {
        let mut cmd = Command::new("echo");
        cmd.remaining_argument_count = Some(3);
        assert!(cmd.args_would_fit(&["a", "b", "c"]));
        assert!(!cmd.args_would_fit(&["a", "b", "c", "d"]));
        assert!(cmd.try_args(&["a", "b"]).is_ok());
        assert_eq!(cmd.remaining_argument_count, Some(1));
        assert!(cmd.try_args(&["c", "d"]).is_err());
        assert_eq!(cmd.remaining_argument_count, Some(1));
        assert!(cmd.try_arg("c").is_ok());
        assert_eq!(cmd.remaining_argument_count, Some(0));
        assert!(cmd.try_arg("d").is_err());
    }

    #[cfg(target_os = "sylixos")]
    #[test]
    fn test_sylixos_budget_and_count_cap() {
        let mut cmd = Command::new("/usr/local/bin/wc");
        assert!(cmd.remaining_argument_length >= 16 * 1024);
        assert_eq!(cmd.remaining_argument_count, Some(119));
        for i in 0..119 {
            assert!(cmd.try_arg(format!("f{i}")).is_ok());
        }
        assert_eq!(cmd.remaining_argument_count, Some(0));
        assert!(!cmd.arg_would_fit("overflow"));
        let err = cmd.try_arg("overflow").unwrap_err();
        assert_eq!(err.raw_os_error(), Some(libc::E2BIG));
    }
}
