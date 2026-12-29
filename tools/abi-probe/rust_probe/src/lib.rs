#![no_std]
#![allow(non_upper_case_globals)]
#![allow(non_camel_case_types)]

use core::mem::{align_of, offset_of, size_of};

macro_rules! sz_al {
    ($name:ident, $ty:ty, $sz_sym:ident, $al_sym:ident) => {
        #[no_mangle]
        pub static $sz_sym: u64 = size_of::<$ty>() as u64;
        #[no_mangle]
        pub static $al_sym: u64 = align_of::<$ty>() as u64;
    };
}

macro_rules! off {
    ($ty:ty, $field:ident, $sym:ident) => {
        #[no_mangle]
        pub static $sym: u64 = offset_of!($ty, $field) as u64;
    };
}

macro_rules! val_u {
    ($sym:ident, $expr:expr) => {
        #[no_mangle]
        pub static $sym: u64 = ($expr) as u64;
    };
}

macro_rules! val_i {
    ($sym:ident, $expr:expr) => {
        #[no_mangle]
        pub static $sym: i64 = ($expr) as i64;
    };
}

sz_al!(c_char, libc::c_char, __abi_sz_c_char, __abi_al_c_char);
sz_al!(wchar_t, libc::wchar_t, __abi_sz_wchar_t, __abi_al_wchar_t);
sz_al!(time_t, libc::time_t, __abi_sz_time_t, __abi_al_time_t);
sz_al!(clockid_t, libc::clockid_t, __abi_sz_clockid_t, __abi_al_clockid_t);
sz_al!(clock_t, libc::clock_t, __abi_sz_clock_t, __abi_al_clock_t);
sz_al!(dev_t, libc::dev_t, __abi_sz_dev_t, __abi_al_dev_t);
sz_al!(ino_t, libc::ino_t, __abi_sz_ino_t, __abi_al_ino_t);
sz_al!(ino64_t, libc::ino64_t, __abi_sz_ino64_t, __abi_al_ino64_t);
sz_al!(mode_t, libc::mode_t, __abi_sz_mode_t, __abi_al_mode_t);
sz_al!(nlink_t, libc::nlink_t, __abi_sz_nlink_t, __abi_al_nlink_t);
sz_al!(off_t, libc::off_t, __abi_sz_off_t, __abi_al_off_t);
sz_al!(off64_t, libc::off64_t, __abi_sz_off64_t, __abi_al_off64_t);
sz_al!(pid_t, libc::pid_t, __abi_sz_pid_t, __abi_al_pid_t);
sz_al!(uid_t, libc::uid_t, __abi_sz_uid_t, __abi_al_uid_t);
sz_al!(gid_t, libc::gid_t, __abi_sz_gid_t, __abi_al_gid_t);
sz_al!(blksize_t, libc::blksize_t, __abi_sz_blksize_t, __abi_al_blksize_t);
sz_al!(blkcnt_t, libc::blkcnt_t, __abi_sz_blkcnt_t, __abi_al_blkcnt_t);
sz_al!(suseconds_t, libc::suseconds_t, __abi_sz_suseconds_t, __abi_al_suseconds_t);
sz_al!(socklen_t, libc::socklen_t, __abi_sz_socklen_t, __abi_al_socklen_t);
sz_al!(sigset_t, libc::sigset_t, __abi_sz_sigset_t, __abi_al_sigset_t);
sz_al!(fsblkcnt_t, libc::fsblkcnt_t, __abi_sz_fsblkcnt_t, __abi_al_fsblkcnt_t);
sz_al!(fsfilcnt_t, libc::fsfilcnt_t, __abi_sz_fsfilcnt_t, __abi_al_fsfilcnt_t);
sz_al!(id_t, libc::id_t, __abi_sz_id_t, __abi_al_id_t);
sz_al!(key_t, libc::key_t, __abi_sz_key_t, __abi_al_key_t);
sz_al!(sa_family_t, libc::sa_family_t, __abi_sz_sa_family_t, __abi_al_sa_family_t);
sz_al!(nfds_t, libc::nfds_t, __abi_sz_nfds_t, __abi_al_nfds_t);
sz_al!(eventfd_t, libc::eventfd_t, __abi_sz_eventfd_t, __abi_al_eventfd_t);
sz_al!(rlim_t, libc::rlim_t, __abi_sz_rlim_t, __abi_al_rlim_t);
sz_al!(speed_t, libc::speed_t, __abi_sz_speed_t, __abi_al_speed_t);
sz_al!(tcflag_t, libc::tcflag_t, __abi_sz_tcflag_t, __abi_al_tcflag_t);
sz_al!(cc_t, libc::cc_t, __abi_sz_cc_t, __abi_al_cc_t);
sz_al!(pthread_t, libc::pthread_t, __abi_sz_pthread_t, __abi_al_pthread_t);
sz_al!(pthread_key_t, libc::pthread_key_t, __abi_sz_pthread_key_t, __abi_al_pthread_key_t);
sz_al!(pthread_once_t, libc::pthread_once_t, __abi_sz_pthread_once_t, __abi_al_pthread_once_t);
sz_al!(pthread_condattr_t, libc::pthread_condattr_t, __abi_sz_pthread_condattr_t, __abi_al_pthread_condattr_t);
sz_al!(pthread_rwlockattr_t, libc::pthread_rwlockattr_t, __abi_sz_pthread_rwlockattr_t, __abi_al_pthread_rwlockattr_t);
sz_al!(pthread_attr_t, libc::pthread_attr_t, __abi_sz_pthread_attr_t, __abi_al_pthread_attr_t);
sz_al!(pthread_mutex_t, libc::pthread_mutex_t, __abi_sz_pthread_mutex_t, __abi_al_pthread_mutex_t);
sz_al!(pthread_mutexattr_t, libc::pthread_mutexattr_t, __abi_sz_pthread_mutexattr_t, __abi_al_pthread_mutexattr_t);
sz_al!(pthread_cond_t, libc::pthread_cond_t, __abi_sz_pthread_cond_t, __abi_al_pthread_cond_t);
sz_al!(pthread_rwlock_t, libc::pthread_rwlock_t, __abi_sz_pthread_rwlock_t, __abi_al_pthread_rwlock_t);
sz_al!(sem_t, libc::sem_t, __abi_sz_sem_t, __abi_al_sem_t);
sz_al!(sigaction, libc::sigaction, __abi_sz_sigaction, __abi_al_sigaction);
sz_al!(siginfo_t, libc::siginfo_t, __abi_sz_siginfo_t, __abi_al_siginfo_t);
sz_al!(stack_t, libc::stack_t, __abi_sz_stack_t, __abi_al_stack_t);
sz_al!(stat, libc::stat, __abi_sz_stat, __abi_al_stat);
sz_al!(stat64, libc::stat64, __abi_sz_stat64, __abi_al_stat64);
sz_al!(dirent, libc::dirent, __abi_sz_dirent, __abi_al_dirent);
sz_al!(dirent64, libc::dirent64, __abi_sz_dirent64, __abi_al_dirent64);
sz_al!(pollfd, libc::pollfd, __abi_sz_pollfd, __abi_al_pollfd);
sz_al!(termios, libc::termios, __abi_sz_termios, __abi_al_termios);
sz_al!(timespec, libc::timespec, __abi_sz_timespec, __abi_al_timespec);
sz_al!(timeval, libc::timeval, __abi_sz_timeval, __abi_al_timeval);
sz_al!(sockaddr, libc::sockaddr, __abi_sz_sockaddr, __abi_al_sockaddr);
sz_al!(in_addr, libc::in_addr, __abi_sz_in_addr, __abi_al_in_addr);
sz_al!(in6_addr, libc::in6_addr, __abi_sz_in6_addr, __abi_al_in6_addr);
sz_al!(sockaddr_in, libc::sockaddr_in, __abi_sz_sockaddr_in, __abi_al_sockaddr_in);
sz_al!(sockaddr_in6, libc::sockaddr_in6, __abi_sz_sockaddr_in6, __abi_al_sockaddr_in6);
sz_al!(sockaddr_un, libc::sockaddr_un, __abi_sz_sockaddr_un, __abi_al_sockaddr_un);
sz_al!(sockaddr_storage, libc::sockaddr_storage, __abi_sz_sockaddr_storage, __abi_al_sockaddr_storage);
sz_al!(sockaddr_dl, libc::sockaddr_dl, __abi_sz_sockaddr_dl, __abi_al_sockaddr_dl);
sz_al!(sockaddr_ll, libc::sockaddr_ll, __abi_sz_sockaddr_ll, __abi_al_sockaddr_ll);
sz_al!(addrinfo, libc::addrinfo, __abi_sz_addrinfo, __abi_al_addrinfo);
sz_al!(msghdr, libc::msghdr, __abi_sz_msghdr, __abi_al_msghdr);
sz_al!(cmsghdr, libc::cmsghdr, __abi_sz_cmsghdr, __abi_al_cmsghdr);
sz_al!(iovec, libc::iovec, __abi_sz_iovec, __abi_al_iovec);
sz_al!(linger, libc::linger, __abi_sz_linger, __abi_al_linger);
sz_al!(ip_mreq, libc::ip_mreq, __abi_sz_ip_mreq, __abi_al_ip_mreq);
sz_al!(ipv6_mreq, libc::ipv6_mreq, __abi_sz_ipv6_mreq, __abi_al_ipv6_mreq);
sz_al!(ifaddrs, libc::ifaddrs, __abi_sz_ifaddrs, __abi_al_ifaddrs);
sz_al!(utsname, libc::utsname, __abi_sz_utsname, __abi_al_utsname);
sz_al!(statvfs, libc::statvfs, __abi_sz_statvfs, __abi_al_statvfs);
sz_al!(Dl_info, libc::Dl_info, __abi_sz_Dl_info, __abi_al_Dl_info);
sz_al!(fd_set, libc::fd_set, __abi_sz_fd_set, __abi_al_fd_set);
sz_al!(passwd, libc::passwd, __abi_sz_passwd, __abi_al_passwd);
sz_al!(group, libc::group, __abi_sz_group, __abi_al_group);
sz_al!(tm, libc::tm, __abi_sz_tm, __abi_al_tm);
sz_al!(lconv, libc::lconv, __abi_sz_lconv, __abi_al_lconv);
sz_al!(rlimit, libc::rlimit, __abi_sz_rlimit, __abi_al_rlimit);
sz_al!(rusage, libc::rusage, __abi_sz_rusage, __abi_al_rusage);
sz_al!(sched_param, libc::sched_param, __abi_sz_sched_param, __abi_al_sched_param);
sz_al!(flock, libc::flock, __abi_sz_flock, __abi_al_flock);
sz_al!(posix_spawnattr_t, libc::posix_spawnattr_t, __abi_sz_posix_spawnattr_t, __abi_al_posix_spawnattr_t);
sz_al!(posix_spawn_file_actions_t, libc::posix_spawn_file_actions_t, __abi_sz_posix_spawn_file_actions_t, __abi_al_posix_spawn_file_actions_t);

off!(libc::stat, st_dev, __abi_off_stat_st_dev);
off!(libc::stat, st_ino, __abi_off_stat_st_ino);
off!(libc::stat, st_mode, __abi_off_stat_st_mode);
off!(libc::stat, st_nlink, __abi_off_stat_st_nlink);
off!(libc::stat, st_uid, __abi_off_stat_st_uid);
off!(libc::stat, st_gid, __abi_off_stat_st_gid);
off!(libc::stat, st_rdev, __abi_off_stat_st_rdev);
off!(libc::stat, st_size, __abi_off_stat_st_size);
off!(libc::stat, st_atime, __abi_off_stat_st_atime);
off!(libc::stat, st_mtime, __abi_off_stat_st_mtime);
off!(libc::stat, st_ctime, __abi_off_stat_st_ctime);
off!(libc::stat, st_blksize, __abi_off_stat_st_blksize);
off!(libc::stat, st_blocks, __abi_off_stat_st_blocks);

off!(libc::dirent, d_name, __abi_off_dirent_d_name);
off!(libc::dirent, d_type, __abi_off_dirent_d_type);
off!(libc::dirent, d_shortname, __abi_off_dirent_d_shortname);
off!(libc::dirent, d_resv, __abi_off_dirent_d_resv);

off!(libc::sockaddr, sa_len, __abi_off_sockaddr_sa_len);
off!(libc::sockaddr, sa_family, __abi_off_sockaddr_sa_family);
off!(libc::sockaddr, sa_data, __abi_off_sockaddr_sa_data);

off!(libc::sockaddr_in, sin_len, __abi_off_sockaddr_in_sin_len);
off!(libc::sockaddr_in, sin_family, __abi_off_sockaddr_in_sin_family);
off!(libc::sockaddr_in, sin_port, __abi_off_sockaddr_in_sin_port);
off!(libc::sockaddr_in, sin_addr, __abi_off_sockaddr_in_sin_addr);
off!(libc::sockaddr_in, sin_zero, __abi_off_sockaddr_in_sin_zero);

off!(libc::sockaddr_in6, sin6_len, __abi_off_sockaddr_in6_sin6_len);
off!(libc::sockaddr_in6, sin6_family, __abi_off_sockaddr_in6_sin6_family);
off!(libc::sockaddr_in6, sin6_port, __abi_off_sockaddr_in6_sin6_port);
off!(libc::sockaddr_in6, sin6_flowinfo, __abi_off_sockaddr_in6_sin6_flowinfo);
off!(libc::sockaddr_in6, sin6_addr, __abi_off_sockaddr_in6_sin6_addr);
off!(libc::sockaddr_in6, sin6_scope_id, __abi_off_sockaddr_in6_sin6_scope_id);

off!(libc::sockaddr_un, sun_len, __abi_off_sockaddr_un_sun_len);
off!(libc::sockaddr_un, sun_family, __abi_off_sockaddr_un_sun_family);
off!(libc::sockaddr_un, sun_path, __abi_off_sockaddr_un_sun_path);

off!(libc::sockaddr_storage, ss_len, __abi_off_sockaddr_storage_ss_len);
off!(libc::sockaddr_storage, ss_family, __abi_off_sockaddr_storage_ss_family);

off!(libc::addrinfo, ai_flags, __abi_off_addrinfo_ai_flags);
off!(libc::addrinfo, ai_family, __abi_off_addrinfo_ai_family);
off!(libc::addrinfo, ai_socktype, __abi_off_addrinfo_ai_socktype);
off!(libc::addrinfo, ai_protocol, __abi_off_addrinfo_ai_protocol);
off!(libc::addrinfo, ai_addrlen, __abi_off_addrinfo_ai_addrlen);
off!(libc::addrinfo, ai_addr, __abi_off_addrinfo_ai_addr);
off!(libc::addrinfo, ai_canonname, __abi_off_addrinfo_ai_canonname);
off!(libc::addrinfo, ai_next, __abi_off_addrinfo_ai_next);

off!(libc::msghdr, msg_name, __abi_off_msghdr_msg_name);
off!(libc::msghdr, msg_namelen, __abi_off_msghdr_msg_namelen);
off!(libc::msghdr, msg_iov, __abi_off_msghdr_msg_iov);
off!(libc::msghdr, msg_iovlen, __abi_off_msghdr_msg_iovlen);
off!(libc::msghdr, msg_control, __abi_off_msghdr_msg_control);
off!(libc::msghdr, msg_controllen, __abi_off_msghdr_msg_controllen);
off!(libc::msghdr, msg_flags, __abi_off_msghdr_msg_flags);

off!(libc::cmsghdr, cmsg_len, __abi_off_cmsghdr_cmsg_len);
off!(libc::cmsghdr, cmsg_level, __abi_off_cmsghdr_cmsg_level);
off!(libc::cmsghdr, cmsg_type, __abi_off_cmsghdr_cmsg_type);

off!(libc::pollfd, fd, __abi_off_pollfd_fd);
off!(libc::pollfd, events, __abi_off_pollfd_events);
off!(libc::pollfd, revents, __abi_off_pollfd_revents);

off!(libc::termios, c_iflag, __abi_off_termios_c_iflag);
off!(libc::termios, c_oflag, __abi_off_termios_c_oflag);
off!(libc::termios, c_cflag, __abi_off_termios_c_cflag);
off!(libc::termios, c_lflag, __abi_off_termios_c_lflag);
off!(libc::termios, c_line, __abi_off_termios_c_line);
off!(libc::termios, c_cc, __abi_off_termios_c_cc);

off!(libc::utsname, sysname, __abi_off_utsname_sysname);
off!(libc::utsname, nodename, __abi_off_utsname_nodename);
off!(libc::utsname, release, __abi_off_utsname_release);
off!(libc::utsname, version, __abi_off_utsname_version);
off!(libc::utsname, machine, __abi_off_utsname_machine);

off!(libc::statvfs, f_bsize, __abi_off_statvfs_f_bsize);
off!(libc::statvfs, f_frsize, __abi_off_statvfs_f_frsize);
off!(libc::statvfs, f_blocks, __abi_off_statvfs_f_blocks);
off!(libc::statvfs, f_bfree, __abi_off_statvfs_f_bfree);
off!(libc::statvfs, f_bavail, __abi_off_statvfs_f_bavail);
off!(libc::statvfs, f_files, __abi_off_statvfs_f_files);
off!(libc::statvfs, f_ffree, __abi_off_statvfs_f_ffree);
off!(libc::statvfs, f_favail, __abi_off_statvfs_f_favail);
off!(libc::statvfs, f_fsid, __abi_off_statvfs_f_fsid);
off!(libc::statvfs, f_flag, __abi_off_statvfs_f_flag);
off!(libc::statvfs, f_namemax, __abi_off_statvfs_f_namemax);

off!(libc::Dl_info, dli_fname, __abi_off_Dl_info_dli_fname);
off!(libc::Dl_info, dli_fbase, __abi_off_Dl_info_dli_fbase);
off!(libc::Dl_info, dli_sname, __abi_off_Dl_info_dli_sname);
off!(libc::Dl_info, dli_saddr, __abi_off_Dl_info_dli_saddr);

off!(libc::sigaction, sa_mask, __abi_off_sigaction_sa_mask);
off!(libc::sigaction, sa_flags, __abi_off_sigaction_sa_flags);
off!(libc::sigaction, sa_restorer, __abi_off_sigaction_sa_restorer);

off!(libc::siginfo_t, si_signo, __abi_off_siginfo_t_si_signo);
off!(libc::siginfo_t, si_errno, __abi_off_siginfo_t_si_errno);
off!(libc::siginfo_t, si_code, __abi_off_siginfo_t_si_code);
off!(libc::siginfo_t, si_value, __abi_off_siginfo_t_si_value);

off!(libc::passwd, pw_name, __abi_off_passwd_pw_name);
off!(libc::passwd, pw_passwd, __abi_off_passwd_pw_passwd);
off!(libc::passwd, pw_uid, __abi_off_passwd_pw_uid);
off!(libc::passwd, pw_gid, __abi_off_passwd_pw_gid);
off!(libc::passwd, pw_gecos, __abi_off_passwd_pw_gecos);
off!(libc::passwd, pw_dir, __abi_off_passwd_pw_dir);
off!(libc::passwd, pw_shell, __abi_off_passwd_pw_shell);

off!(libc::ifaddrs, ifa_next, __abi_off_ifaddrs_ifa_next);
off!(libc::ifaddrs, ifa_name, __abi_off_ifaddrs_ifa_name);
off!(libc::ifaddrs, ifa_flags, __abi_off_ifaddrs_ifa_flags);
off!(libc::ifaddrs, ifa_addr, __abi_off_ifaddrs_ifa_addr);
off!(libc::ifaddrs, ifa_netmask, __abi_off_ifaddrs_ifa_netmask);
off!(libc::ifaddrs, ifa_dstaddr, __abi_off_ifaddrs_ifa_dstaddr);
off!(libc::ifaddrs, ifa_data, __abi_off_ifaddrs_ifa_data);
off!(libc::sockaddr_dl, sdl_len, __abi_off_sockaddr_dl_sdl_len);
off!(libc::sockaddr_dl, sdl_family, __abi_off_sockaddr_dl_sdl_family);
off!(libc::sockaddr_dl, sdl_index, __abi_off_sockaddr_dl_sdl_index);
off!(libc::sockaddr_dl, sdl_nlen, __abi_off_sockaddr_dl_sdl_nlen);
off!(libc::sockaddr_dl, sdl_alen, __abi_off_sockaddr_dl_sdl_alen);
off!(libc::sockaddr_dl, sdl_data, __abi_off_sockaddr_dl_sdl_data);
off!(libc::sockaddr_dl, sdl_rcf, __abi_off_sockaddr_dl_sdl_rcf);
off!(libc::sockaddr_dl, sdl_route, __abi_off_sockaddr_dl_sdl_route);
off!(libc::sockaddr_ll, sll_len, __abi_off_sockaddr_ll_sll_len);
off!(libc::sockaddr_ll, sll_family, __abi_off_sockaddr_ll_sll_family);
off!(libc::sockaddr_ll, sll_protocol, __abi_off_sockaddr_ll_sll_protocol);
off!(libc::sockaddr_ll, sll_ifindex, __abi_off_sockaddr_ll_sll_ifindex);
off!(libc::sockaddr_ll, sll_hatype, __abi_off_sockaddr_ll_sll_hatype);
off!(libc::sockaddr_ll, sll_pkttype, __abi_off_sockaddr_ll_sll_pkttype);
off!(libc::sockaddr_ll, sll_halen, __abi_off_sockaddr_ll_sll_halen);
off!(libc::sockaddr_ll, sll_addr, __abi_off_sockaddr_ll_sll_addr);

off!(libc::rusage, ru_utime, __abi_off_rusage_ru_utime);
off!(libc::rusage, ru_stime, __abi_off_rusage_ru_stime);
off!(libc::rusage, ru_maxrss, __abi_off_rusage_ru_maxrss);
off!(libc::rusage, ru_nivcsw, __abi_off_rusage_ru_nivcsw);

off!(libc::flock, l_type, __abi_off_flock_l_type);
off!(libc::flock, l_whence, __abi_off_flock_l_whence);
off!(libc::flock, l_start, __abi_off_flock_l_start);
off!(libc::flock, l_len, __abi_off_flock_l_len);
off!(libc::flock, l_pid, __abi_off_flock_l_pid);

val_i!(__abi_sval_EDGE_ZERO, 0i64);
val_i!(__abi_sval_EDGE_NEG_ONE, -1i64);
val_u!(__abi_val_EDGE_0x20000000, 0x20000000u64);
val_u!(__abi_val_EDGE_0x40000000, 0x40000000u64);
val_u!(__abi_val_EDGE_BIT31, 1u64 << 31);
val_u!(__abi_val_EDGE_U64_MAX, u64::MAX);
val_i!(__abi_sval_C_CHAR_SIGNED, if libc::c_char::MIN < 0 { 1 } else { 0 });

val_i!(__abi_sval_EPERM, libc::EPERM);
val_i!(__abi_sval_ENOENT, libc::ENOENT);
val_i!(__abi_sval_ESRCH, libc::ESRCH);
val_i!(__abi_sval_EINTR, libc::EINTR);
val_i!(__abi_sval_EIO, libc::EIO);
val_i!(__abi_sval_ENXIO, libc::ENXIO);
val_i!(__abi_sval_E2BIG, libc::E2BIG);
val_i!(__abi_sval_ENOEXEC, libc::ENOEXEC);
val_i!(__abi_sval_EBADF, libc::EBADF);
val_i!(__abi_sval_ECHILD, libc::ECHILD);
val_i!(__abi_sval_EAGAIN, libc::EAGAIN);
val_i!(__abi_sval_ENOMEM, libc::ENOMEM);
val_i!(__abi_sval_EACCES, libc::EACCES);
val_i!(__abi_sval_EFAULT, libc::EFAULT);
val_i!(__abi_sval_ENOTEMPTY, libc::ENOTEMPTY);
val_i!(__abi_sval_EBUSY, libc::EBUSY);
val_i!(__abi_sval_EEXIST, libc::EEXIST);
val_i!(__abi_sval_EXDEV, libc::EXDEV);
val_i!(__abi_sval_ENODEV, libc::ENODEV);
val_i!(__abi_sval_ENOTDIR, libc::ENOTDIR);
val_i!(__abi_sval_EISDIR, libc::EISDIR);
val_i!(__abi_sval_EINVAL, libc::EINVAL);
val_i!(__abi_sval_ENFILE, libc::ENFILE);
val_i!(__abi_sval_EMFILE, libc::EMFILE);
val_i!(__abi_sval_ENOTTY, libc::ENOTTY);
val_i!(__abi_sval_ENAMETOOLONG, libc::ENAMETOOLONG);
val_i!(__abi_sval_EFBIG, libc::EFBIG);
val_i!(__abi_sval_ENOSPC, libc::ENOSPC);
val_i!(__abi_sval_ESPIPE, libc::ESPIPE);
val_i!(__abi_sval_EROFS, libc::EROFS);
val_i!(__abi_sval_EMLINK, libc::EMLINK);
val_i!(__abi_sval_EPIPE, libc::EPIPE);
val_i!(__abi_sval_EDEADLK, libc::EDEADLK);
val_i!(__abi_sval_ENOLCK, libc::ENOLCK);
val_i!(__abi_sval_ENOTSUP, libc::ENOTSUP);
val_i!(__abi_sval_EMSGSIZE, libc::EMSGSIZE);
val_i!(__abi_sval_EDOM, libc::EDOM);
val_i!(__abi_sval_ERANGE, libc::ERANGE);
val_i!(__abi_sval_EDESTADDRREQ, libc::EDESTADDRREQ);
val_i!(__abi_sval_EPROTOTYPE, libc::EPROTOTYPE);
val_i!(__abi_sval_ENOPROTOOPT, libc::ENOPROTOOPT);
val_i!(__abi_sval_EPROTONOSUPPORT, libc::EPROTONOSUPPORT);
val_i!(__abi_sval_ESOCKTNOSUPPORT, libc::ESOCKTNOSUPPORT);
val_i!(__abi_sval_EOPNOTSUPP, libc::EOPNOTSUPP);
val_i!(__abi_sval_EPFNOSUPPORT, libc::EPFNOSUPPORT);
val_i!(__abi_sval_EAFNOSUPPORT, libc::EAFNOSUPPORT);
val_i!(__abi_sval_EADDRINUSE, libc::EADDRINUSE);
val_i!(__abi_sval_EADDRNOTAVAIL, libc::EADDRNOTAVAIL);
val_i!(__abi_sval_ENOTSOCK, libc::ENOTSOCK);
val_i!(__abi_sval_ENETUNREACH, libc::ENETUNREACH);
val_i!(__abi_sval_ENETRESET, libc::ENETRESET);
val_i!(__abi_sval_ECONNABORTED, libc::ECONNABORTED);
val_i!(__abi_sval_ECONNRESET, libc::ECONNRESET);
val_i!(__abi_sval_ENOBUFS, libc::ENOBUFS);
val_i!(__abi_sval_EISCONN, libc::EISCONN);
val_i!(__abi_sval_ENOTCONN, libc::ENOTCONN);
val_i!(__abi_sval_ESHUTDOWN, libc::ESHUTDOWN);
val_i!(__abi_sval_ETOOMANYREFS, libc::ETOOMANYREFS);
val_i!(__abi_sval_ETIMEDOUT, libc::ETIMEDOUT);
val_i!(__abi_sval_ECONNREFUSED, libc::ECONNREFUSED);
val_i!(__abi_sval_ENETDOWN, libc::ENETDOWN);
val_i!(__abi_sval_ETXTBSY, libc::ETXTBSY);
val_i!(__abi_sval_ELOOP, libc::ELOOP);
val_i!(__abi_sval_EHOSTUNREACH, libc::EHOSTUNREACH);
val_i!(__abi_sval_ENOTBLK, libc::ENOTBLK);
val_i!(__abi_sval_EHOSTDOWN, libc::EHOSTDOWN);
val_i!(__abi_sval_EINPROGRESS, libc::EINPROGRESS);
val_i!(__abi_sval_EALREADY, libc::EALREADY);
val_i!(__abi_sval_ENOSYS, libc::ENOSYS);
val_i!(__abi_sval_ECANCELED, libc::ECANCELED);
val_i!(__abi_sval_EOVERFLOW, libc::EOVERFLOW);
val_i!(__abi_sval_EWOULDBLOCK, libc::EWOULDBLOCK);
val_i!(__abi_sval_EILSEQ, libc::EILSEQ);
val_i!(__abi_sval_ERROR_THREAD_WAIT_TIMEOUT, libc::ERROR_THREAD_WAIT_TIMEOUT);

val_i!(__abi_sval_SIGHUP, libc::SIGHUP);
val_i!(__abi_sval_SIGINT, libc::SIGINT);
val_i!(__abi_sval_SIGQUIT, libc::SIGQUIT);
val_i!(__abi_sval_SIGILL, libc::SIGILL);
val_i!(__abi_sval_SIGTRAP, libc::SIGTRAP);
val_i!(__abi_sval_SIGABRT, libc::SIGABRT);
val_i!(__abi_sval_SIGFPE, libc::SIGFPE);
val_i!(__abi_sval_SIGKILL, libc::SIGKILL);
val_i!(__abi_sval_SIGBUS, libc::SIGBUS);
val_i!(__abi_sval_SIGSEGV, libc::SIGSEGV);
val_i!(__abi_sval_SIGPIPE, libc::SIGPIPE);
val_i!(__abi_sval_SIGALRM, libc::SIGALRM);
val_i!(__abi_sval_SIGTERM, libc::SIGTERM);
val_i!(__abi_sval_SIGSTOP, libc::SIGSTOP);
val_i!(__abi_sval_SIGTSTP, libc::SIGTSTP);
val_i!(__abi_sval_SIGCONT, libc::SIGCONT);
val_i!(__abi_sval_SIGCHLD, libc::SIGCHLD);
val_i!(__abi_sval_SIGTTIN, libc::SIGTTIN);
val_i!(__abi_sval_SIGTTOU, libc::SIGTTOU);
val_i!(__abi_sval_SIGIO, libc::SIGIO);
val_i!(__abi_sval_SIGXCPU, libc::SIGXCPU);
val_i!(__abi_sval_SIGXFSZ, libc::SIGXFSZ);
val_i!(__abi_sval_SIGVTALRM, libc::SIGVTALRM);
val_i!(__abi_sval_SIGPROF, libc::SIGPROF);
val_i!(__abi_sval_SIGWINCH, libc::SIGWINCH);
val_i!(__abi_sval_SIGUSR1, libc::SIGUSR1);
val_i!(__abi_sval_SIGUSR2, libc::SIGUSR2);
val_i!(__abi_sval_SIGSYS, libc::SIGSYS);
val_i!(__abi_sval_SIGURG, libc::SIGURG);
val_i!(__abi_sval_SIGRTMIN, libc::SIGRTMIN);
val_i!(__abi_sval_SIGRTMAX, libc::SIGRTMAX);
val_u!(__abi_val_SIGSTKSZ, libc::SIGSTKSZ);
val_i!(__abi_sval_SIG_BLOCK, libc::SIG_BLOCK);
val_i!(__abi_sval_SIG_UNBLOCK, libc::SIG_UNBLOCK);
val_i!(__abi_sval_SIG_SETMASK, libc::SIG_SETMASK);
val_i!(__abi_sval_SA_NOCLDSTOP, libc::SA_NOCLDSTOP);
val_i!(__abi_sval_SA_SIGINFO, libc::SA_SIGINFO);
val_i!(__abi_sval_SA_ONSTACK, libc::SA_ONSTACK);
val_i!(__abi_sval_SA_NOCLDWAIT, libc::SA_NOCLDWAIT);
val_i!(__abi_sval_SA_RESTART, libc::SA_RESTART);
val_i!(__abi_sval_SA_INTERRUPT, libc::SA_INTERRUPT);
val_i!(__abi_sval_SA_NOMASK, libc::SA_NOMASK);
val_i!(__abi_sval_SA_ONESHOT, libc::SA_ONESHOT);

val_i!(__abi_sval_WNOHANG, libc::WNOHANG);
val_i!(__abi_sval_WUNTRACED, libc::WUNTRACED);
val_i!(__abi_sval_WCONTINUED, libc::WCONTINUED);
val_i!(__abi_sval_WIFEXITED_0x2a, libc::WIFEXITED(0x2a) as i64);
val_i!(__abi_sval_WEXITSTATUS_0x2a, libc::WEXITSTATUS(0x2a));
val_i!(__abi_sval_WIFSIGNALED_0x0900, libc::WIFSIGNALED(0x0900) as i64);
val_i!(__abi_sval_WTERMSIG_0x0900, libc::WTERMSIG(0x0900));
val_i!(__abi_sval_WIFSTOPPED_0x110000, libc::WIFSTOPPED(0x110000) as i64);
val_i!(__abi_sval_WSTOPSIG_0x110000, libc::WSTOPSIG(0x110000));

val_u!(__abi_val_LW_OPTION_NOT_WAIT, libc::LW_OPTION_NOT_WAIT);
val_u!(__abi_val_LW_OPTION_WAIT_INFINITE, libc::LW_OPTION_WAIT_INFINITE);
val_i!(__abi_sval_LW_OPTION_VUTEX_NOT_EQU, libc::LW_OPTION_VUTEX_NOT_EQU);
val_i!(__abi_sval_LW_OPTION_VUTEX_SIGNAL_INTER, libc::LW_OPTION_VUTEX_SIGNAL_INTER);
val_i!(__abi_sval_LW_OPTION_VUTEX_FLAG_WAKEALL, libc::LW_OPTION_VUTEX_FLAG_WAKEALL);
val_i!(__abi_sval_LW_OPTION_VUTEX_FLAG_DONTSET, libc::LW_OPTION_VUTEX_FLAG_DONTSET);
val_i!(__abi_sval_LW_OPTION_VUTEX_FLAG_DEEPWAKE, libc::LW_OPTION_VUTEX_FLAG_DEEPWAKE);
val_i!(__abi_sval_LW_VPROC_EXIT_NORMAL, libc::LW_VPROC_EXIT_NORMAL);
val_i!(__abi_sval_LW_VPROC_EXIT_FORCE, libc::LW_VPROC_EXIT_FORCE);

val_i!(__abi_sval_SCHED_OTHER, libc::SCHED_OTHER);
val_i!(__abi_sval_SCHED_RR, libc::SCHED_RR);
val_i!(__abi_sval_SCHED_FIFO, libc::SCHED_FIFO);
val_i!(__abi_sval_PRIO_MIN, libc::PRIO_MIN);
val_i!(__abi_sval_PRIO_MAX, libc::PRIO_MAX);

val_i!(__abi_sval_O_RDONLY, libc::O_RDONLY);
val_i!(__abi_sval_O_WRONLY, libc::O_WRONLY);
val_i!(__abi_sval_O_RDWR, libc::O_RDWR);
val_i!(__abi_sval_O_APPEND, libc::O_APPEND);
val_i!(__abi_sval_O_CREAT, libc::O_CREAT);
val_i!(__abi_sval_O_TRUNC, libc::O_TRUNC);
val_i!(__abi_sval_O_EXCL, libc::O_EXCL);
val_i!(__abi_sval_O_NONBLOCK, libc::O_NONBLOCK);
val_i!(__abi_sval_O_CLOEXEC, libc::O_CLOEXEC);
val_i!(__abi_sval_O_DIRECTORY, libc::O_DIRECTORY);
val_i!(__abi_sval_O_NOFOLLOW, libc::O_NOFOLLOW);
val_i!(__abi_sval_F_DUPFD_CLOEXEC, libc::F_DUPFD_CLOEXEC);
val_i!(__abi_sval_F_GETFD, libc::F_GETFD);
val_i!(__abi_sval_F_SETFD, libc::F_SETFD);
val_i!(__abi_sval_F_GETFL, libc::F_GETFL);
val_i!(__abi_sval_F_SETFL, libc::F_SETFL);

val_i!(__abi_sval_AF_UNSPEC, libc::AF_UNSPEC);
val_i!(__abi_sval_AF_UNIX, libc::AF_UNIX);
val_i!(__abi_sval_AF_INET, libc::AF_INET);
val_i!(__abi_sval_AF_INET6, libc::AF_INET6);
val_i!(__abi_sval_SOCK_STREAM, libc::SOCK_STREAM);
val_i!(__abi_sval_SOCK_DGRAM, libc::SOCK_DGRAM);
val_i!(__abi_sval_SOCK_RAW, libc::SOCK_RAW);
val_i!(__abi_sval_SOCK_CLOEXEC, libc::SOCK_CLOEXEC);
val_i!(__abi_sval_SOCK_NONBLOCK, libc::SOCK_NONBLOCK);
val_i!(__abi_sval_SOL_SOCKET, libc::SOL_SOCKET);
val_i!(__abi_sval_SO_REUSEADDR, libc::SO_REUSEADDR);
val_i!(__abi_sval_SO_REUSEPORT, libc::SO_REUSEPORT);
val_i!(__abi_sval_SO_KEEPALIVE, libc::SO_KEEPALIVE);
val_i!(__abi_sval_SO_BROADCAST, libc::SO_BROADCAST);
val_i!(__abi_sval_SO_LINGER, libc::SO_LINGER);
val_i!(__abi_sval_SO_ERROR, libc::SO_ERROR);
val_i!(__abi_sval_SO_TYPE, libc::SO_TYPE);
val_i!(__abi_sval_SO_RCVBUF, libc::SO_RCVBUF);
val_i!(__abi_sval_SO_SNDBUF, libc::SO_SNDBUF);
val_i!(__abi_sval_SO_RCVTIMEO, libc::SO_RCVTIMEO);
val_i!(__abi_sval_SO_SNDTIMEO, libc::SO_SNDTIMEO);
val_i!(__abi_sval_TCP_NODELAY, libc::TCP_NODELAY);
val_i!(__abi_sval_MSG_PEEK, libc::MSG_PEEK);
val_i!(__abi_sval_MSG_DONTWAIT, libc::MSG_DONTWAIT);
val_i!(__abi_sval_MSG_NOSIGNAL, libc::MSG_NOSIGNAL);
val_i!(__abi_sval_SHUT_RD, libc::SHUT_RD);
val_i!(__abi_sval_SHUT_WR, libc::SHUT_WR);
val_i!(__abi_sval_SHUT_RDWR, libc::SHUT_RDWR);
val_i!(__abi_sval_SOMAXCONN, libc::SOMAXCONN);
val_u!(__abi_val_CMSG_SPACE_4, unsafe { libc::CMSG_SPACE(4) });
val_u!(__abi_val_CMSG_LEN_4, unsafe { libc::CMSG_LEN(4) });

val_i!(__abi_sval_POLLIN, libc::POLLIN);
val_i!(__abi_sval_POLLOUT, libc::POLLOUT);
val_i!(__abi_sval_POLLERR, libc::POLLERR);
val_i!(__abi_sval_POLLHUP, libc::POLLHUP);
val_i!(__abi_sval_POLLNVAL, libc::POLLNVAL);
val_i!(__abi_sval_EFD_SEMAPHORE, libc::EFD_SEMAPHORE);
val_i!(__abi_sval_EFD_NONBLOCK, libc::EFD_NONBLOCK);
val_i!(__abi_sval_EFD_CLOEXEC, libc::EFD_CLOEXEC);
val_u!(__abi_val_GRND_NONBLOCK, libc::GRND_NONBLOCK);
val_u!(__abi_val_GRND_RANDOM, libc::GRND_RANDOM);
val_u!(__abi_val_EPOLLET, 1u32 << 31);

val_i!(__abi_sval_PROT_READ, libc::PROT_READ);
val_i!(__abi_sval_PROT_WRITE, libc::PROT_WRITE);
val_i!(__abi_sval_PROT_EXEC, libc::PROT_EXEC);
val_i!(__abi_sval_MAP_SHARED, libc::MAP_SHARED);
val_i!(__abi_sval_MAP_PRIVATE, libc::MAP_PRIVATE);
val_i!(__abi_sval_MAP_FIXED, libc::MAP_FIXED);
val_i!(__abi_sval_MAP_ANONYMOUS, libc::MAP_ANONYMOUS);
val_i!(__abi_sval_MAP_NORESERVE, libc::MAP_NORESERVE);
val_i!(__abi_sval_MS_ASYNC, libc::MS_ASYNC);
val_i!(__abi_sval_MS_SYNC, libc::MS_SYNC);
val_i!(__abi_sval_MS_INVALIDATE, libc::MS_INVALIDATE);
val_i!(__abi_sval_POSIX_MADV_NORMAL, libc::POSIX_MADV_NORMAL);
val_i!(__abi_sval_POSIX_MADV_RANDOM, libc::POSIX_MADV_RANDOM);
val_i!(__abi_sval_POSIX_MADV_SEQUENTIAL, libc::POSIX_MADV_SEQUENTIAL);
val_i!(__abi_sval_POSIX_MADV_WILLNEED, libc::POSIX_MADV_WILLNEED);
val_i!(__abi_sval_POSIX_MADV_DONTNEED, libc::POSIX_MADV_DONTNEED);

val_i!(__abi_sval_RTLD_LAZY, libc::RTLD_LAZY);
val_i!(__abi_sval_RTLD_NOW, libc::RTLD_NOW);
val_i!(__abi_sval_RTLD_GLOBAL, libc::RTLD_GLOBAL);
val_i!(__abi_sval_RTLD_LOCAL, libc::RTLD_LOCAL);
val_i!(__abi_sval_PTHREAD_CREATE_DETACHED, libc::PTHREAD_CREATE_DETACHED);
val_i!(__abi_sval_PTHREAD_CREATE_JOINABLE, libc::PTHREAD_CREATE_JOINABLE);
val_i!(__abi_sval_PTHREAD_MUTEX_NORMAL, libc::PTHREAD_MUTEX_NORMAL);
val_i!(__abi_sval_PTHREAD_MUTEX_ERRORCHECK, libc::PTHREAD_MUTEX_ERRORCHECK);
val_i!(__abi_sval_PTHREAD_MUTEX_RECURSIVE, libc::PTHREAD_MUTEX_RECURSIVE);
val_u!(__abi_val_PTHREAD_STACK_MIN, libc::PTHREAD_STACK_MIN);
val_i!(__abi_sval_POSIX_SPAWN_RESETIDS, libc::POSIX_SPAWN_RESETIDS);
val_i!(__abi_sval_POSIX_SPAWN_SETPGROUP, libc::POSIX_SPAWN_SETPGROUP);
val_i!(__abi_sval_POSIX_SPAWN_SETSIGDEF, libc::POSIX_SPAWN_SETSIGDEF);
val_i!(__abi_sval_POSIX_SPAWN_SETSIGMASK, libc::POSIX_SPAWN_SETSIGMASK);
val_i!(__abi_sval_CLOCK_REALTIME, libc::CLOCK_REALTIME);
val_i!(__abi_sval_CLOCK_MONOTONIC, libc::CLOCK_MONOTONIC);
val_i!(__abi_sval__SC_CLK_TCK, libc::_SC_CLK_TCK);
val_i!(__abi_sval__SC_PAGESIZE, libc::_SC_PAGESIZE);
val_i!(__abi_sval__SC_NPROCESSORS_ONLN, libc::_SC_NPROCESSORS_ONLN);
val_u!(__abi_val_FIONREAD, libc::FIONREAD);
val_u!(__abi_val_FIONBIO, libc::FIONBIO);
val_u!(__abi_val_TIOCGWINSZ, libc::TIOCGWINSZ);
val_u!(__abi_val_TIOCSWINSZ, libc::TIOCSWINSZ);
val_i!(__abi_sval_FNM_NOMATCH, libc::FNM_NOMATCH);
val_i!(__abi_sval_FNM_PATHNAME, libc::FNM_PATHNAME);
val_i!(__abi_sval_FNM_PERIOD, libc::FNM_PERIOD);
val_i!(__abi_sval_FNM_NOESCAPE, libc::FNM_NOESCAPE);
val_i!(__abi_sval_FNM_CASEFOLD, libc::FNM_CASEFOLD);
val_i!(__abi_sval_PATH_MAX, libc::PATH_MAX);
val_i!(__abi_sval_NAME_MAX, libc::NAME_MAX);
val_i!(__abi_sval_FD_SETSIZE, libc::FD_SETSIZE);

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<libc::stat>();
    assert_send_sync::<libc::stat64>();
};
