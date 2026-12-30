use crate::prelude::*;

#[cfg(target_arch = "aarch64")]
pub type wchar_t = c_uint;
#[cfg(not(target_arch = "aarch64"))]
pub type wchar_t = c_int;
pub type time_t = i64;
pub type clockid_t = c_int;
pub type clock_t = c_ulong;
pub type dev_t = c_ulong;
pub type ino_t = c_ulong;
pub type ino64_t = u64;
pub type mode_t = c_int;
pub type nlink_t = u32;
pub type off_t = i64;
pub type off64_t = i64;
pub type blksize_t = c_long;
pub type blkcnt_t = c_long;
pub type blkcnt64_t = i64;
pub type useconds_t = c_uint;
pub type suseconds_t = c_long;
pub type socklen_t = c_uint;
pub type sigset_t = u64;
pub type fd_mask = c_ulong;
pub type fsblkcnt_t = u64;
pub type fsfilcnt_t = u64;
pub type id_t = c_long;
pub type idtype_t = c_uint;
pub type fsid_t = fsid;
pub type key_t = i64;
pub type sa_family_t = u8;
pub type nfds_t = c_uint;
pub type eventfd_t = u64;
pub type rlim_t = c_long;
pub type speed_t = c_uint;
pub type tcflag_t = c_uint;
pub type sig_atomic_t = c_int;
pub type pthread_t = c_ulong;
pub type pthread_once_t = c_int;
pub type pthread_condattr_t = c_ulong;
pub type pthread_rwlockattr_t = c_int;
pub type pthread_key_t = c_long;
pub type nl_item = c_long;
pub type pollevent_t = c_short;

s! {
    pub struct stat {
        pub st_dev: dev_t,
        pub st_ino: ino_t,
        pub st_mode: mode_t,
        pub st_nlink: nlink_t,
        pub st_uid: crate::uid_t,
        pub st_gid: crate::gid_t,
        pub st_rdev: dev_t,
        pub st_size: off_t,
        pub st_atime: time_t,
        pub st_mtime: time_t,
        pub st_ctime: time_t,
        pub st_blksize: blksize_t,
        pub st_blocks: blkcnt_t,
        pub st_resv1: *mut c_void,
        pub st_resv2: *mut c_void,
        pub st_resv3: *mut c_void,
    }

    pub struct stat64 {
        pub st_dev: dev_t,
        pub st_ino: ino64_t,
        pub st_mode: mode_t,
        pub st_nlink: nlink_t,
        pub st_uid: crate::uid_t,
        pub st_gid: crate::gid_t,
        pub st_rdev: dev_t,
        pub st_size: off64_t,
        pub st_atime: time_t,
        pub st_mtime: time_t,
        pub st_ctime: time_t,
        pub st_blksize: blksize_t,
        pub st_blocks: blkcnt64_t,
        pub st_resv1: *mut c_void,
        pub st_resv2: *mut c_void,
        pub st_resv3: *mut c_void,
    }

    pub struct dirent {
        pub d_name: [c_char; 513],
        pub d_type: c_uchar,
        pub d_shortname: [c_char; 13],
        pub d_resv: *mut *mut c_void,
    }

    pub struct dirent64 {
        pub d_name: [c_char; 513],
        pub d_type: c_uchar,
        pub d_shortname: [c_char; 13],
        pub d_resv: *mut *mut c_void,
    }

    pub struct in_addr {
        pub s_addr: crate::in_addr_t,
    }

    pub struct sockaddr {
        pub sa_len: u8,
        pub sa_family: sa_family_t,
        pub sa_data: [c_char; 26],
    }

    pub struct sockaddr_in {
        pub sin_len: u8,
        pub sin_family: sa_family_t,
        pub sin_port: crate::in_port_t,
        pub sin_addr: crate::in_addr,
        pub sin_zero: [c_char; 8],
    }

    pub struct sockaddr_in6 {
        pub sin6_len: u8,
        pub sin6_family: sa_family_t,
        pub sin6_port: crate::in_port_t,
        pub sin6_flowinfo: u32,
        pub sin6_addr: crate::in6_addr,
        pub sin6_scope_id: u32,
    }

    pub struct sockaddr_un {
        pub sun_len: u8,
        pub sun_family: sa_family_t,
        pub sun_path: [c_char; 104],
    }

    pub struct sockaddr_storage {
        pub ss_len: u8,
        pub ss_family: sa_family_t,
        __ss_pad1: [c_char; 6],
        __ss_align: i64,
        __ss_pad2: [c_char; 112],
    }

    pub struct sockaddr_dl {
        pub sdl_len: c_uchar,
        pub sdl_family: c_uchar,
        pub sdl_index: c_ushort,
        pub sdl_type: c_uchar,
        pub sdl_nlen: c_uchar,
        pub sdl_alen: c_uchar,
        pub sdl_slen: c_uchar,
        pub sdl_data: [c_char; 12],
        pub sdl_rcf: c_ushort,
        pub sdl_route: [c_ushort; 16],
    }

    pub struct sockaddr_ll {
        pub sll_len: c_uchar,
        pub sll_family: c_uchar,
        pub sll_protocol: c_ushort,
        pub sll_ifindex: c_int,
        pub sll_hatype: c_ushort,
        pub sll_pkttype: c_uchar,
        pub sll_halen: c_uchar,
        pub sll_addr: [c_uchar; 8],
    }

    pub struct addrinfo {
        pub ai_flags: c_int,
        pub ai_family: c_int,
        pub ai_socktype: c_int,
        pub ai_protocol: c_int,
        pub ai_addrlen: socklen_t,
        pub ai_addr: *mut sockaddr,
        pub ai_canonname: *mut c_char,
        pub ai_next: *mut addrinfo,
    }

    pub struct msghdr {
        pub msg_name: *mut c_void,
        pub msg_namelen: socklen_t,
        pub msg_iov: *mut crate::iovec,
        pub msg_iovlen: c_int,
        pub msg_control: *mut c_void,
        pub msg_controllen: socklen_t,
        pub msg_flags: c_int,
    }

    pub struct cmsghdr {
        pub cmsg_len: socklen_t,
        pub cmsg_level: c_int,
        pub cmsg_type: c_int,
    }

    pub struct ip_mreq {
        pub imr_multiaddr: in_addr,
        pub imr_interface: in_addr,
    }

    pub struct ip_mreq_source {
        pub imr_multiaddr: in_addr,
        pub imr_sourceaddr: in_addr,
        pub imr_interface: in_addr,
    }

    pub struct ifaddrs {
        pub ifa_next: *mut ifaddrs,
        pub ifa_name: *mut c_char,
        pub ifa_flags: c_uint,
        pub ifa_addr: *mut sockaddr,
        pub ifa_netmask: *mut sockaddr,
        pub ifa_dstaddr: *mut sockaddr,
        pub ifa_data: *mut c_void,
    }

    pub struct if_nameindex {
        pub if_index: c_uint,
        pub if_name: *mut c_char,
        pub if_name_buf: [c_char; crate::IF_NAMESIZE],
    }

    pub struct termios {
        pub c_iflag: tcflag_t,
        pub c_oflag: tcflag_t,
        pub c_cflag: tcflag_t,
        pub c_lflag: tcflag_t,
        pub c_line: crate::cc_t,
        pub c_cc: [crate::cc_t; NCCS],
    }

    pub struct utsname {
        pub sysname: [c_char; 16],
        pub nodename: [c_char; 513],
        pub release: [c_char; 64],
        pub version: [c_char; 128],
        pub machine: [c_char; 64],
    }

    pub struct fsid {
        pub val: [i32; 2],
    }

    pub struct statfs {
        pub f_type: c_long,
        pub f_bsize: c_long,
        pub f_blocks: c_long,
        pub f_bfree: c_long,
        pub f_bavail: c_long,
        pub f_files: c_long,
        pub f_ffree: c_long,
        pub f_fsid: fsid_t,
        pub f_flag: c_long,
        pub f_namelen: c_long,
        pub f_spare: [c_long; 7],
    }

    pub struct statvfs {
        pub f_bsize: c_ulong,
        pub f_frsize: c_ulong,
        pub f_blocks: fsblkcnt_t,
        pub f_bfree: fsblkcnt_t,
        pub f_bavail: fsblkcnt_t,
        pub f_files: fsfilcnt_t,
        pub f_ffree: fsfilcnt_t,
        pub f_favail: fsfilcnt_t,
        pub f_fsid: c_ulong,
        pub f_flag: c_ulong,
        pub f_namemax: c_ulong,
    }

    pub struct Dl_info {
        pub dli_fname: *const c_char,
        pub dli_fbase: *mut c_void,
        pub dli_sname: *const c_char,
        pub dli_saddr: *mut c_void,
    }

    pub struct passwd {
        pub pw_name: *mut c_char,
        pub pw_passwd: *mut c_char,
        pub pw_uid: crate::uid_t,
        pub pw_gid: crate::gid_t,
        pub pw_comment: *mut c_char,
        pub pw_gecos: *mut c_char,
        pub pw_dir: *mut c_char,
        pub pw_shell: *mut c_char,
    }

    pub struct tm {
        pub tm_sec: c_int,
        pub tm_min: c_int,
        pub tm_hour: c_int,
        pub tm_mday: c_int,
        pub tm_mon: c_int,
        pub tm_year: c_int,
        pub tm_wday: c_int,
        pub tm_yday: c_int,
        pub tm_isdst: c_int,
    }

    pub struct lconv {
        pub decimal_point: *mut c_char,
        pub thousands_sep: *mut c_char,
        pub grouping: *mut c_char,
        pub int_curr_symbol: *mut c_char,
        pub currency_symbol: *mut c_char,
        pub mon_decimal_point: *mut c_char,
        pub mon_thousands_sep: *mut c_char,
        pub mon_grouping: *mut c_char,
        pub positive_sign: *mut c_char,
        pub negative_sign: *mut c_char,
        pub int_frac_digits: c_char,
        pub frac_digits: c_char,
        pub p_cs_precedes: c_char,
        pub p_sep_by_space: c_char,
        pub n_cs_precedes: c_char,
        pub n_sep_by_space: c_char,
        pub p_sign_posn: c_char,
        pub n_sign_posn: c_char,
        pub int_p_cs_precedes: c_char,
        pub int_n_cs_precedes: c_char,
        pub int_p_sep_by_space: c_char,
        pub int_n_sep_by_space: c_char,
        pub int_p_sign_posn: c_char,
        pub int_n_sign_posn: c_char,
    }

    pub struct sched_param {
        pub sched_priority: c_int,
        pub sched_ss_low_priority: c_int,
        pub sched_ss_repl_period: crate::timespec,
        pub sched_ss_init_budget: crate::timespec,
        pub sched_ss_max_repl: c_int,
        pub sched_pad: [c_ulong; 12],
    }

    pub struct flock {
        pub l_type: c_short,
        pub l_whence: c_short,
        pub l_start: off_t,
        pub l_len: off_t,
        pub l_pid: crate::pid_t,
        pub l_xxx: [c_long; 4],
    }

    pub struct fd_set {
        pub fds_bits: [fd_mask; FD_SETSIZE / 64],
    }

    pub struct sigaction {
        pub sa_sigaction: crate::sighandler_t,
        pub sa_mask: sigset_t,
        pub sa_flags: c_int,
        pub sa_restorer: Option<extern "C" fn()>,
    }

    pub struct siginfo_t {
        pub si_signo: c_int,
        pub si_errno: c_int,
        pub si_code: c_int,
        __pad0: c_int,
        _sifields: [u64; 4],
        pub si_value: crate::sigval,
        si_pad: [c_ulong; 4],
    }

    pub struct stack_t {
        pub ss_sp: *mut c_void,
        pub ss_size: size_t,
        pub ss_flags: c_int,
    }

    pub struct sigevent {
        pub sigev_signo: c_int,
        pub sigev_value: crate::sigval,
        pub sigev_notify: c_int,
        pub sigev_notify_function: Option<extern "C" fn(crate::sigval)>,
        pub sigev_notify_attributes: *mut pthread_attr_t,
        pub sigev_notify_thread_id: pthread_t,
        pub sigev_pad: [c_ulong; 8],
    }

    pub struct pthread_attr_t {
        pub name: *mut c_char,
        pub stackaddr: *mut c_void,
        pub stackguard: size_t,
        pub stacksize: size_t,
        pub schedpolicy: c_int,
        pub inheritsched: c_int,
        pub option: c_ulong,
        pub schedparam: sched_param,
        pub reservepad: [c_ulong; 8],
    }

    pub struct pthread_mutex_t {
        pub PMUTEX_ulMutex: c_ulong,
        pub PMUTEX_iType: c_int,
    }

    pub struct pthread_mutexattr_t {
        pub PMUTEXATTR_iIsEnable: c_int,
        pub PMUTEXATTR_iType: c_int,
        pub PMUTEXATTR_iPrioceiling: c_int,
        pub PMUTEXATTR_ulOption: c_ulong,
    }

    pub struct pthread_cond_t {
        pub TCD_ulSignal: c_ulong,
        pub TCD_ulMutex: c_ulong,
        pub TCD_ulCounter: c_ulong,
    }

    pub struct pthread_rwlock_t {
        pub PRWLOCK_ulRwLock: c_ulong,
        pub PRWLOCK_ulReserved: [c_ulong; 3],
        pub PRWLOCK_uiReserved: [c_uint; 4],
    }

    pub struct sem_t {
        pub SEM_ulSemaphore: c_ulong,
        pub SEM_presraw: *mut c_void,
        pub SEM_ulNamed: c_ulong,
        pub SEM_pvPxSem: *mut c_void,
        pub SEM_ulPad: [c_ulong; 3],
    }

    pub struct posix_spawnopt_t {
        pub SPO_iSigNo: c_int,
        pub SPO_ulId: c_ulong,
        pub SPO_ulMainOption: c_ulong,
        pub SPO_stStackSize: size_t,
    }

    pub struct posix_spawnattr_t {
        pub SPA_sFlags: c_short,
        pub SPA_pidGroup: crate::pid_t,
        pub SPA_sigsetDefault: sigset_t,
        pub SPA_sigsetMask: sigset_t,
        pub SPA_schedparam: sched_param,
        pub SPA_iPolicy: c_int,
        pub SPA_pcWd: *mut c_char,
        pub SPA_presraw: *mut c_void,
        pub SPA_opt: posix_spawnopt_t,
        pub SPA_ulExts: c_ulong,
        pub SPA_padArea: [c_ulong; 5],
    }

    pub struct posix_spawn_file_actions_t {
        pub SPA_pplineActions: *mut c_void,
        pub SPA_presraw: *mut c_void,
        pub SPA_iInited: c_int,
        pub SPA_ulPad: [c_ulong; 16],
    }
}

unsafe impl Send for stat {}
unsafe impl Sync for stat {}
unsafe impl Send for stat64 {}
unsafe impl Sync for stat64 {}

impl siginfo_t {
    pub unsafe fn si_addr(&self) -> *mut c_void {
        self.si_value.sival_ptr
    }

    pub unsafe fn si_pid(&self) -> crate::pid_t {
        *(&self._sifields as *const _ as *const crate::pid_t)
    }

    pub unsafe fn si_uid(&self) -> crate::uid_t {
        *(&self._sifields as *const _ as *const crate::uid_t).add(1)
    }

    pub unsafe fn si_status(&self) -> c_int {
        *(&self._sifields as *const _ as *const c_int).add(2)
    }
}

pub const EXIT_SUCCESS: c_int = 0;
pub const EXIT_FAILURE: c_int = 1;

pub const PATH_MAX: c_int = 512;
pub const NAME_MAX: c_int = 512;
pub const PIPE_BUF: usize = 4096;
pub const FD_SETSIZE: usize = 2048;

pub const EPERM: c_int = 1;
pub const ENOENT: c_int = 2;
pub const ESRCH: c_int = 3;
pub const EINTR: c_int = 4;
pub const EIO: c_int = 5;
pub const ENXIO: c_int = 6;
pub const E2BIG: c_int = 7;
pub const ENOEXEC: c_int = 8;
pub const EBADF: c_int = 9;
pub const ECHILD: c_int = 10;
pub const EAGAIN: c_int = 11;
pub const ENOMEM: c_int = 12;
pub const EACCES: c_int = 13;
pub const EFAULT: c_int = 14;
pub const ENOTEMPTY: c_int = 15;
pub const EBUSY: c_int = 16;
pub const EEXIST: c_int = 17;
pub const EXDEV: c_int = 18;
pub const ENODEV: c_int = 19;
pub const ENOTDIR: c_int = 20;
pub const EISDIR: c_int = 21;
pub const EINVAL: c_int = 22;
pub const ENFILE: c_int = 23;
pub const EMFILE: c_int = 24;
pub const ENOTTY: c_int = 25;
pub const ENAMETOOLONG: c_int = 26;
pub const EFBIG: c_int = 27;
pub const ENOSPC: c_int = 28;
pub const ESPIPE: c_int = 29;
pub const EROFS: c_int = 30;
pub const EMLINK: c_int = 31;
pub const EPIPE: c_int = 32;
pub const EDEADLK: c_int = 33;
pub const ENOLCK: c_int = 34;
pub const ENOTSUP: c_int = 35;
pub const EMSGSIZE: c_int = 36;
pub const EDOM: c_int = 37;
pub const ERANGE: c_int = 38;
pub const EDESTADDRREQ: c_int = 40;
pub const EPROTOTYPE: c_int = 41;
pub const ENOPROTOOPT: c_int = 42;
pub const EPROTONOSUPPORT: c_int = 43;
pub const ESOCKTNOSUPPORT: c_int = 44;
pub const EOPNOTSUPP: c_int = 45;
pub const EPFNOSUPPORT: c_int = 46;
pub const EAFNOSUPPORT: c_int = 47;
pub const EADDRINUSE: c_int = 48;
pub const EADDRNOTAVAIL: c_int = 49;
pub const ENOTSOCK: c_int = 50;
pub const ENETUNREACH: c_int = 51;
pub const ENETRESET: c_int = 52;
pub const ECONNABORTED: c_int = 53;
pub const ECONNRESET: c_int = 54;
pub const ENOBUFS: c_int = 55;
pub const EISCONN: c_int = 56;
pub const ENOTCONN: c_int = 57;
pub const ESHUTDOWN: c_int = 58;
pub const ETOOMANYREFS: c_int = 59;
pub const ETIMEDOUT: c_int = 60;
pub const ECONNREFUSED: c_int = 61;
pub const ENETDOWN: c_int = 62;
pub const ETXTBSY: c_int = 63;
pub const ELOOP: c_int = 64;
pub const EHOSTUNREACH: c_int = 65;
pub const ENOTBLK: c_int = 66;
pub const EHOSTDOWN: c_int = 67;
pub const EINPROGRESS: c_int = 68;
pub const EALREADY: c_int = 69;
pub const ENOSYS: c_int = 71;
pub const ECANCELED: c_int = 72;
pub const ENOSR: c_int = 74;
pub const ENOSTR: c_int = 75;
pub const EPROTO: c_int = 76;
pub const EBADMSG: c_int = 77;
pub const ENODATA: c_int = 78;
pub const ETIME: c_int = 79;
pub const ENOMSG: c_int = 80;
pub const EWRPROTECT: c_int = 90;
pub const EFORMAT: c_int = 91;
pub const EIDRM: c_int = 92;
pub const ECHRNG: c_int = 93;
pub const EL2NSYNC: c_int = 94;
pub const EL3HLT: c_int = 95;
pub const EL3RST: c_int = 96;
pub const ELNRNG: c_int = 97;
pub const EUNATCH: c_int = 98;
pub const ENOCSI: c_int = 99;
pub const EL2HLT: c_int = 100;
pub const EBADE: c_int = 101;
pub const EBADR: c_int = 102;
pub const EXFULL: c_int = 103;
pub const ENOANO: c_int = 104;
pub const EBADRQC: c_int = 105;
pub const EBADSLT: c_int = 106;
pub const EBFONT: c_int = 107;
pub const ENONET: c_int = 108;
pub const ENOPKG: c_int = 109;
pub const EREMOTE: c_int = 110;
pub const ENOLINK: c_int = 111;
pub const EADV: c_int = 112;
pub const ESRMNT: c_int = 113;
pub const ECOMM: c_int = 114;
pub const EMULTIHOP: c_int = 115;
pub const EDOTDOT: c_int = 116;
pub const EUCLEAN: c_int = 117;
pub const ENOTUNIQ: c_int = 118;
pub const EBADFD: c_int = 119;
pub const EREMCHG: c_int = 120;
pub const ELIBACC: c_int = 121;
pub const ELIBBAD: c_int = 122;
pub const ELIBSCN: c_int = 123;
pub const ELIBMAX: c_int = 124;
pub const ELIBEXEC: c_int = 125;
pub const ERESTART: c_int = 126;
pub const ESTRPIPE: c_int = 127;
pub const EUSERS: c_int = 128;
pub const ESTALE: c_int = 129;
pub const ENOTNAM: c_int = 130;
pub const ENAVAIL: c_int = 131;
pub const EISNAM: c_int = 132;
pub const EREMOTEIO: c_int = 133;
pub const EDQUOT: c_int = 134;
pub const ENOMEDIUM: c_int = 135;
pub const EMEDIUMTYPE: c_int = 136;
pub const EILSEQ: c_int = 138;
pub const EOWNERDEAD: c_int = 140;
pub const ENOTRECOVERABLE: c_int = 141;
pub const EWOULDBLOCK: c_int = EAGAIN;
pub const EDEADLOCK: c_int = EDEADLK;
pub const EOVERFLOW: c_int = E2BIG;
pub const EFTYPE: c_int = EINVAL;
pub const ERROR_THREAD_WAIT_TIMEOUT: c_int = 506;

pub const SIGHUP: c_int = 1;
pub const SIGINT: c_int = 2;
pub const SIGQUIT: c_int = 3;
pub const SIGILL: c_int = 4;
pub const SIGTRAP: c_int = 5;
pub const SIGABRT: c_int = 6;
pub const SIGUNUSED: c_int = 7;
pub const SIGFPE: c_int = 8;
pub const SIGKILL: c_int = 9;
pub const SIGBUS: c_int = 10;
pub const SIGSEGV: c_int = 11;
pub const SIGUNUSED2: c_int = 12;
pub const SIGPIPE: c_int = 13;
pub const SIGALRM: c_int = 14;
pub const SIGTERM: c_int = 15;
pub const SIGCANCEL: c_int = SIGTERM;
pub const SIGCNCL: c_int = 16;
pub const SIGSTOP: c_int = 17;
pub const SIGTSTP: c_int = 18;
pub const SIGCONT: c_int = 19;
pub const SIGCHLD: c_int = 20;
pub const SIGTTIN: c_int = 21;
pub const SIGTTOU: c_int = 22;
pub const SIGIO: c_int = 23;
pub const SIGPOLL: c_int = SIGIO;
pub const SIGXCPU: c_int = 24;
pub const SIGXFSZ: c_int = 25;
pub const SIGVTALRM: c_int = 26;
pub const SIGPROF: c_int = 27;
pub const SIGWINCH: c_int = 28;
pub const SIGINFO: c_int = 29;
pub const SIGUSR1: c_int = 30;
pub const SIGUSR2: c_int = 31;
pub const SIGPWR: c_int = 33;
pub const SIGSYS: c_int = 34;
pub const SIGURG: c_int = 35;
pub const SIGLOWMEM: c_int = 46;
pub const SIGRTMIN: c_int = 48;
pub const SIGRTMAX: c_int = 63;
pub const SIGSTKSZ: size_t = 12288;

pub const SIG_BLOCK: c_int = 1;
pub const SIG_UNBLOCK: c_int = 2;
pub const SIG_SETMASK: c_int = 3;

pub const SA_NOCLDSTOP: c_int = 0x00000001;
pub const SA_SIGINFO: c_int = 0x00000002;
pub const SA_ONSTACK: c_int = 0x00000004;
pub const SA_NOCLDWAIT: c_int = 0x00000008;
pub const SA_RESTART: c_int = 0x10000000;
pub const SA_INTERRUPT: c_int = 0x20000000;
pub const SA_NOMASK: c_int = 0x40000000;
pub const SA_NODEFER: c_int = SA_NOMASK;
pub const SA_ONESHOT: c_int = 0x80000000u32 as c_int;
pub const SA_RESETHAND: c_int = SA_ONESHOT;

pub const SIGEV_NONE: c_int = 1;
pub const SIGEV_SIGNAL: c_int = 2;
pub const SIGEV_THREAD: c_int = 3;
pub const SIGEV_THREAD_ID: c_int = 4;

pub const CLD_EXITED: c_int = 1;
pub const CLD_KILLED: c_int = 2;
pub const CLD_DUMPED: c_int = 3;
pub const CLD_TRAPPED: c_int = 4;
pub const CLD_STOPPED: c_int = 5;
pub const CLD_CONTINUED: c_int = 6;

pub const P_PID: idtype_t = 0;
pub const P_PGID: idtype_t = 1;
pub const P_ALL: idtype_t = 2;

pub const WNOHANG: c_int = 1;
pub const WUNTRACED: c_int = 2;
pub const WSTOPPED: c_int = WUNTRACED;
pub const WEXITED: c_int = 4;
pub const WCONTINUED: c_int = 8;

pub const O_RDONLY: c_int = 0x0000;
pub const O_WRONLY: c_int = 0x0001;
pub const O_RDWR: c_int = 0x0002;
pub const O_ACCMODE: c_int = O_RDONLY | O_WRONLY | O_RDWR;
pub const O_APPEND: c_int = 0x0008;
pub const O_SHLOCK: c_int = 0x0010;
pub const O_DSYNC: c_int = 0x0020;
pub const O_ASYNC: c_int = 0x0040;
pub const O_EXLOCK: c_int = 0x0080;
pub const O_CREAT: c_int = 0x0200;
pub const O_TRUNC: c_int = 0x0400;
pub const O_EXCL: c_int = 0x0800;
pub const O_SYNC: c_int = 0x2000;
pub const O_FSYNC: c_int = O_SYNC;
pub const O_NONBLOCK: c_int = 0x4000;
pub const O_NDELAY: c_int = O_NONBLOCK;
pub const O_NOCTTY: c_int = 0x8000;
pub const O_BINARY: c_int = 0x10000;
pub const O_NOFOLLOW: c_int = 0x20000;
pub const O_DIRECTORY: c_int = 0x40000;
pub const O_CLOEXEC: c_int = 0x80000;
pub const O_LARGEFILE: c_int = 0x100000;

pub const F_DUPFD: c_int = 0;
pub const F_GETFD: c_int = 1;
pub const F_SETFD: c_int = 2;
pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;
pub const F_GETOWN: c_int = 5;
pub const F_SETOWN: c_int = 6;
pub const F_GETLK: c_int = 7;
pub const F_SETLK: c_int = 8;
pub const F_SETLKW: c_int = 9;
pub const F_DUPFD_CLOEXEC: c_int = 17;
pub const F_DUP2FD: c_int = 18;
pub const F_DUP2FD_CLOEXEC: c_int = 19;
pub const F_RDLCK: c_short = 1;
pub const F_WRLCK: c_short = 2;
pub const F_UNLCK: c_short = 3;

pub const POSIX_FADV_NORMAL: c_int = 0;
pub const POSIX_FADV_RANDOM: c_int = 1;
pub const POSIX_FADV_SEQUENTIAL: c_int = 2;
pub const POSIX_FADV_WILLNEED: c_int = 3;
pub const POSIX_FADV_DONTNEED: c_int = 4;
pub const POSIX_FADV_NOREUSE: c_int = 5;

pub const DT_WHT: u8 = 14;

pub const F_OK: c_int = 0;
pub const X_OK: c_int = 1;
pub const W_OK: c_int = 2;
pub const R_OK: c_int = 4;

pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;

pub const LOCK_SH: c_int = F_RDLCK as c_int;
pub const LOCK_EX: c_int = F_WRLCK as c_int;
pub const LOCK_UN: c_int = F_UNLCK as c_int;
pub const LOCK_NB: c_int = 0x0080;

pub const S_IFMT: mode_t = 0xf000;
pub const S_IFIFO: mode_t = 0x1000;
pub const S_IFCHR: mode_t = 0x2000;
pub const S_IFDIR: mode_t = 0x4000;
pub const S_IFBLK: mode_t = 0x6000;
pub const S_IFREG: mode_t = 0x8000;
pub const S_IFLNK: mode_t = 0xa000;
pub const S_IFSOCK: mode_t = 0xc000;
pub const S_IRWXU: mode_t = 0x01c0;
pub const S_IRUSR: mode_t = 0x0100;
pub const S_IWUSR: mode_t = 0x0080;
pub const S_IXUSR: mode_t = 0x0040;
pub const S_IRWXG: mode_t = 0x0038;
pub const S_IRGRP: mode_t = 0x0020;
pub const S_IWGRP: mode_t = 0x0010;
pub const S_IXGRP: mode_t = 0x0008;
pub const S_IRWXO: mode_t = 0x0007;
pub const S_IROTH: mode_t = 0x0004;
pub const S_IWOTH: mode_t = 0x0002;
pub const S_IXOTH: mode_t = 0x0001;

pub const ST_RDONLY: c_ulong = 0x1;
pub const ST_NOSUID: c_ulong = 0x2;

pub const PROT_NONE: c_int = 0;
pub const PROT_READ: c_int = 1;
pub const PROT_WRITE: c_int = 2;
pub const PROT_EXEC: c_int = 4;

pub const MAP_FILE: c_int = 0;
pub const MAP_SHARED: c_int = 0x01;
pub const MAP_PRIVATE: c_int = 0x02;
pub const MAP_FIXED: c_int = 0x04;
pub const MAP_ANONYMOUS: c_int = 0x08;
pub const MAP_ANON: c_int = MAP_ANONYMOUS;
pub const MAP_NORESERVE: c_int = 0x10;
pub const MAP_CONTIG: c_int = 0x20;
pub const MAP_FAILED: *mut c_void = !0 as *mut c_void;

pub const MS_ASYNC: c_int = 1;
pub const MS_SYNC: c_int = 2;
pub const MS_INVALIDATE: c_int = 4;

pub const POSIX_MADV_NORMAL: c_int = 0;
pub const POSIX_MADV_RANDOM: c_int = 1;
pub const POSIX_MADV_SEQUENTIAL: c_int = 2;
pub const POSIX_MADV_WILLNEED: c_int = 3;
pub const POSIX_MADV_DONTNEED: c_int = 4;

pub const AF_UNSPEC: c_int = 0;
pub const AF_UNIX: c_int = 1;
pub const AF_LOCAL: c_int = AF_UNIX;
pub const AF_INET: c_int = 2;
pub const AF_INET6: c_int = 10;
pub const AF_ROUTE: c_int = 16;
pub const AF_PACKET: c_int = 17;
pub const AF_LINK: c_int = 18;
pub const AF_CAN: c_int = 29;
pub const AF_BLUETOOTH: c_int = 31;
pub const AF_ALG: c_int = 38;
pub const AF_MAX: c_int = 64;

pub const PF_UNSPEC: c_int = AF_UNSPEC;
pub const PF_UNIX: c_int = AF_UNIX;
pub const PF_LOCAL: c_int = AF_LOCAL;
pub const PF_INET: c_int = AF_INET;
pub const PF_INET6: c_int = AF_INET6;
pub const PF_ROUTE: c_int = AF_ROUTE;
pub const PF_PACKET: c_int = AF_PACKET;
pub const PF_MAX: c_int = AF_MAX;

pub const SOCK_STREAM: c_int = 1;
pub const SOCK_DGRAM: c_int = 2;
pub const SOCK_RAW: c_int = 3;
pub const SOCK_SEQPACKET: c_int = 5;
pub const SOCK_CLOEXEC: c_int = 0x10000000;
pub const SOCK_NONBLOCK: c_int = 0x20000000;

pub const SOL_SOCKET: c_int = 0xfff;
pub const SOL_IP: c_int = 0;
pub const SOL_TCP: c_int = 6;
pub const SOL_UDP: c_int = 17;
pub const SOL_IPV6: c_int = 41;
pub const SOL_ICMPV6: c_int = 58;
pub const SOL_RAW: c_int = 255;
pub const SOL_PACKET: c_int = 263;

pub const IPPROTO_IGMP: c_int = 2;
pub const IPPROTO_IPIP: c_int = 4;
pub const IPPROTO_SCTP: c_int = 132;
pub const IPPROTO_UDPLITE: c_int = 136;
pub const IPPROTO_RAW: c_int = 255;

pub const SO_DEBUG: c_int = 0x0001;
pub const SO_ACCEPTCONN: c_int = 0x0002;
pub const SO_REUSEADDR: c_int = 0x0004;
pub const SO_KEEPALIVE: c_int = 0x0008;
pub const SO_DONTROUTE: c_int = 0x0010;
pub const SO_BROADCAST: c_int = 0x0020;
pub const SO_USELOOPBACK: c_int = 0x0040;
pub const SO_LINGER: c_int = 0x0080;
pub const SO_OOBINLINE: c_int = 0x0100;
pub const SO_REUSEPORT: c_int = 0x0200;
pub const SO_SNDBUF: c_int = 0x1001;
pub const SO_RCVBUF: c_int = 0x1002;
pub const SO_SNDLOWAT: c_int = 0x1003;
pub const SO_RCVLOWAT: c_int = 0x1004;
pub const SO_SNDTIMEO: c_int = 0x1005;
pub const SO_RCVTIMEO: c_int = 0x1006;
pub const SO_ERROR: c_int = 0x1007;
pub const SO_TYPE: c_int = 0x1008;
pub const SO_CONTIMEO: c_int = 0x1009;
pub const SO_NO_CHECK: c_int = 0x100a;
pub const SO_BINDTODEVICE: c_int = 0x100b;
pub const SO_PASSCRED: c_int = 16;
pub const SO_PEERCRED: c_int = 17;
pub const SO_PRIORITY: c_int = 0x4002;
pub const SO_TIMESTAMP: c_int = 0x4004;
pub const SO_TIMESTAMPNS: c_int = 0x4005;
pub const SO_TIMESTAMPING: c_int = 0x4006;
pub const SO_ATTACH_FILTER: c_int = 0x4007;
pub const SO_DETACH_FILTER: c_int = 0x4008;

pub const SCM_RIGHTS: c_int = 0x01;

pub const IP_TOS: c_int = 1;
pub const IP_TTL: c_int = 2;
pub const IP_ADD_MEMBERSHIP: c_int = 3;
pub const IP_DROP_MEMBERSHIP: c_int = 4;
pub const IP_MULTICAST_TTL: c_int = 5;
pub const IP_MULTICAST_IF: c_int = 6;
pub const IP_MULTICAST_LOOP: c_int = 7;
pub const IP_PKTINFO: c_int = 8;
pub const IP_MTU_DISCOVER: c_int = 10;
pub const IP_UNBLOCK_SOURCE: c_int = 37;
pub const IP_BLOCK_SOURCE: c_int = 38;
pub const IP_ADD_SOURCE_MEMBERSHIP: c_int = 39;
pub const IP_DROP_SOURCE_MEMBERSHIP: c_int = 40;
pub const IP_HDRINCL: c_int = 100;
pub const IP_OPTIONS: c_int = 101;

pub const IPV6_CHECKSUM: c_int = 7;
pub const IPV6_JOIN_GROUP: c_int = 12;
pub const IPV6_LEAVE_GROUP: c_int = 13;
pub const IPV6_ADD_MEMBERSHIP: c_int = IPV6_JOIN_GROUP;
pub const IPV6_DROP_MEMBERSHIP: c_int = IPV6_LEAVE_GROUP;
pub const IPV6_UNICAST_HOPS: c_int = 16;
pub const IPV6_MULTICAST_IF: c_int = 17;
pub const IPV6_MULTICAST_HOPS: c_int = 18;
pub const IPV6_MULTICAST_LOOP: c_int = 19;
pub const IPV6_V6ONLY: c_int = 27;
pub const IPV6_RECVPKTINFO: c_int = 49;
pub const IPV6_PKTINFO: c_int = 50;
pub const IPV6_RECVHOPLIMIT: c_int = 51;
pub const IPV6_HOPLIMIT: c_int = 52;

pub const TCP_NODELAY: c_int = 0x01;
pub const TCP_KEEPALIVE: c_int = 0x02;
pub const TCP_KEEPIDLE: c_int = 0x03;
pub const TCP_KEEPINTVL: c_int = 0x04;
pub const TCP_KEEPCNT: c_int = 0x05;
pub const TCP_QUICKACK: c_int = 0x83;

pub const MSG_PEEK: c_int = 0x01;
pub const MSG_WAITALL: c_int = 0x02;
pub const MSG_OOB: c_int = 0x04;
pub const MSG_DONTWAIT: c_int = 0x08;
pub const MSG_MORE: c_int = 0x10;
pub const MSG_TRUNC: c_int = 0x200;
pub const MSG_CTRUNC: c_int = 0x1000;
pub const MSG_NOSIGNAL: c_int = 0x4000;
pub const MSG_EOR: c_int = 0x8000;
pub const MSG_CMSG_CLOEXEC: c_int = 0x40000;

pub const SHUT_RD: c_int = 0;
pub const SHUT_WR: c_int = 1;
pub const SHUT_RDWR: c_int = 2;
pub const SOMAXCONN: c_int = 255;

pub const AI_PASSIVE: c_int = 0x01;
pub const AI_CANONNAME: c_int = 0x02;
pub const AI_NUMERICHOST: c_int = 0x04;
pub const AI_NUMERICSERV: c_int = 0x08;
pub const AI_V4MAPPED: c_int = 0x10;
pub const AI_ALL: c_int = 0x20;
pub const AI_ADDRCONFIG: c_int = 0x40;

pub const EAI_ADDRFAMILY: c_int = 1;
pub const EAI_AGAIN: c_int = 2;
pub const EAI_BADFLAGS: c_int = 3;
pub const EAI_FAIL: c_int = 4;
pub const EAI_FAMILY: c_int = 5;
pub const EAI_MEMORY: c_int = 6;
pub const EAI_NODATA: c_int = 7;
pub const EAI_NONAME: c_int = 8;
pub const EAI_SERVICE: c_int = 9;
pub const EAI_SOCKTYPE: c_int = 10;
pub const EAI_SYSTEM: c_int = 11;
pub const EAI_BADHINTS: c_int = 12;
pub const EAI_PROTOCOL: c_int = 13;
pub const EAI_OVERFLOW: c_int = 14;

pub const NI_NOFQDN: c_int = 0x00000001;
pub const NI_NUMERICHOST: c_int = 0x00000002;
pub const NI_NAMEREQD: c_int = 0x00000004;
pub const NI_NUMERICSERV: c_int = 0x00000008;
pub const NI_DGRAM: c_int = 0x00000010;
pub const NI_WITHSCOPEID: c_int = 0x00000020;
pub const NI_NUMERICSCOPE: c_int = 0x00000040;
pub const NI_MAXHOST: size_t = 1025;
pub const NI_MAXSERV: size_t = 32;

pub const IFF_UP: c_int = 0x0001;
pub const IFF_BROADCAST: c_int = 0x0002;
pub const IFF_POINTOPOINT: c_int = 0x0004;
pub const IFF_RUNNING: c_int = 0x0010;
pub const IFF_MULTICAST: c_int = 0x0080;
pub const IFF_LOOPBACK: c_int = 0x0100;

pub const POLLRDNORM: c_short = 0x0001;
pub const POLLRDBAND: c_short = 0x0002;
pub const POLLIN: c_short = POLLRDNORM | POLLRDBAND;
pub const POLLPRI: c_short = 0x0004;
pub const POLLOUT: c_short = 0x0008;
pub const POLLWRNORM: c_short = POLLOUT;
pub const POLLWRBAND: c_short = 0x0010;
pub const POLLERR: c_short = 0x0020;
pub const POLLHUP: c_short = 0x0040;
pub const POLLNVAL: c_short = 0x0080;

pub const EFD_SEMAPHORE: c_int = O_BINARY;
pub const EFD_NONBLOCK: c_int = O_NONBLOCK;
pub const EFD_CLOEXEC: c_int = O_CLOEXEC;

pub const GRND_NONBLOCK: c_uint = O_NONBLOCK as c_uint;
pub const GRND_RANDOM: c_uint = O_SYNC as c_uint;

pub const SCHED_RR: c_int = 0x00;
pub const SCHED_OTHER: c_int = SCHED_RR;
pub const SCHED_FIFO: c_int = 0x01;

pub const PRIO_MIN: c_int = 1;
pub const PRIO_MAX: c_int = 254;
pub const PRIO_PROCESS: c_int = 0;
pub const PRIO_PGRP: c_int = 1;
pub const PRIO_USER: c_int = 2;

pub const RUSAGE_SELF: c_int = 0;
pub const RUSAGE_CHILDREN: c_int = -1;

pub const RLIMIT_CPU: c_int = 0;
pub const RLIMIT_FSIZE: c_int = 1;
pub const RLIMIT_DATA: c_int = 2;
pub const RLIMIT_STACK: c_int = 3;
pub const RLIMIT_CORE: c_int = 4;
pub const RLIMIT_RSS: c_int = 5;
pub const RLIMIT_MEMLOCK: c_int = 6;
pub const RLIMIT_NPROC: c_int = 7;
pub const RLIMIT_OFILE: c_int = 8;
pub const RLIMIT_NOFILE: c_int = RLIMIT_OFILE;
pub const RLIMIT_AS: c_int = 9;
pub const RLIM_INFINITY: rlim_t = 0x7fffffff;

pub const CLOCK_REALTIME: clockid_t = 0;
pub const CLOCK_MONOTONIC: clockid_t = 1;
pub const CLOCK_PROCESS_CPUTIME_ID: clockid_t = 2;
pub const CLOCK_THREAD_CPUTIME_ID: clockid_t = 3;
pub const TIMER_ABSTIME: c_int = 1;

pub const RTLD_LAZY: c_int = 0x01;
pub const RTLD_NOW: c_int = 0x02;
pub const RTLD_GLOBAL: c_int = 0x04;
pub const RTLD_LOCAL: c_int = 0x08;
pub const RTLD_NOLOAD: c_int = 0x10;
pub const RTLD_DEFAULT: *mut c_void = ptr::null_mut();
pub const RTLD_NEXT: *mut c_void = !0usize as *mut c_void;

pub const PTHREAD_CREATE_DETACHED: c_int = 0;
pub const PTHREAD_CREATE_JOINABLE: c_int = 1;
pub const PTHREAD_EXPLICIT_SCHED: c_int = 1;
pub const PTHREAD_INHERIT_SCHED: c_int = 0;
pub const PTHREAD_MUTEX_NORMAL: c_int = 0;
pub const PTHREAD_MUTEX_ERRORCHECK: c_int = 1;
pub const PTHREAD_MUTEX_RECURSIVE: c_int = 2;
pub const PTHREAD_MUTEX_DEFAULT: c_int = PTHREAD_MUTEX_RECURSIVE;
pub const PTHREAD_PROCESS_PRIVATE: c_int = 0;
pub const PTHREAD_PROCESS_SHARED: c_int = 1;
pub const PTHREAD_ONCE_INIT: pthread_once_t = 0;
pub const PTHREAD_STACK_MIN: size_t = 8192;
pub const PTHREAD_MUTEX_INITIALIZER: pthread_mutex_t = pthread_mutex_t {
    PMUTEX_ulMutex: 0,
    PMUTEX_iType: PTHREAD_MUTEX_DEFAULT,
};
pub const PTHREAD_COND_INITIALIZER: pthread_cond_t = pthread_cond_t {
    TCD_ulSignal: 0,
    TCD_ulMutex: 0,
    TCD_ulCounter: 0,
};
pub const PTHREAD_RWLOCK_INITIALIZER: pthread_rwlock_t = pthread_rwlock_t {
    PRWLOCK_ulRwLock: 0,
    PRWLOCK_ulReserved: [0; 3],
    PRWLOCK_uiReserved: [0; 4],
};

pub const POSIX_SPAWN_RESETIDS: c_short = 0x01;
pub const POSIX_SPAWN_SETPGROUP: c_short = 0x02;
pub const POSIX_SPAWN_SETSIGDEF: c_short = 0x04;
pub const POSIX_SPAWN_SETSIGMASK: c_short = 0x08;
pub const POSIX_SPAWN_SETSCHEDPARAM: c_short = 0x10;
pub const POSIX_SPAWN_SETSCHEDULER: c_short = 0x20;
pub const POSIX_SPAWN_EXT_NO_FILE_INHERIT: c_ulong = 0x00000001;
pub const POSIX_SPAWN_EXT_NO_FILE_INHERIT_EXC_STD: c_ulong = 0x00000002;
pub const POSIX_SPAWN_EXT_NO_FILE_INHERIT_CLOEXEC: c_ulong = 0x00000004;

pub const LW_OPTION_NOT_WAIT: c_ulong = 0;
pub const LW_OPTION_WAIT_INFINITE: c_ulong = c_ulong::MAX;
pub const LW_OPTION_VUTEX_EQU: c_int = 0;
pub const LW_OPTION_VUTEX_NOT_EQU: c_int = 1;
pub const LW_OPTION_VUTEX_LESS: c_int = 2;
pub const LW_OPTION_VUTEX_LESS_EQU: c_int = 3;
pub const LW_OPTION_VUTEX_GREATER: c_int = 4;
pub const LW_OPTION_VUTEX_GREATER_EQU: c_int = 5;
pub const LW_OPTION_VUTEX_AND: c_int = 6;
pub const LW_OPTION_VUTEX_OR: c_int = 7;
pub const LW_OPTION_VUTEX_NOT: c_int = 8;
pub const LW_OPTION_VUTEX_SIGNAL_INTER: c_int = 0x40000000;
pub const LW_OPTION_VUTEX_FLAG_WAKEALL: c_int = 0x0001;
pub const LW_OPTION_VUTEX_FLAG_DONTSET: c_int = 0x0002;
pub const LW_OPTION_VUTEX_FLAG_DEEPWAKE: c_int = 0x0004;

pub const LW_VPROC_EXIT_NORMAL: c_int = 0;
pub const LW_VPROC_EXIT_FORCE: c_int = 1;

pub const FIONREAD: c_uint = 0x01;
pub const FIONBIO: c_uint = 0x10;
pub const TIOCGWINSZ: c_uint = 0x40087468;
pub const TIOCSWINSZ: c_uint = 0x80087467;

pub const NCCS: usize = 19;
pub const VINTR: usize = 0;
pub const VQUIT: usize = 1;
pub const VERASE: usize = 2;
pub const VKILL: usize = 3;
pub const VEOF: usize = 4;
pub const VTIME: usize = 5;
pub const VMIN: usize = 6;
pub const VSWTC: usize = 7;
pub const VSTART: usize = 8;
pub const VSTOP: usize = 9;
pub const VSUSP: usize = 10;
pub const VEOL: usize = 11;
pub const VREPRINT: usize = 12;
pub const VDISCARD: usize = 13;
pub const VWERASE: usize = 14;
pub const VLNEXT: usize = 15;
pub const VEOL2: usize = 16;

pub const IGNBRK: tcflag_t = 0o000001;
pub const BRKINT: tcflag_t = 0o000002;
pub const IGNPAR: tcflag_t = 0o000004;
pub const PARMRK: tcflag_t = 0o000010;
pub const INPCK: tcflag_t = 0o000020;
pub const ISTRIP: tcflag_t = 0o000040;
pub const INLCR: tcflag_t = 0o000100;
pub const IGNCR: tcflag_t = 0o000200;
pub const ICRNL: tcflag_t = 0o000400;
pub const IUCLC: tcflag_t = 0o001000;
pub const IXON: tcflag_t = 0o002000;
pub const IXANY: tcflag_t = 0o004000;
pub const IXOFF: tcflag_t = 0o010000;
pub const IMAXBEL: tcflag_t = 0o020000;
pub const OPOST: tcflag_t = 0o000001;
pub const OLCUC: tcflag_t = 0o000002;
pub const ONLCR: tcflag_t = 0o000004;
pub const OCRNL: tcflag_t = 0o000010;
pub const ONOCR: tcflag_t = 0o000020;
pub const ONLRET: tcflag_t = 0o000040;
pub const OFILL: tcflag_t = 0o000100;
pub const OFDEL: tcflag_t = 0o000200;
pub const NLDLY: tcflag_t = 0o000400;
pub const NL0: tcflag_t = 0o000000;
pub const NL1: tcflag_t = 0o000400;
pub const CRDLY: tcflag_t = 0o003000;
pub const CR0: tcflag_t = 0o000000;
pub const CR1: tcflag_t = 0o001000;
pub const CR2: tcflag_t = 0o002000;
pub const CR3: tcflag_t = 0o003000;
pub const TABDLY: tcflag_t = 0o014000;
pub const TAB0: tcflag_t = 0o000000;
pub const TAB1: tcflag_t = 0o004000;
pub const TAB2: tcflag_t = 0o010000;
pub const TAB3: tcflag_t = 0o014000;
pub const XTABS: tcflag_t = 0o014000;
pub const BSDLY: tcflag_t = 0o020000;
pub const BS0: tcflag_t = 0o000000;
pub const BS1: tcflag_t = 0o020000;
pub const VTDLY: tcflag_t = 0o040000;
pub const VT0: tcflag_t = 0o000000;
pub const VT1: tcflag_t = 0o040000;
pub const FFDLY: tcflag_t = 0o100000;
pub const FF0: tcflag_t = 0o000000;
pub const FF1: tcflag_t = 0o100000;
pub const CLOCAL: tcflag_t = 0x1;
pub const CREAD: tcflag_t = 0x2;
pub const CS5: tcflag_t = 0x0;
pub const CS6: tcflag_t = 0x4;
pub const CS7: tcflag_t = 0x8;
pub const CS8: tcflag_t = 0xc;
pub const CSIZE: tcflag_t = 0xc;
pub const HUPCL: tcflag_t = 0x10;
pub const CSTOPB: tcflag_t = 0x20;
pub const PARENB: tcflag_t = 0x40;
pub const PARODD: tcflag_t = 0x80;
pub const CRTSCTS: tcflag_t = 0x20000000;
pub const ISIG: tcflag_t = 0o000001;
pub const ICANON: tcflag_t = 0o000002;
pub const XCASE: tcflag_t = 0o000004;
pub const ECHO: tcflag_t = 0o000010;
pub const ECHOE: tcflag_t = 0o000020;
pub const ECHOK: tcflag_t = 0o000040;
pub const ECHONL: tcflag_t = 0o000100;
pub const NOFLSH: tcflag_t = 0o000200;
pub const TOSTOP: tcflag_t = 0o000400;
pub const ECHOCTL: tcflag_t = 0o001000;
pub const ECHOPRT: tcflag_t = 0o002000;
pub const ECHOKE: tcflag_t = 0o004000;
pub const FLUSHO: tcflag_t = 0o010000;
pub const PENDIN: tcflag_t = 0o040000;
pub const IEXTEN: tcflag_t = 0o100000;
pub const TCSANOW: c_int = 0;
pub const TCSADRAIN: c_int = 1;
pub const TCSAFLUSH: c_int = 2;
pub const TCIFLUSH: c_int = 0;
pub const TCOFLUSH: c_int = 1;
pub const TCIOFLUSH: c_int = 2;
pub const TCOOFF: c_int = 0;
pub const TCOON: c_int = 1;
pub const TCIOFF: c_int = 2;
pub const TCION: c_int = 3;

pub const B0: speed_t = 0x00000000;
pub const B50: speed_t = 0x00010000;
pub const B75: speed_t = 0x00020000;
pub const B110: speed_t = 0x00030000;
pub const B134: speed_t = 0x00040000;
pub const B150: speed_t = 0x00050000;
pub const B200: speed_t = 0x00060000;
pub const B300: speed_t = 0x00070000;
pub const B600: speed_t = 0x00080000;
pub const B1200: speed_t = 0x00090000;
pub const B1800: speed_t = 0x000a0000;
pub const B2400: speed_t = 0x000b0000;
pub const B4800: speed_t = 0x000c0000;
pub const B9600: speed_t = 0x000d0000;
pub const B19200: speed_t = 0x000e0000;
pub const B38400: speed_t = 0x000f0000;
pub const B57600: speed_t = 0x10010000;
pub const B115200: speed_t = 0x10020000;
pub const B230400: speed_t = 0x10030000;
pub const B460800: speed_t = 0x10040000;
pub const B500000: speed_t = 0x10050000;
pub const B576000: speed_t = 0x10060000;
pub const B921600: speed_t = 0x10070000;
pub const B1000000: speed_t = 0x10080000;
pub const B1152000: speed_t = 0x10090000;
pub const B1500000: speed_t = 0x100a0000;
pub const B2000000: speed_t = 0x100b0000;
pub const B2500000: speed_t = 0x100c0000;
pub const B3000000: speed_t = 0x100d0000;
pub const B3500000: speed_t = 0x100e0000;
pub const B4000000: speed_t = 0x100f0000;

pub const _SC_ARG_MAX: c_int = 1;
pub const _SC_CHILD_MAX: c_int = 2;
pub const _SC_CLK_TCK: c_int = 3;
pub const _SC_NGROUPS_MAX: c_int = 4;
pub const _SC_OPEN_MAX: c_int = 5;
pub const _SC_JOB_CONTROL: c_int = 6;
pub const _SC_SAVED_IDS: c_int = 7;
pub const _SC_VERSION: c_int = 8;
pub const _SC_BC_BASE_MAX: c_int = 9;
pub const _SC_BC_DIM_MAX: c_int = 10;
pub const _SC_BC_SCALE_MAX: c_int = 11;
pub const _SC_BC_STRING_MAX: c_int = 12;
pub const _SC_COLL_WEIGHTS_MAX: c_int = 13;
pub const _SC_EXPR_NEST_MAX: c_int = 14;
pub const _SC_LINE_MAX: c_int = 15;
pub const _SC_RE_DUP_MAX: c_int = 16;
pub const _SC_2_VERSION: c_int = 17;
pub const _SC_2_C_BIND: c_int = 18;
pub const _SC_2_C_DEV: c_int = 19;
pub const _SC_2_CHAR_TERM: c_int = 20;
pub const _SC_2_FORT_DEV: c_int = 21;
pub const _SC_2_FORT_RUN: c_int = 22;
pub const _SC_2_LOCALEDEF: c_int = 23;
pub const _SC_2_SW_DEV: c_int = 24;
pub const _SC_2_UPE: c_int = 25;
pub const _SC_STREAM_MAX: c_int = 26;
pub const _SC_TZNAME_MAX: c_int = 27;
pub const _SC_ASYNCHRONOUS_IO: c_int = 28;
pub const _SC_MAPPED_FILES: c_int = 29;
pub const _SC_MEMLOCK: c_int = 30;
pub const _SC_MEMLOCK_RANGE: c_int = 31;
pub const _SC_MEMORY_PROTECTION: c_int = 32;
pub const _SC_MESSAGE_PASSING: c_int = 33;
pub const _SC_PRIORITIZED_IO: c_int = 34;
pub const _SC_PRIORITY_SCHEDULING: c_int = 35;
pub const _SC_REALTIME_SIGNALS: c_int = 36;
pub const _SC_SEMAPHORES: c_int = 37;
pub const _SC_FSYNC: c_int = 38;
pub const _SC_SHARED_MEMORY_OBJECTS: c_int = 39;
pub const _SC_SYNCHRONIZED_IO: c_int = 40;
pub const _SC_TIMERS: c_int = 41;
pub const _SC_AIO_LISTIO_MAX: c_int = 42;
pub const _SC_AIO_MAX: c_int = 43;
pub const _SC_AIO_PRIO_DELTA_MAX: c_int = 44;
pub const _SC_DELAYTIMER_MAX: c_int = 45;
pub const _SC_MQ_OPEN_MAX: c_int = 46;
pub const _SC_PAGESIZE: c_int = 47;
pub const _SC_PAGE_SIZE: c_int = _SC_PAGESIZE;
pub const _SC_RTSIG_MAX: c_int = 48;
pub const _SC_SEM_NSEMS_MAX: c_int = 49;
pub const _SC_SEM_VALUE_MAX: c_int = 50;
pub const _SC_SIGQUEUE_MAX: c_int = 51;
pub const _SC_TIMER_MAX: c_int = 52;
pub const _SC_IOV_MAX: c_int = 56;
pub const _SC_NPROCESSORS_CONF: c_int = 57;
pub const _SC_NPROCESSORS_ONLN: c_int = 58;
pub const _SC_2_PBS: c_int = 59;
pub const _SC_2_PBS_ACCOUNTING: c_int = 60;
pub const _SC_2_PBS_CHECKPOINT: c_int = 61;
pub const _SC_2_PBS_LOCATE: c_int = 62;
pub const _SC_2_PBS_MESSAGE: c_int = 63;
pub const _SC_2_PBS_TRACK: c_int = 64;
pub const _SC_ADVISORY_INFO: c_int = 65;
pub const _SC_BARRIERS: c_int = 66;
pub const _SC_CLOCK_SELECTION: c_int = 67;
pub const _SC_CPUTIME: c_int = 68;
pub const _SC_FILE_LOCKING: c_int = 69;
pub const _SC_GETGR_R_SIZE_MAX: c_int = 70;
pub const _SC_GETPW_R_SIZE_MAX: c_int = 71;
pub const _SC_HOST_NAME_MAX: c_int = 72;
pub const _SC_LOGIN_NAME_MAX: c_int = 73;
pub const _SC_MONOTONIC_CLOCK: c_int = 74;
pub const _SC_MQ_PRIO_MAX: c_int = 75;
pub const _SC_READER_WRITER_LOCKS: c_int = 76;
pub const _SC_REGEXP: c_int = 77;
pub const _SC_SHELL: c_int = 78;
pub const _SC_SPAWN: c_int = 79;
pub const _SC_SPIN_LOCKS: c_int = 80;
pub const _SC_SPORADIC_SERVER: c_int = 81;
pub const _SC_THREAD_ATTR_STACKADDR: c_int = 82;
pub const _SC_THREAD_ATTR_STACKSIZE: c_int = 83;
pub const _SC_THREAD_CPUTIME: c_int = 84;
pub const _SC_THREAD_DESTRUCTOR_ITERATIONS: c_int = 85;
pub const _SC_THREAD_KEYS_MAX: c_int = 86;
pub const _SC_THREAD_PRIO_INHERIT: c_int = 87;
pub const _SC_THREAD_PRIO_PROTECT: c_int = 88;
pub const _SC_THREAD_PRIORITY_SCHEDULING: c_int = 89;
pub const _SC_THREAD_PROCESS_SHARED: c_int = 90;
pub const _SC_THREAD_SAFE_FUNCTIONS: c_int = 91;
pub const _SC_THREAD_SPORADIC_SERVER: c_int = 92;
pub const _SC_THREAD_STACK_MIN: c_int = 93;
pub const _SC_THREAD_THREADS_MAX: c_int = 94;
pub const _SC_TIMEOUTS: c_int = 95;
pub const _SC_THREADS: c_int = 96;
pub const _SC_TRACE: c_int = 97;
pub const _SC_TRACE_EVENT_FILTER: c_int = 98;
pub const _SC_TRACE_INHERIT: c_int = 99;
pub const _SC_TRACE_LOG: c_int = 100;
pub const _SC_TTY_NAME_MAX: c_int = 101;
pub const _SC_TYPED_MEMORY_OBJECTS: c_int = 102;
pub const _SC_V6_ILP32_OFF32: c_int = 103;
pub const _SC_V6_ILP32_OFFBIG: c_int = 104;
pub const _SC_V6_LP64_OFF64: c_int = 105;
pub const _SC_V6_LPBIG_OFFBIG: c_int = 106;
pub const _SC_ATEXIT_MAX: c_int = 107;
pub const _SC_XOPEN_CRYPT: c_int = 108;
pub const _SC_XOPEN_ENH_I18N: c_int = 109;
pub const _SC_XOPEN_LEGACY: c_int = 110;
pub const _SC_XOPEN_REALTIME: c_int = 111;
pub const _SC_XOPEN_REALTIME_THREADS: c_int = 112;
pub const _SC_XOPEN_SHM: c_int = 113;
pub const _SC_XOPEN_STREAMS: c_int = 114;
pub const _SC_XOPEN_UNIX: c_int = 115;
pub const _SC_XOPEN_VERSION: c_int = 116;
pub const _SC_XOPEN_XCU_VERSION: c_int = 117;
pub const _SC_IPV6: c_int = 118;
pub const _SC_RAW_SOCKETS: c_int = 119;
pub const _SC_SYMLOOP_MAX: c_int = 120;
pub const _SC_PHYS_PAGES: c_int = 500;
pub const _SC_AVPHYS_PAGES: c_int = 501;
pub const _SC_KERNS_PAGES: c_int = 502;
pub const _SC_AVKERNS_PAGES: c_int = 503;
pub const _SC_HETRCC_CONF: c_int = 504;
pub const _SC_HETRCC_ONLN: c_int = 505;

pub const _PC_LINK_MAX: c_int = 1;
pub const _PC_MAX_CANON: c_int = 2;
pub const _PC_MAX_INPUT: c_int = 3;
pub const _PC_NAME_MAX: c_int = 4;
pub const _PC_PATH_MAX: c_int = 5;
pub const _PC_PIPE_BUF: c_int = 6;
pub const _PC_CHOWN_RESTRICTED: c_int = 7;
pub const _PC_NO_TRUNC: c_int = 8;
pub const _PC_VDISABLE: c_int = 9;
pub const _PC_SYMLINK_MAX: c_int = 20;

pub const LC_ALL: c_int = 0;
pub const LC_COLLATE: c_int = 1;
pub const LC_CTYPE: c_int = 2;
pub const LC_MONETARY: c_int = 3;
pub const LC_NUMERIC: c_int = 4;
pub const LC_TIME: c_int = 5;
pub const LC_MESSAGES: c_int = 6;

const fn cmsg_align(len: usize) -> usize {
    (len + size_of::<usize>() - 1) & !(size_of::<usize>() - 1)
}

f! {
    pub const safe fn WIFEXITED(status: c_int) -> bool {
        !WIFSTOPPED(status) && (status & 0xff00) == 0
    }

    pub const safe fn WIFSIGNALED(status: c_int) -> bool {
        !WIFSTOPPED(status) && (status & 0xff00) != 0
    }

    pub const safe fn WIFSTOPPED(status: c_int) -> bool {
        (status & 0xff0000) != 0
    }

    pub const safe fn WIFCONTINUED(_status: c_int) -> bool {
        false
    }

    pub const safe fn WEXITSTATUS(status: c_int) -> c_int {
        status & 0xff
    }

    pub const safe fn WTERMSIG(status: c_int) -> c_int {
        (status >> 8) & 0xff
    }

    pub const safe fn WSTOPSIG(status: c_int) -> c_int {
        (status >> 16) & 0xff
    }

    pub const safe fn WCOREDUMP(_status: c_int) -> bool {
        false
    }

    pub const safe fn W_EXITCODE(ret: c_int, sig: c_int) -> c_int {
        (ret & 0xff) | ((sig & 0xff) << 8)
    }

    pub const safe fn W_STOPCODE(sig: c_int) -> c_int {
        (sig & 0xff) << 16
    }

    pub unsafe fn FD_CLR(fd: c_int, set: *mut fd_set) -> () {
        let fd = fd as usize;
        let size = size_of_val(&(*set).fds_bits[0]) * 8;
        let Some(slot) = (*set).fds_bits.get_mut(fd / size) else {
            panic!("fd {fd} out of range");
        };
        *slot &= !(1 << (fd % size));
    }

    pub unsafe fn FD_ISSET(fd: c_int, set: *const fd_set) -> bool {
        let fd = fd as usize;
        let size = size_of_val(&(*set).fds_bits[0]) * 8;
        let Some(slot) = (*set).fds_bits.get(fd / size) else {
            panic!("fd {fd} out of range");
        };
        (*slot & (1 << (fd % size))) != 0
    }

    pub unsafe fn FD_SET(fd: c_int, set: *mut fd_set) -> () {
        let fd = fd as usize;
        let size = size_of_val(&(*set).fds_bits[0]) * 8;
        let Some(slot) = (*set).fds_bits.get_mut(fd / size) else {
            panic!("fd {fd} out of range");
        };
        *slot |= 1 << (fd % size);
    }

    pub unsafe fn FD_ZERO(set: *mut fd_set) -> () {
        (*set).fds_bits.fill(0);
    }

    pub const unsafe fn CMSG_ALIGN(len: usize) -> usize {
        cmsg_align(len)
    }

    pub unsafe fn CMSG_FIRSTHDR(mhdr: *const msghdr) -> *mut cmsghdr {
        if ((*mhdr).msg_controllen as usize) >= size_of::<cmsghdr>() {
            (*mhdr).msg_control as *mut cmsghdr
        } else {
            ptr::null_mut()
        }
    }

    pub unsafe fn CMSG_NXTHDR(mhdr: *const msghdr, cmsg: *const cmsghdr) -> *mut cmsghdr {
        if cmsg.is_null() {
            return CMSG_FIRSTHDR(mhdr);
        }
        let next = (cmsg as *const u8).add(cmsg_align((*cmsg).cmsg_len as usize));
        let end = ((*mhdr).msg_control as *const u8).add((*mhdr).msg_controllen as usize);
        if next.add(cmsg_align(size_of::<cmsghdr>())) > end {
            ptr::null_mut()
        } else {
            next as *mut cmsghdr
        }
    }

    pub unsafe fn CMSG_DATA(cmsg: *const cmsghdr) -> *mut c_uchar {
        (cmsg as *mut u8).add(cmsg_align(size_of::<cmsghdr>())) as *mut c_uchar
    }

    pub const unsafe fn CMSG_SPACE(length: c_uint) -> c_uint {
        (cmsg_align(size_of::<cmsghdr>()) + cmsg_align(length as usize)) as c_uint
    }

    pub const unsafe fn CMSG_LEN(length: c_uint) -> c_uint {
        (cmsg_align(size_of::<cmsghdr>()) + length as usize) as c_uint
    }

    pub unsafe fn kill(pid: crate::pid_t, sig: c_int) -> c_int {
        __sylixos_kill(pid as c_long as c_ulong, sig)
    }

    pub unsafe fn sigqueue(pid: crate::pid_t, sig: c_int, value: crate::sigval) -> c_int {
        __sylixos_sigqueue(pid as c_long as c_ulong, sig, value)
    }

    pub unsafe fn fgets(buf: *mut c_char, n: c_int, stream: *mut crate::FILE) -> *mut c_char {
        if n <= 0 {
            return ptr::null_mut();
        }
        __sylixos_fgets(buf, n as size_t, stream)
    }

    pub unsafe fn ttyname_r(fd: c_int, buf: *mut c_char, buflen: size_t) -> c_int {
        if buf.is_null() || buflen == 0 {
            return EINVAL;
        }
        *buf = 0;
        let ret = __sylixos_ttyname_r(fd, buf, buflen);
        if ret == buf as usize {
            0
        } else if ret == 0 {
            if *buf != 0 {
                0
            } else {
                let err = *__errno();
                if err != 0 { err } else { ENOTTY }
            }
        } else {
            ret as c_int
        }
    }
}

extern "C" {
    #[link_name = "kill"]
    fn __sylixos_kill(ulId: c_ulong, iSigNo: c_int) -> c_int;
    #[link_name = "sigqueue"]
    fn __sylixos_sigqueue(ulId: c_ulong, iSigNo: c_int, sigvalue: crate::sigval) -> c_int;
    #[link_name = "fgets"]
    fn __sylixos_fgets(buf: *mut c_char, n: size_t, stream: *mut crate::FILE) -> *mut c_char;
    #[link_name = "ttyname_r"]
    fn __sylixos_ttyname_r(fd: c_int, buf: *mut c_char, buflen: size_t) -> usize;
}

extern "C" {
    pub static mut environ: *mut *mut c_char;

    pub fn __errno() -> *mut c_int;
    pub fn sync();
    pub fn fdatasync(fd: c_int) -> c_int;
    pub fn statfs(path: *const c_char, buf: *mut statfs) -> c_int;
    pub fn fstatfs(fd: c_int, buf: *mut statfs) -> c_int;
    pub fn seekdir(dirp: *mut crate::DIR, loc: c_long);
    pub fn telldir(dirp: *mut crate::DIR) -> c_long;
    pub fn posix_fadvise(fd: c_int, offset: off_t, len: off_t, advise: c_int) -> c_int;
    pub fn posix_fallocate(fd: c_int, offset: off_t, len: off_t) -> c_int;
    pub fn waitid(
        idtype: idtype_t,
        id: id_t,
        infop: *mut siginfo_t,
        options: c_int,
    ) -> c_int;
    pub fn wait3(
        status: *mut c_int,
        options: c_int,
        rusage: *mut crate::rusage,
    ) -> crate::pid_t;
    pub fn wait4(
        pid: crate::pid_t,
        status: *mut c_int,
        options: c_int,
        rusage: *mut crate::rusage,
    ) -> crate::pid_t;
    pub fn sethostname(name: *const c_char, len: size_t) -> c_int;
    pub fn setgroups(ngroups: c_int, ptr: *const crate::gid_t) -> c_int;

    pub fn API_VutexPend(piVar: *mut c_int, iDesired: c_int, ulTimeout: c_ulong) -> c_int;
    pub fn API_VutexPost(piVar: *mut c_int, iValue: c_int) -> c_int;
    pub fn API_VutexPendEx(
        piVar: *mut c_int,
        iCompare: c_int,
        iDesired: c_int,
        ulTimeout: c_ulong,
    ) -> c_int;
    pub fn API_VutexPostEx(piVar: *mut c_int, iValue: c_int, iFlags: c_int) -> c_int;

    pub fn vprocGetPath(pid: crate::pid_t, pcPath: *mut c_char, stMaxLen: size_t) -> c_int;
    pub fn vprocExitModeGet(pid: crate::pid_t, piMode: *mut c_int) -> c_int;
    pub fn vprocExitModeSet(pid: crate::pid_t, iMode: c_int) -> c_int;

    pub fn posix_spawn(
        pid: *mut crate::pid_t,
        path: *const c_char,
        file_actions: *const posix_spawn_file_actions_t,
        attrp: *const posix_spawnattr_t,
        argv: *const *mut c_char,
        envp: *const *mut c_char,
    ) -> c_int;
    pub fn posix_spawnp(
        pid: *mut crate::pid_t,
        file: *const c_char,
        file_actions: *const posix_spawn_file_actions_t,
        attrp: *const posix_spawnattr_t,
        argv: *const *mut c_char,
        envp: *const *mut c_char,
    ) -> c_int;
    pub fn posix_spawnattr_init(attrp: *mut posix_spawnattr_t) -> c_int;
    pub fn posix_spawnattr_destroy(attrp: *mut posix_spawnattr_t) -> c_int;
    pub fn posix_spawnattr_getwd(
        attrp: *const posix_spawnattr_t,
        pwd: *mut c_char,
        size: size_t,
    ) -> c_int;
    pub fn posix_spawnattr_setwd(attrp: *mut posix_spawnattr_t, pwd: *const c_char) -> c_int;
    pub fn posix_spawnattr_getsigdefault(
        attrp: *const posix_spawnattr_t,
        sigdefault: *mut sigset_t,
    ) -> c_int;
    pub fn posix_spawnattr_setsigdefault(
        attrp: *mut posix_spawnattr_t,
        sigdefault: *const sigset_t,
    ) -> c_int;
    pub fn posix_spawnattr_getsigmask(
        attrp: *const posix_spawnattr_t,
        sigmask: *mut sigset_t,
    ) -> c_int;
    pub fn posix_spawnattr_setsigmask(
        attrp: *mut posix_spawnattr_t,
        sigmask: *const sigset_t,
    ) -> c_int;
    pub fn posix_spawnattr_getflags(
        attrp: *const posix_spawnattr_t,
        flags: *mut c_short,
    ) -> c_int;
    pub fn posix_spawnattr_setflags(attrp: *mut posix_spawnattr_t, flags: c_short) -> c_int;
    pub fn posix_spawnattr_getextflags(
        attrp: *const posix_spawnattr_t,
        flags: *mut c_ulong,
    ) -> c_int;
    pub fn posix_spawnattr_setextflags(attrp: *mut posix_spawnattr_t, flags: c_ulong) -> c_int;
    pub fn posix_spawnattr_getpgroup(
        attrp: *const posix_spawnattr_t,
        pgroup: *mut crate::pid_t,
    ) -> c_int;
    pub fn posix_spawnattr_setpgroup(
        attrp: *mut posix_spawnattr_t,
        pgroup: crate::pid_t,
    ) -> c_int;
    pub fn posix_spawnattr_getschedpolicy(
        attrp: *const posix_spawnattr_t,
        schedpolicy: *mut c_int,
    ) -> c_int;
    pub fn posix_spawnattr_setschedpolicy(
        attrp: *mut posix_spawnattr_t,
        schedpolicy: c_int,
    ) -> c_int;
    pub fn posix_spawnattr_getschedparam(
        attrp: *const posix_spawnattr_t,
        schedparam: *mut sched_param,
    ) -> c_int;
    pub fn posix_spawnattr_setschedparam(
        attrp: *mut posix_spawnattr_t,
        schedparam: *const sched_param,
    ) -> c_int;
    pub fn posix_spawn_file_actions_init(file_actions: *mut posix_spawn_file_actions_t) -> c_int;
    pub fn posix_spawn_file_actions_destroy(
        file_actions: *mut posix_spawn_file_actions_t,
    ) -> c_int;
    pub fn posix_spawn_file_actions_addopen(
        file_actions: *mut posix_spawn_file_actions_t,
        fd: c_int,
        path: *const c_char,
        oflag: c_int,
        mode: mode_t,
    ) -> c_int;
    pub fn posix_spawn_file_actions_addclose(
        file_actions: *mut posix_spawn_file_actions_t,
        fd: c_int,
    ) -> c_int;
    pub fn posix_spawn_file_actions_adddup2(
        file_actions: *mut posix_spawn_file_actions_t,
        fd: c_int,
        newfd: c_int,
    ) -> c_int;

    pub fn bind(sockfd: c_int, addr: *const sockaddr, addrlen: socklen_t) -> c_int;
    pub fn accept4(
        sockfd: c_int,
        addr: *mut sockaddr,
        addrlen: *mut socklen_t,
        flags: c_int,
    ) -> c_int;
    pub fn recvfrom(
        sockfd: c_int,
        buf: *mut c_void,
        len: size_t,
        flags: c_int,
        src_addr: *mut sockaddr,
        addrlen: *mut socklen_t,
    ) -> ssize_t;
    pub fn recvmsg(sockfd: c_int, msg: *mut msghdr, flags: c_int) -> ssize_t;
    pub fn sendmsg(sockfd: c_int, msg: *const msghdr, flags: c_int) -> ssize_t;
    pub fn getifaddrs(ifap: *mut *mut ifaddrs) -> c_int;
    pub fn freeifaddrs(ifa: *mut ifaddrs);
    pub fn getnameinfo(
        sa: *const sockaddr,
        salen: socklen_t,
        host: *mut c_char,
        hostlen: socklen_t,
        serv: *mut c_char,
        servlen: socklen_t,
        flags: c_int,
    ) -> c_int;
    pub fn if_nameindex() -> *mut if_nameindex;
    pub fn if_freenameindex(ptr: *mut if_nameindex);

    pub fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
    pub fn ioctl(fd: c_int, request: c_uint, ...) -> c_int;
    pub fn ppoll(
        fds: *mut crate::pollfd,
        nfds: nfds_t,
        tmo_p: *const crate::timespec,
        sigmask: *const sigset_t,
    ) -> c_int;
    pub fn eventfd(initval: c_uint, flags: c_int) -> c_int;
    pub fn eventfd_read(fd: c_int, value: *mut eventfd_t) -> c_int;
    pub fn eventfd_write(fd: c_int, value: eventfd_t) -> c_int;

    pub fn getrandom(buf: *mut c_void, buflen: size_t, flags: c_uint) -> ssize_t;
    pub fn getentropy(buf: *mut c_void, buflen: size_t) -> c_int;

    pub fn dirfd(dirp: *mut crate::DIR) -> c_int;
    pub fn futimes(fd: c_int, times: *const crate::timeval) -> c_int;
    pub fn stat64(path: *const c_char, buf: *mut stat64) -> c_int;
    pub fn lstat64(path: *const c_char, buf: *mut stat64) -> c_int;
    pub fn fstat64(fildes: c_int, buf: *mut stat64) -> c_int;
    pub fn pread64(fd: c_int, buf: *mut c_void, count: size_t, offset: off64_t) -> ssize_t;
    pub fn pwrite64(fd: c_int, buf: *const c_void, count: size_t, offset: off64_t) -> ssize_t;
    pub fn readv(fd: c_int, iov: *const crate::iovec, iovcnt: c_int) -> ssize_t;
    pub fn writev(fd: c_int, iov: *const crate::iovec, iovcnt: c_int) -> ssize_t;
    pub fn lseek64(fd: c_int, offset: off64_t, whence: c_int) -> off64_t;
    pub fn ftruncate64(fd: c_int, length: off64_t) -> c_int;
    pub fn mmap64(
        addr: *mut c_void,
        len: size_t,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: off64_t,
    ) -> *mut c_void;
    pub fn msync(addr: *mut c_void, len: size_t, flags: c_int) -> c_int;
    pub fn posix_madvise(addr: *mut c_void, len: size_t, advice: c_int) -> c_int;
    pub fn shm_open(name: *const c_char, oflag: c_int, mode: mode_t) -> c_int;
    pub fn shm_unlink(name: *const c_char) -> c_int;
    pub fn makedev(major: c_uint, minor: c_uint) -> dev_t;
    pub fn major(dev: dev_t) -> c_uint;
    pub fn minor(dev: dev_t) -> c_uint;

    pub fn uname(buf: *mut utsname) -> c_int;
    pub fn getpagesize() -> c_int;
    pub fn mprotect(addr: *mut c_void, len: size_t, prot: c_int) -> c_int;
    pub fn gettimeofday(tp: *mut crate::timeval, tz: *mut c_void) -> c_int;
    pub fn clock_gettime(clockid: clockid_t, tp: *mut crate::timespec) -> c_int;
    pub fn clock_settime(clockid: clockid_t, tp: *const crate::timespec) -> c_int;
    pub fn clock_getres(clockid: clockid_t, res: *mut crate::timespec) -> c_int;
    pub fn clock_nanosleep(
        clock_id: clockid_t,
        flags: c_int,
        rqtp: *const crate::timespec,
        rmtp: *mut crate::timespec,
    ) -> c_int;
    pub fn getrlimit(resource: c_int, rlim: *mut crate::rlimit) -> c_int;
    pub fn setrlimit(resource: c_int, rlim: *const crate::rlimit) -> c_int;
    pub fn getpriority(which: c_int, who: id_t) -> c_int;
    pub fn setpriority(which: c_int, who: id_t, prio: c_int) -> c_int;

    pub fn strerror_r(errnum: c_int, buf: *mut c_char, buflen: size_t) -> c_int;
    pub fn getpwuid_r(
        uid: crate::uid_t,
        pwd: *mut passwd,
        buf: *mut c_char,
        buflen: size_t,
        result: *mut *mut passwd,
    ) -> c_int;
    pub fn getpwnam_r(
        name: *const c_char,
        pwd: *mut passwd,
        buf: *mut c_char,
        buflen: size_t,
        result: *mut *mut passwd,
    ) -> c_int;
    pub fn getgrgid_r(
        gid: crate::gid_t,
        grp: *mut crate::group,
        buf: *mut c_char,
        buflen: size_t,
        result: *mut *mut crate::group,
    ) -> c_int;
    pub fn getgrnam_r(
        name: *const c_char,
        grp: *mut crate::group,
        buf: *mut c_char,
        buflen: size_t,
        result: *mut *mut crate::group,
    ) -> c_int;

    pub fn sigwait(set: *const sigset_t, sig: *mut c_int) -> c_int;
    pub fn sigsuspend(mask: *const sigset_t) -> c_int;
    pub fn sigwaitinfo(set: *const sigset_t, info: *mut siginfo_t) -> c_int;
    pub fn sigtimedwait(
        set: *const sigset_t,
        info: *mut siginfo_t,
        timeout: *const crate::timespec,
    ) -> c_int;
    pub fn sigaltstack(ss: *const stack_t, oss: *mut stack_t) -> c_int;

    pub fn pthread_create(
        thread: *mut pthread_t,
        attr: *const pthread_attr_t,
        start_routine: extern "C" fn(*mut c_void) -> *mut c_void,
        arg: *mut c_void,
    ) -> c_int;
    pub fn pthread_once(
        once_control: *mut pthread_once_t,
        init_routine: extern "C" fn(),
    ) -> c_int;
    pub fn pthread_attr_getguardsize(
        attr: *const pthread_attr_t,
        guardsize: *mut size_t,
    ) -> c_int;
    pub fn pthread_attr_setguardsize(attr: *mut pthread_attr_t, guardsize: size_t) -> c_int;
    pub fn pthread_condattr_setclock(
        attr: *mut pthread_condattr_t,
        clock_id: clockid_t,
    ) -> c_int;
    pub fn pthread_setname_np(thread: pthread_t, name: *const c_char) -> c_int;
    pub fn pthread_getname_np(thread: pthread_t, name: *mut c_char, len: size_t) -> c_int;
    pub fn pthread_sigmask(
        how: c_int,
        set: *const sigset_t,
        oldset: *mut sigset_t,
    ) -> c_int;
    pub fn pthread_kill(thread: pthread_t, sig: c_int) -> c_int;
    pub fn pthread_atfork(
        prepare: Option<unsafe extern "C" fn()>,
        parent: Option<unsafe extern "C" fn()>,
        child: Option<unsafe extern "C" fn()>,
    ) -> c_int;

    pub fn sched_get_priority_max(policy: c_int) -> c_int;
    pub fn sched_get_priority_min(policy: c_int) -> c_int;
    pub fn sched_setscheduler(
        pid: crate::pid_t,
        policy: c_int,
        param: *const sched_param,
    ) -> c_int;
    pub fn sched_getscheduler(pid: crate::pid_t) -> c_int;

    pub fn sem_init(sem: *mut sem_t, pshared: c_int, value: c_uint) -> c_int;
    pub fn sem_destroy(sem: *mut sem_t) -> c_int;
    pub fn sem_getvalue(sem: *mut sem_t, sval: *mut c_int) -> c_int;

    pub fn backtrace(buffer: *mut *mut c_void, size: c_int) -> c_int;
    pub fn backtrace_symbols(buffer: *const *mut c_void, size: c_int) -> *mut *mut c_char;
}
