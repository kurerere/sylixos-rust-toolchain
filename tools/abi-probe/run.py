#!/usr/bin/env python3
import argparse
import collections
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True

ARCH_CONFIGS = {
    "aarch64": {
        "target": "aarch64-unknown-sylixos",
        "toolchain_bin": "/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin",
        "prefix": "aarch64-sylixos-elf",
        "cc_env": "SYLIXOS_CC",
        "e_machine": 183,
        "c_flags": ["-fPIC", "-ffixed-x18", "-mstrict-align", "-fno-short-enums", "-fsigned-char"],
    },
    "x86_64": {
        "target": "x86_64-unknown-sylixos",
        "toolchain_bin": "/opt/acoinfo/realevo-stream/compiler/x86_64-sylixos-toolchain/bin",
        "prefix": "x86_64-sylixos-elf",
        "cc_env": "SYLIXOS_X86_64_CC",
        "e_machine": 62,
        "c_flags": [
            "-fPIC",
            "-m64",
            "-mno-red-zone",
            "-mlong-double-64",
            "-fno-omit-frame-pointer",
            "-fno-short-enums",
            "-fsigned-char",
        ],
    },
}
ACTIVE_ARCH = "aarch64"

C_HEADERS = [
    "SylixOS.h",
    "sys/types.h",
    "sys/stat.h",
    "sys/socket.h",
    "sys/un.h",
    "sys/time.h",
    "sys/times.h",
    "sys/utsname.h",
    "sys/statvfs.h",
    "sys/wait.h",
    "sys/mman.h",
    "sys/ioctl.h",
    "sys/resource.h",
    "sys/select.h",
    "sys/epoll.h",
    "sys/eventfd.h",
    "sys/random.h",
    "sys/file.h",
    "sys/uio.h",
    "sys/ipc.h",
    "sys/shm.h",
    "sys/sem.h",
    "sys/param.h",
    "sys/vproc.h",
    "netinet/in.h",
    "netinet/ip.h",
    "netinet/tcp.h",
    "netinet/udp.h",
    "arpa/inet.h",
    "net/if.h",
    "net/if_arp.h",
    "net/if_dl.h",
    "netpacket/packet.h",
    "netdb.h",
    "ifaddrs.h",
    "dirent.h",
    "poll.h",
    "errno.h",
    "signal.h",
    "fcntl.h",
    "unistd.h",
    "pthread.h",
    "pthread_np.h",
    "sched.h",
    "semaphore.h",
    "spawn.h",
    "vproc.h",
    "termios.h",
    "dlfcn.h",
    "pwd.h",
    "grp.h",
    "locale.h",
    "time.h",
    "utime.h",
    "limits.h",
    "stddef.h",
    "stdint.h",
    "inttypes.h",
    "stdio.h",
    "stdlib.h",
    "string.h",
    "strings.h",
    "ctype.h",
    "fnmatch.h",
    "syslog.h",
    "wchar.h",
    "execinfo.h",
    "langinfo.h",
    "libgen.h",
    "mqueue.h",
    "regex.h",
    "search.h",
    "aio.h",
    "crypt.h",
    "iconv.h",
    "monetary.h",
    "nl_types.h",
    "paths.h",
    "resolv.h",
    "netdb_serv.h",
]

C_TYPEDEF_STRUCTS = {
    "siginfo_t",
    "stack_t",
    "Dl_info",
    "fd_set",
    "pthread_attr_t",
    "pthread_mutex_t",
    "pthread_mutexattr_t",
    "pthread_cond_t",
    "pthread_rwlock_t",
    "sem_t",
    "posix_spawnopt_t",
    "posix_spawnattr_t",
    "posix_spawn_file_actions_t",
    "DIR",
    "FILE",
    "fpos_t",
}

C_UNION_TYPES = {
    "sigval",
}

RUST_FN_PROBES = {
    "WIFEXITED": ("(uint64_t)(WIFEXITED(0x2a) ? 1 : 0)", "if libc::WIFEXITED(0x2a) { 1 } else { 0 }"),
    "WEXITSTATUS": ("(uint64_t)WEXITSTATUS(0x2a)", "libc::WEXITSTATUS(0x2a) as u64"),
    "WIFSIGNALED": ("(uint64_t)(WIFSIGNALED(0x0900) ? 1 : 0)", "if libc::WIFSIGNALED(0x0900) { 1 } else { 0 }"),
    "WTERMSIG": ("(uint64_t)WTERMSIG(0x0900)", "libc::WTERMSIG(0x0900) as u64"),
    "WIFSTOPPED": ("(uint64_t)(WIFSTOPPED(0x110000) ? 1 : 0)", "if libc::WIFSTOPPED(0x110000) { 1 } else { 0 }"),
    "WSTOPSIG": ("(uint64_t)WSTOPSIG(0x110000)", "libc::WSTOPSIG(0x110000) as u64"),
    "CMSG_ALIGN": ("(uint64_t)CMSG_ALIGN(5)", "unsafe { libc::CMSG_ALIGN(5) } as u64"),
    "CMSG_SPACE": ("(uint64_t)CMSG_SPACE(4)", "unsafe { libc::CMSG_SPACE(4) } as u64"),
    "CMSG_LEN": ("(uint64_t)CMSG_LEN(4)", "unsafe { libc::CMSG_LEN(4) } as u64"),
    "htonl": (
        "(uint64_t)(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__ ? __builtin_bswap32(0x12345678u) : 0x12345678u)",
        "libc::htonl(0x12345678u32) as u64",
    ),
    "ntohl": (
        "(uint64_t)(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__ ? __builtin_bswap32(0x12345678u) : 0x12345678u)",
        "libc::ntohl(0x12345678u32) as u64",
    ),
    "htons": (
        "(uint64_t)(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__ ? __builtin_bswap16(0x1234u) : 0x1234u)",
        "libc::htons(0x1234u16) as u64",
    ),
    "ntohs": (
        "(uint64_t)(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__ ? __builtin_bswap16(0x1234u) : 0x1234u)",
        "libc::ntohs(0x1234u16) as u64",
    ),
}

RUST_PRIM_TO_C = {
    "i8": "int8_t",
    "u8": "uint8_t",
    "i16": "int16_t",
    "u16": "uint16_t",
    "i32": "int32_t",
    "u32": "uint32_t",
    "i64": "int64_t",
    "u64": "uint64_t",
    "i128": "__int128",
    "u128": "unsigned __int128",
    "isize": "intptr_t",
    "usize": "size_t",
    "f32": "float",
    "f64": "double",
    "bool": "_Bool",
    "never": "void",
}

C_ALIAS_TO_C = {
    "c_void": "void",
    "c_char": "char",
    "c_schar": "signed char",
    "c_uchar": "unsigned char",
    "c_short": "short",
    "c_ushort": "unsigned short",
    "c_int": "int",
    "c_uint": "unsigned int",
    "c_long": "long",
    "c_ulong": "unsigned long",
    "c_longlong": "long long",
    "c_ulonglong": "unsigned long long",
    "c_float": "float",
    "c_double": "double",
    "__int128": "__int128",
    "__int128_t": "__int128",
    "__uint128": "unsigned __int128",
    "__uint128_t": "unsigned __int128",
}

SIGNED_PRIMS = {"i8", "i16", "i32", "i64", "i128", "isize"}
UNSIGNED_PRIMS = {"u8", "u16", "u32", "u64", "u128", "usize"}
INT_PRIMS = SIGNED_PRIMS | UNSIGNED_PRIMS

TYPE_KINDS = {"struct", "union", "enum", "type_alias", "primitive", "extern_type"}


def elf_matches_machine(path, expected_machine):
    try:
        with open(path, "rb") as f:
            hdr = f.read(20)
        if len(hdr) < 20 or hdr[:4] != b"\x7fELF" or hdr[4] != 2:
            return False
        machine = hdr[18] | (hdr[19] << 8)
        return machine == expected_machine
    except OSError:
        return False


def resolve_tool(name, explicit_path="", toolchain_bin="", extra_dirs=None, arch=None):
    arch_cfg = ARCH_CONFIGS[arch or ACTIVE_ARCH]
    if explicit_path:
        found = (
            explicit_path
            if os.sep in explicit_path and os.access(explicit_path, os.X_OK)
            else shutil.which(explicit_path)
        )
        if found:
            return found
        sys.stderr.write(f"error: tool not executable: {explicit_path}\n")
        sys.exit(1)

    search_dirs = []
    if toolchain_bin:
        search_dirs.append(toolchain_bin)
    env_tbin = os.environ.get("SYLIXOS_TOOLCHAIN_BIN", "").strip()
    if env_tbin:
        search_dirs.append(env_tbin)
    if extra_dirs:
        search_dirs.extend(extra_dirs)

    for directory in search_dirs:
        if not directory:
            continue
        candidate = os.path.join(directory, name)
        if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
            return candidate

    found = shutil.which(name)
    if found:
        return found

    candidate = os.path.join(arch_cfg["toolchain_bin"], name)
    if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
        return candidate

    prefix = arch_cfg["prefix"]
    cc_env = arch_cfg["cc_env"]
    sys.stderr.write(
        f"error: tool not found: {name}\n"
        f"hint: add {prefix}-* to PATH, set SYLIXOS_TOOLCHAIN_BIN / {cc_env}, "
        f"or pass --toolchain-bin / --cc / --readelf\n"
    )
    sys.exit(1)


def resolve_cc(explicit_cc, toolchain_bin, arch=None):
    arch_cfg = ARCH_CONFIGS[arch or ACTIVE_ARCH]
    gcc_name = f"{arch_cfg['prefix']}-gcc"
    if explicit_cc:
        return resolve_tool(gcc_name, explicit_cc, toolchain_bin, arch=arch)
    env_cc = os.environ.get(arch_cfg["cc_env"], "").strip()
    if env_cc:
        return resolve_tool(gcc_name, env_cc, toolchain_bin, arch=arch)
    return resolve_tool(gcc_name, "", toolchain_bin, arch=arch)


def detect_default_rust_bin(repo_root, tool_name):
    dist_cand = os.path.join(repo_root, "dist", "sylixos-rust-toolchain", "bin", tool_name)
    if os.path.isfile(dist_cand) and os.access(dist_cand, os.X_OK):
        return dist_cand
    rustup = shutil.which("rustup")
    if rustup:
        try:
            res = subprocess.run(
                [rustup, "which", "--toolchain", "sylixos", tool_name],
                capture_output=True,
                text=True,
                timeout=10,
            )
            if res.returncode == 0:
                cand = res.stdout.strip()
                if cand and os.path.isfile(cand) and os.access(cand, os.X_OK):
                    return cand
        except (OSError, subprocess.SubprocessError):
            pass
    stage1_cand = os.path.join(repo_root, "rust", "build", "host", "stage1", "bin", tool_name)
    if os.path.isfile(stage1_cand) and os.access(stage1_cand, os.X_OK):
        return stage1_cand
    found = shutil.which(tool_name)
    if found:
        return found
    sys.stderr.write(f"error: {tool_name} not found; pass --{tool_name} or build dist toolchain\n")
    sys.exit(1)


def resolve_rust_tools(args, repo_root):
    rustc_bin = args.rustc or os.environ.get("RUSTC", "").strip() or detect_default_rust_bin(repo_root, "rustc")
    if not os.access(rustc_bin, os.X_OK):
        found = shutil.which(rustc_bin)
        if not found:
            sys.stderr.write(f"error: rustc not executable: {rustc_bin}\n")
            sys.exit(1)
        rustc_bin = found
    if args.rustdoc:
        rustdoc_bin = args.rustdoc
    elif os.environ.get("RUSTDOC", "").strip():
        rustdoc_bin = os.environ.get("RUSTDOC", "").strip()
    else:
        sibling = os.path.join(os.path.dirname(os.path.abspath(rustc_bin)), "rustdoc")
        rustdoc_bin = sibling if os.access(sibling, os.X_OK) else detect_default_rust_bin(repo_root, "rustdoc")
    if not os.access(rustdoc_bin, os.X_OK):
        found = shutil.which(rustdoc_bin)
        if not found:
            sys.stderr.write(f"error: rustdoc not executable: {rustdoc_bin}\n")
            sys.exit(1)
        rustdoc_bin = found
    return rustc_bin, rustdoc_bin


def parse_base_spec(spec, fallback_idx):
    if "=" in spec and not os.path.isdir(spec):
        label, path = spec.split("=", 1)
        if label and path:
            return label, path, True
    name = os.path.basename(os.path.normpath(spec)) or f"base{fallback_idx}"
    return name, spec, False


def resolve_bases(args):
    entries = []
    explicit = bool(args.base or args.base390 or args.base365)
    if explicit:
        if args.base365:
            entries.append(("ecs365", args.base365))
        if args.base390:
            entries.append(("ecs390", args.base390))
        for idx, spec in enumerate(args.base or [], start=1):
            label, path, _ = parse_base_spec(spec, idx)
            entries.append((label, path))
    else:
        env365 = os.environ.get("SYLIXOS_BASE365", "").strip()
        env390 = os.environ.get("SYLIXOS_BASE390", "").strip()
        if args.arch == "x86_64":
            env_x86 = os.environ.get("SYLIXOS_X86_64_BASE", "").strip()
            if env_x86:
                label, path, _ = parse_base_spec(env_x86, 1)
                entries.append((label, path))
        else:
            if env365:
                entries.append(("ecs365", env365))
            if env390:
                entries.append(("ecs390", env390))
        if not entries:
            env_base = os.environ.get("SYLIXOS_BASE", "").strip()
            if env_base:
                label, path, _ = parse_base_spec(env_base, 1)
                entries.append((label, path))

    deduped = []
    seen_paths = set()
    used_labels = set()
    for label, path in entries:
        norm = os.path.normpath(path)
        if norm in seen_paths:
            continue
        seen_paths.add(norm)
        final_label = label
        suffix = 2
        while final_label in used_labels:
            final_label = f"{label}_{suffix}"
            suffix += 1
        used_labels.add(final_label)
        deduped.append((final_label, path))

    if not deduped:
        sys.stderr.write(
            "error: no SylixOS Base directory specified\n"
            "hint: set SYLIXOS_BASE (or SYLIXOS_BASE365 / SYLIXOS_BASE390), "
            "or pass --base <path> / --base365 <path> --base390 <path>\n"
        )
        sys.exit(1)

    for label, path in deduped:
        inc_dir = os.path.join(path, "libsylixos", "SylixOS", "include")
        if not os.path.isdir(inc_dir):
            sys.stderr.write(f"error: invalid SylixOS Base ({label}): missing {inc_dir}\n")
            sys.exit(1)

    return deduped


def resolve_sym_base_overrides(args):
    labeled = {}
    unlabeled = []
    explicit = bool(args.sym_base or args.sym_base365 or args.sym_base390)
    if explicit:
        if args.sym_base365:
            labeled["ecs365"] = args.sym_base365
        if args.sym_base390:
            labeled["ecs390"] = args.sym_base390
        for idx, spec in enumerate(args.sym_base or [], start=1):
            label, path, has_label = parse_base_spec(spec, idx)
            if has_label:
                labeled[label] = path
            else:
                unlabeled.append((label, path))
    else:
        env365 = os.environ.get("SYLIXOS_SYM_BASE365", "").strip()
        env390 = os.environ.get("SYLIXOS_SYM_BASE390", "").strip()
        if env365:
            labeled["ecs365"] = env365
        if env390:
            labeled["ecs390"] = env390
        env_sym = os.environ.get("SYLIXOS_SYM_BASE", "").strip()
        if env_sym:
            label, path, has_label = parse_base_spec(env_sym, 1)
            if has_label:
                labeled[label] = path
            else:
                unlabeled.append((label, path))
    return labeled, unlabeled


def resolve_base_release_dirs(base, arch=None):
    eff_arch = arch or ACTIVE_ARCH
    if eff_arch == "x86_64":
        candidates = [
            (
                os.path.join(base, "libsylixos", "build", "X86_64", "Release"),
                os.path.join(base, "libcextern", "build", "X86_64", "Release"),
            ),
            (
                os.path.join(base, "libsylixos", "Release"),
                os.path.join(base, "libcextern", "Release"),
            ),
        ]
        syl_build = os.path.join(base, "libsylixos", "build")
        if os.path.isdir(syl_build):
            for entry in sorted(os.listdir(syl_build)):
                upper = entry.upper()
                if (upper.startswith("X86_64") or upper.startswith("X64")) and entry != "X86_64":
                    candidates.append(
                        (
                            os.path.join(syl_build, entry, "Release"),
                            os.path.join(base, "libcextern", "build", entry, "Release"),
                        )
                    )
    else:
        candidates = [
            (
                os.path.join(base, "libsylixos", "Release"),
                os.path.join(base, "libcextern", "Release"),
            ),
            (
                os.path.join(base, "libsylixos", "build", "ARM64_GENERIC", "Release"),
                os.path.join(base, "libcextern", "build", "ARM64_GENERIC", "Release"),
            ),
        ]
        syl_build = os.path.join(base, "libsylixos", "build")
        if os.path.isdir(syl_build):
            for entry in sorted(os.listdir(syl_build)):
                if entry.startswith("ARM64_") and entry != "ARM64_GENERIC":
                    candidates.append(
                        (
                            os.path.join(syl_build, entry, "Release"),
                            os.path.join(base, "libcextern", "build", entry, "Release"),
                        )
                    )
    expected_machine = ARCH_CONFIGS[eff_arch]["e_machine"]
    for syl_dir, ext_dir in candidates:
        if "Debug" in os.path.normpath(syl_dir).split(os.sep):
            continue
        vp = os.path.join(syl_dir, "libvpmpdm.so")
        ext = os.path.join(ext_dir, "libcextern.so")
        if (
            os.path.isfile(os.path.join(syl_dir, "symbol.c"))
            and os.path.isfile(vp)
            and os.path.isfile(ext)
            and elf_matches_machine(vp, expected_machine)
            and elf_matches_machine(ext, expected_machine)
        ):
            return syl_dir, ext_dir
    return None, None


def read_dynsym_defined(readelf, so_path):
    out = subprocess.check_output([readelf, "-W", "--dyn-syms", so_path], text=True, errors="replace")
    syms = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 8 and parts[0].endswith(":"):
            sym_type = parts[3]
            bind = parts[4]
            vis = parts[5]
            ndx = parts[6]
            name = parts[7].split("@")[0]
            if (
                ndx != "UND"
                and bind in ("GLOBAL", "WEAK", "UNIQUE")
                and vis not in ("HIDDEN", "INTERNAL")
                and name
            ):
                syms.setdefault(name, set()).add(sym_type)
    return syms


def load_base_symbols(readelf, base_path):
    syl_dir, ext_dir = resolve_base_release_dirs(base_path)
    if not syl_dir:
        return None
    with open(os.path.join(syl_dir, "symbol.c"), "r", encoding="utf-8", errors="replace") as f:
        sym_c_text = f.read()
    sym_func = set(re.findall(r"^\s*SYMBOL_ITEM_FUNC\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", sym_c_text, re.M))
    sym_obj = set(re.findall(r"^\s*SYMBOL_ITEM_OBJ\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", sym_c_text, re.M))
    sym_other = set(re.findall(r"^\s*SYMBOL_ITEM_\w+\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", sym_c_text, re.M))
    sym_vp = read_dynsym_defined(readelf, os.path.join(syl_dir, "libvpmpdm.so"))
    sym_ext = read_dynsym_defined(readelf, os.path.join(ext_dir, "libcextern.so"))
    sym_types = {}
    providers = {}

    def add_sym(name, typ, provider):
        sym_types.setdefault(name, set()).add(typ)
        plist = providers.setdefault(name, [])
        if provider not in plist:
            plist.append(provider)

    for name in sym_func:
        add_sym(name, "FUNC", "symbol.c")
    for name in sym_obj:
        add_sym(name, "OBJECT", "symbol.c")
    for name in sym_other - sym_func - sym_obj:
        add_sym(name, "NOTYPE", "symbol.c")
    for name, types in sym_ext.items():
        for t in types:
            add_sym(name, t, "libcextern.so")
    for name, types in sym_vp.items():
        for t in types:
            add_sym(name, t, "libvpmpdm.so")

    return {
        "func": sym_func,
        "obj": sym_obj,
        "sym_c": sym_other,
        "libvpmpdm": set(sym_vp),
        "libcextern": set(sym_ext),
        "sym_types": sym_types,
        "providers": providers,
        "all": sym_other | set(sym_vp) | set(sym_ext),
        "source_path": base_path,
    }


def bind_symbol_baselines(readelf, bases, labeled_sym, unlabeled_sym):
    bound = {}
    extra_sym = []
    missing_labels = []

    for label, base_path in bases:
        if label in labeled_sym:
            sym_path = labeled_sym[label]
            syms = load_base_symbols(readelf, sym_path)
            if syms is None:
                sys.stderr.write(
                    f"error: --sym-base for {label} lacks Release symbol.c/libvpmpdm.so/libcextern.so: {sym_path}\n"
                )
                sys.exit(1)
            bound[label] = syms
            continue
        syms = load_base_symbols(readelf, base_path)
        if syms is not None:
            bound[label] = syms
        else:
            missing_labels.append((label, base_path))

    if len(missing_labels) == 1 and len(unlabeled_sym) == 1:
        m_label, _ = missing_labels.pop(0)
        _, sym_path = unlabeled_sym.pop(0)
        syms = load_base_symbols(readelf, sym_path)
        if syms is None:
            sys.stderr.write(
                f"error: --sym-base lacks Release symbol.c/libvpmpdm.so/libcextern.so: {sym_path}\n"
            )
            sys.exit(1)
        bound[m_label] = syms

    for u_label, sym_path in unlabeled_sym:
        syms = load_base_symbols(readelf, sym_path)
        if syms is None:
            sys.stderr.write(
                f"error: --sym-base ({u_label}) lacks Release symbol.c/libvpmpdm.so/libcextern.so: {sym_path}\n"
            )
            sys.exit(1)
        extra_sym.append((u_label, syms))

    base_label_set = {label for label, _ in bases}
    for s_label, sym_path in labeled_sym.items():
        if s_label not in base_label_set:
            syms = load_base_symbols(readelf, sym_path)
            if syms is None:
                sys.stderr.write(
                    f"error: --sym-base ({s_label}) lacks Release symbol.c/libvpmpdm.so/libcextern.so: {sym_path}\n"
                )
                sys.exit(1)
            extra_sym.append((s_label, syms))

    if missing_labels:
        for label, base_path in missing_labels:
            sys.stderr.write(
                f"error: SylixOS Base ({label}) has no Release symbol.c/libvpmpdm.so/libcextern.so: {base_path}\n"
                f"hint: pass a built Release Base or supply --sym-base {label}=<built-base> "
                f"(--sym-base365 / --sym-base390)\n"
            )
        sys.exit(1)

    return bound, extra_sym


def detect_base_families(base_path):
    k_header = os.path.join(base_path, "libsylixos", "SylixOS", "kernel", "include", "k_kernel.h")
    if not os.path.isfile(k_header):
        return set()
    try:
        text = open(k_header, "r", encoding="utf-8", errors="replace").read()
    except OSError:
        return set()
    m_maj = re.search(r"#define\s+__SYLIXOS_MAJOR_VER\s+(\d+)", text)
    m_min = re.search(r"#define\s+__SYLIXOS_MINOR_VER\s+(\d+)", text)
    if not (m_maj and m_min):
        return set()
    maj, minor = int(m_maj.group(1)), int(m_min.group(1))
    is_ecs = bool(re.search(r"#define\s+__SYLIXOS_ECS_MAJOR_VER\s+\d+", text))
    fams = set()
    if maj == 3 and minor < 9:
        fams.add("ecs365")
        if not is_ecs:
            fams.add("lts365")
    elif maj > 3 or (maj == 3 and minor >= 9):
        fams.add("ecs390")
    else:
        fams.add(f"v{maj}.{minor}")
    return fams


def is_exempt_for_base(section_dict, key, label, families=None):
    entry = section_dict.get(key)
    if entry is None:
        return False
    bases = entry.get("bases")
    if not isinstance(bases, list) or not bases:
        return False
    if any(not isinstance(b, str) or not b.strip() or b.strip() in ("*", "all") for b in bases):
        return False
    if label in bases:
        return True
    return bool(families and (set(bases) & set(families)))


def generate_rustdoc_json(rustdoc_bin, libc_src, target, out_dir):
    cmd = [
        rustdoc_bin,
        "--edition",
        "2021",
        "--crate-name",
        "libc",
        "--crate-type",
        "rlib",
        "--target",
        target,
        "--cfg",
        'feature="default"',
        "--cfg",
        'feature="std"',
        "--document-private-items",
        "-Z",
        "unstable-options",
        "--output-format",
        "json",
        "-o",
        out_dir,
        os.path.join(libc_src, "src", "lib.rs"),
    ]
    subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    json_path = os.path.join(out_dir, "libc.json")
    with open(json_path, "r", encoding="utf-8") as f:
        return json.load(f)


def item_namespace(it):
    if "_external" in it:
        ek = (it.get("path_info") or {}).get("kind", "")
        return "type" if ek in TYPE_KINDS else "value"
    k = next(iter(it["inner"].keys()))
    return "type" if k in TYPE_KINDS else "value"


def extract_link_name(it):
    for attr in it.get("attrs", []):
        if isinstance(attr, str):
            m = re.search(r'link_name\s*=\s*"([^"]+)"', attr)
            if m:
                return m.group(1)
        elif isinstance(attr, dict):
            s = json.dumps(attr)
            m = re.search(r'LinkName\s*\{\s*name:\s*\\?"([^"\\]+)', s)
            if m:
                return m.group(1)
            m = re.search(r'link_name\\?"?\s*[:=]\s*\\?"([^"\\]+)', s)
            if m:
                return m.group(1)
    return None


def extract_libc_api(doc):
    idx = doc["index"]
    paths = doc.get("paths", {})
    exports = {}
    visited = set()

    def walk_public(mod_id):
        if mod_id in visited:
            return
        visited.add(mod_id)
        mod = idx[str(mod_id)]
        for iid in mod["inner"]["module"]["items"]:
            it = idx[str(iid)]
            if it.get("visibility") != "public":
                continue
            k = next(iter(it["inner"].keys()))
            if k == "use":
                u = it["inner"]["use"]
                tid = u.get("id")
                if u["is_glob"]:
                    if tid is not None and str(tid) in idx:
                        walk_public(tid)
                else:
                    if tid is not None and str(tid) in idx:
                        tgt = idx[str(tid)]
                    else:
                        tgt = {"_external": u, "path_info": paths.get(str(tid))}
                    exports[(item_namespace(tgt), u["name"])] = (tid, tgt)
            elif k != "module":
                exports[(item_namespace(it), it["name"])] = (iid, it)

    walk_public(doc["root"])

    api = {
        "structs": {},
        "unions": {},
        "type_aliases": {},
        "constants": {},
        "extern_fns": {},
        "shim_fns": {},
        "statics": {},
        "rust_fns": {},
        "other_types": {},
        "id_to_name": {},
        "index": idx,
        "paths": paths,
        "format_version": doc.get("format_version"),
    }

    for (ns, name), (iid, it) in sorted(exports.items()):
        if iid is not None:
            api["id_to_name"][str(iid)] = name
        if "_external" in it:
            ek = (it.get("path_info") or {}).get("kind", "")
            src = it["_external"]["source"]
            if ek == "type_alias":
                api["type_aliases"][name] = {
                    "name": name,
                    "source": src,
                    "target_ast": None,
                    "is_external": True,
                }
            else:
                api["other_types"][name] = {"name": name, "source": src, "kind": ek}
            continue

        k = next(iter(it["inner"].keys()))
        src = (it.get("span") or {}).get("filename", "<unknown>")
        if k == "struct":
            sk = it["inner"]["struct"]["kind"]
            fields = []
            has_private = False
            if isinstance(sk, dict) and "plain" in sk:
                has_private = bool(sk["plain"].get("has_stripped_fields", False))
                for fid in sk["plain"]["fields"]:
                    fit = idx[str(fid)]
                    if fit.get("visibility") == "public":
                        fields.append((fit["name"], fit["inner"]["struct_field"]))
                    else:
                        has_private = True
            is_opaque = len(fields) == 0 and has_private
            api["structs"][name] = {
                "name": name,
                "source": src,
                "fields": fields,
                "has_private_fields": has_private,
                "is_opaque": is_opaque,
            }
        elif k == "union":
            fields = []
            for fid in it["inner"]["union"].get("fields", []):
                fit = idx[str(fid)]
                if fit.get("visibility") == "public":
                    fields.append((fit["name"], fit["inner"]["struct_field"]))
            api["unions"][name] = {
                "name": name,
                "source": src,
                "fields": fields,
            }
        elif k == "type_alias":
            api["type_aliases"][name] = {
                "name": name,
                "source": src,
                "target_ast": it["inner"]["type_alias"]["type"],
                "is_external": False,
            }
        elif k == "constant":
            cinfo = it["inner"]["constant"]
            api["constants"][name] = {
                "name": name,
                "source": src,
                "type_ast": cinfo["type"],
                "expr": cinfo["const"].get("expr"),
                "value": cinfo["const"].get("value"),
            }
        elif k == "function":
            finfo = it["inner"]["function"]
            if finfo.get("has_body"):
                api["rust_fns"][name] = {
                    "name": name,
                    "source": src,
                    "sig": finfo["sig"],
                }
            else:
                api["extern_fns"][name] = {
                    "name": name,
                    "source": src,
                    "link_name": extract_link_name(it) or name,
                    "inputs": finfo["sig"]["inputs"],
                    "output": finfo["sig"]["output"],
                    "is_variadic": bool(finfo["sig"].get("is_c_variadic", False)),
                }
        elif k == "static":
            sinfo = it["inner"]["static"]
            api["statics"][name] = {
                "name": name,
                "source": src,
                "link_name": extract_link_name(it) or name,
                "type_ast": sinfo["type"],
                "is_mutable": bool(sinfo.get("is_mutable", False)),
            }
        else:
            api["other_types"][name] = {"name": name, "source": src, "kind": k}

    for iid, it in idx.items():
        if it.get("visibility") == "public":
            continue
        inner = it.get("inner") or {}
        if "function" not in inner:
            continue
        finfo = inner["function"]
        if finfo.get("has_body"):
            continue
        src = (it.get("span") or {}).get("filename", "")
        if "sylixos" not in src:
            continue
        lname = extract_link_name(it)
        if lname and lname in api["rust_fns"]:
            api["shim_fns"][lname] = {
                "name": lname,
                "internal_name": it.get("name"),
                "source": src,
                "link_name": lname,
                "inputs": finfo["sig"]["inputs"],
                "output": finfo["sig"]["output"],
                "is_variadic": bool(finfo["sig"].get("is_c_variadic", False)),
            }

    return api


def resolve_type_leaf(api, ty_ast, depth=0):
    if depth > 20 or ty_ast is None:
        return ("unknown", None)
    k = next(iter(ty_ast.keys()))
    v = ty_ast[k]
    if k == "primitive":
        return ("primitive", v)
    if k == "raw_pointer":
        return ("raw_pointer", v)
    if k == "array":
        return ("array", v)
    if k == "function_pointer":
        return ("function_pointer", v)
    if k == "resolved_path":
        raw_name = v["path"].split("::")[-1]
        tid = str(v["id"])
        name = api["id_to_name"].get(tid, raw_name)
        if name == "Option":
            args = (v.get("args") or {}).get("angle_bracketed", {}).get("args", [])
            if args and "type" in args[0]:
                return ("option", args[0]["type"])
        if name in C_ALIAS_TO_C:
            if name == "c_void":
                return ("void", name)
            if name in ("c_float", "c_double"):
                return ("float", name)
            if name in ("c_char", "c_schar", "c_short", "c_int", "c_long", "c_longlong", "__int128", "__int128_t"):
                return ("signed_int", name)
            if name in ("c_uchar", "c_ushort", "c_uint", "c_ulong", "c_ulonglong", "__uint128", "__uint128_t"):
                return ("unsigned_int", name)
        if name in api["type_aliases"]:
            ta = api["type_aliases"][name]
            if ta["target_ast"] is not None:
                return resolve_type_leaf(api, ta["target_ast"], depth + 1)
        if name in api["structs"]:
            return ("struct", name)
        if name in api["unions"]:
            return ("union", name)
        return ("named", name)
    return ("unknown", k)


def is_integer_type(api, ty_ast):
    kind, val = resolve_type_leaf(api, ty_ast)
    if kind in ("signed_int", "unsigned_int"):
        return True
    if kind == "primitive" and val in INT_PRIMS:
        return True
    return False


def is_signed_integer_type(api, ty_ast):
    kind, val = resolve_type_leaf(api, ty_ast)
    if kind == "signed_int":
        return True
    if kind == "primitive" and val in SIGNED_PRIMS:
        return True
    return False


def c_struct_type_name(name):
    if name in C_UNION_TYPES:
        return f"union {name}"
    if name in C_TYPEDEF_STRUCTS:
        return name
    return f"struct {name}"


def format_c_decl(api, ty_ast, decl_str="", is_const=False):
    if ty_ast is None:
        base = "const void" if is_const else "void"
        return f"{base} {decl_str}".strip()

    k = next(iter(ty_ast.keys()))
    v = ty_ast[k]

    if k == "primitive":
        base = RUST_PRIM_TO_C.get(v, v)
        if is_const:
            base = f"const {base}"
        return f"{base} {decl_str}".strip()

    if k == "resolved_path":
        raw_name = v["path"].split("::")[-1]
        tid = str(v["id"])
        name = api["id_to_name"].get(tid, raw_name)
        if name == "Option":
            args = (v.get("args") or {}).get("angle_bracketed", {}).get("args", [])
            if args and "type" in args[0]:
                return format_c_decl(api, args[0]["type"], decl_str, is_const)
        if name in C_ALIAS_TO_C:
            base = C_ALIAS_TO_C[name]
        elif name in api["structs"]:
            base = c_struct_type_name(name)
        elif name in api["unions"]:
            base = f"union {name}"
        elif name in api["type_aliases"]:
            base = name
        else:
            base = name
        if is_const:
            base = f"const {base}"
        return f"{base} {decl_str}".strip()

    if k == "raw_pointer":
        pointee = v["type"]
        pointee_const = not v["is_mutable"]
        ptr_qual = "*const " if is_const else "*"
        inner_decl = f"{ptr_qual}{decl_str}" if decl_str else ptr_qual.strip()
        pk = next(iter(pointee.keys()))
        if pk in ("array", "function_pointer"):
            inner_decl = f"({inner_decl})"
        return format_c_decl(api, pointee, inner_decl, pointee_const)

    if k == "array":
        elem = v["type"]
        alen = v["len"]
        inner_decl = f"{decl_str}[{alen}]"
        return format_c_decl(api, elem, inner_decl, is_const)

    if k == "function_pointer":
        sig = v["sig"]
        params = []
        for _, pt in sig["inputs"]:
            params.append(format_c_decl(api, pt, ""))
        if sig.get("is_c_variadic"):
            params.append("...")
        param_str = ", ".join(params) if params else "void"
        ptr_qual = "*const " if is_const else "*"
        fn_decl = f"({ptr_qual}{decl_str})({param_str})"
        return format_c_decl(api, sig.get("output"), fn_decl, False)

    return f"void {decl_str}".strip()


def format_c_headers_block(base_path):
    inc_roots = [
        os.path.join(base_path, "libsylixos", "SylixOS", "include"),
        os.path.join(base_path, "libcextern", "libcextern", "include"),
    ]
    lines = ["#define _GNU_SOURCE 1"]
    for h in C_HEADERS:
        if any(os.path.isfile(os.path.join(r, h)) for r in inc_roots):
            lines.append(f"#include <{h}>")
    return "\n".join(lines) + "\n"


def c_include_flags(base_path):
    flags = [
        f"-I{base_path}/libsylixos/SylixOS",
        f"-I{base_path}/libsylixos/SylixOS/include",
        f"-I{base_path}/libsylixos/SylixOS/include/network",
    ]
    ext_inc = os.path.join(base_path, "libcextern", "libcextern", "include")
    if os.path.isdir(ext_inc):
        flags.append(f"-I{ext_inc}")
    return flags


def run_c_compiler(cc, base_path, c_file, out_obj=None, extra_flags=None):
    cmd = [
        cc,
        *ARCH_CONFIGS[ACTIVE_ARCH]["c_flags"],
        "-O2",
        *c_include_flags(base_path),
    ]
    if extra_flags:
        cmd.extend(extra_flags)
    if out_obj:
        cmd.extend(["-c", c_file, "-o", out_obj])
    else:
        cmd.extend(["-fsyntax-only", c_file])
    return subprocess.run(cmd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)


def parse_gcc_marker_errors(stderr_text, marker_to_item):
    errors = collections.OrderedDict()
    current_item = None
    for line in stderr_text.splitlines():
        m_file = re.match(r"^[^:]+:(\d+):(?:\d+:)?\s*(error|warning|note):\s*(.*)$", line)
        if m_file:
            lineno = int(m_file.group(1))
            sev = m_file.group(2)
            msg = m_file.group(3)
            if sev == "error":
                item = marker_to_item.get(lineno)
                if item:
                    current_item = item
                    errors.setdefault(item, []).append(msg)
                else:
                    current_item = None
            elif sev == "note" and current_item is not None:
                errors[current_item].append(f"note: {msg}")
    return errors


def check_c_signatures(cc, base_path, api, exemptions, tmp_dir, label, family=""):
    ex_sig = exemptions.get("fn_sig", {})
    ex_static = exemptions.get("static_sig", {})
    header_code = format_c_headers_block(base_path)
    lines = header_code.splitlines()
    marker_to_item = {}
    checked_fns = []
    checked_shims = []
    checked_statics = []

    for name, fn in sorted(api["extern_fns"].items()):
        if is_exempt_for_base(ex_sig, name, label, family):
            continue
        checked_fns.append(name)
        c_sym = fn["link_name"]
        params = [format_c_decl(api, pt, "") for _, pt in fn["inputs"]]
        if fn["is_variadic"]:
            params.append("...")
        param_str = ", ".join(params) if params else "void"
        fn_ptr_ty = format_c_decl(api, fn["output"], f"(*__abi_fnty_{name})({param_str})", False)
        typedef_lineno = len(lines) + 1
        marker_to_item[typedef_lineno] = ("fn", name)
        lines.append(f"typedef {fn_ptr_ty};")
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("fn", name)
        lines.append(f"__abi_fnty_{name} const __abi_fn_{name} = &({c_sym});")

    for name, fn in sorted(api["shim_fns"].items()):
        if is_exempt_for_base(ex_sig, name, label, family):
            continue
        checked_shims.append(name)
        c_sym = fn["link_name"]
        params = [format_c_decl(api, pt, "") for _, pt in fn["inputs"]]
        if fn["is_variadic"]:
            params.append("...")
        param_str = ", ".join(params) if params else "void"
        fn_ptr_ty = format_c_decl(api, fn["output"], f"(*__abi_shimty_{name})({param_str})", False)
        typedef_lineno = len(lines) + 1
        marker_to_item[typedef_lineno] = ("shim", name)
        lines.append(f"typedef {fn_ptr_ty};")
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("shim", name)
        lines.append(f"__abi_shimty_{name} const __abi_shim_{name} = &({c_sym});")

    for name, st in sorted(api["statics"].items()):
        if is_exempt_for_base(ex_static, name, label, family):
            continue
        checked_statics.append(name)
        c_sym = st["link_name"]
        ptr_ty = format_c_decl(api, st["type_ast"], f"(*__abi_stty_{name})", not st["is_mutable"])
        typedef_lineno = len(lines) + 1
        marker_to_item[typedef_lineno] = ("static", name)
        lines.append(f"typedef {ptr_ty};")
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("static", name)
        lines.append(f"__abi_stty_{name} const __abi_st_{name} = &({c_sym});")

    c_path = os.path.join(tmp_dir, f"sig_probe_{label}.c")
    with open(c_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    res = run_c_compiler(
        cc,
        base_path,
        c_path,
        out_obj=None,
        extra_flags=[
            "-fmax-errors=0",
            "-Werror=incompatible-pointer-types",
            "-Werror=discarded-qualifiers",
            "-Werror=implicit-function-declaration",
            "-Werror=int-conversion",
        ],
    )
    err_map = parse_gcc_marker_errors(res.stderr, marker_to_item)
    return {
        "returncode": res.returncode,
        "checked_fns": checked_fns,
        "checked_shims": checked_shims,
        "checked_statics": checked_statics,
        "errors": err_map,
        "raw_stderr": res.stderr,
    }


def detect_c_macros(cc, base_path, api, tmp_dir, label):
    header_code = format_c_headers_block(base_path)
    lines = header_code.splitlines()
    for name in sorted(set(api["extern_fns"]) | set(api["shim_fns"])):
        lines.append(f"#ifdef {name}")
        lines.append(f"__MACRO_FN__ {name}")
        lines.append("#endif")

    c_path = os.path.join(tmp_dir, f"macro_probe_{label}.c")
    with open(c_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    cmd = [cc, "-E", "-P", *c_include_flags(base_path), c_path]
    res = subprocess.run(cmd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    macro_fns = set()
    for line in res.stdout.splitlines():
        s = line.strip()
        if s.startswith("__MACRO_FN__ "):
            macro_fns.add(s.split()[1])
    return macro_fns


def parse_rodata_symbols(obj_path, readelf):
    out = subprocess.check_output([readelf, "-s", "-W", obj_path], text=True)
    sec_out = subprocess.check_output([readelf, "-S", "-W", obj_path], text=True)
    rodata_sections = {}
    for line in sec_out.splitlines():
        m = re.match(r"\s*\[\s*(\d+)\]\s+(\S+)", line)
        if m:
            idx = m.group(1)
            name = m.group(2)
            if name == ".rodata" or name.startswith(".rodata."):
                rodata_sections[idx] = name

    hex_data = {}
    for idx, sec_name in rodata_sections.items():
        x_out = subprocess.check_output([readelf, "-x", sec_name, obj_path], text=True)
        buf = bytearray()
        for line in x_out.splitlines():
            m = re.match(r"\s*0x[0-9a-fA-F]+\s+([0-9a-fA-F ]{8,35})\s", line)
            if not m:
                m = re.match(r"\s*0x[0-9a-fA-F]+\s+([0-9a-fA-F ]+)\s*$", line)
            if m:
                for c in m.group(1).strip().split():
                    if re.fullmatch(r"[0-9a-fA-F]+", c):
                        buf.extend(bytes.fromhex(c))
        hex_data[idx] = bytes(buf)

    symbols = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 8:
            continue
        ndx = parts[6]
        name = parts[7]
        if not name.startswith("__abi_"):
            continue
        if ndx not in hex_data:
            raise RuntimeError(f"Symbol {name} in non-rodata section {ndx} of {obj_path}")
        val = int(parts[1], 16)
        size = int(parts[2], 0)
        raw = hex_data[ndx][val:val + size]
        if len(raw) != size:
            raise RuntimeError(f"Symbol {name} out of bounds in {obj_path}")
        if size == 8 and not name.startswith("__abi_bytes_"):
            symbols[name] = struct.unpack("<Q", raw)[0]
        else:
            symbols[name] = raw.hex()
    return symbols


def build_rust_layout_probe(
    rustc_bin,
    libc_src,
    target,
    api,
    tmp_dir,
    active_consts,
    active_types,
    active_structs,
    active_fields,
    skip_fsgn,
    skip_fasgn,
    active_rust_fns,
):
    libc_rlib = os.path.join(tmp_dir, "liblibc.rlib")
    cmd_libc = [
        rustc_bin,
        "--edition",
        "2021",
        "--crate-name",
        "libc",
        "--crate-type",
        "rlib",
        "--target",
        target,
        "--cfg",
        'feature="default"',
        "--cfg",
        'feature="std"',
        "-C",
        "opt-level=2",
        os.path.join(libc_src, "src", "lib.rs"),
        "-o",
        libc_rlib,
    ]
    subprocess.run(cmd_libc, check=True)

    lines = [
        "#![no_std]",
        "#![allow(non_upper_case_globals)]",
        "#![allow(non_camel_case_types)]",
        "#![allow(deprecated)]",
        "use core::mem::{align_of, offset_of, size_of};",
        "trait IntMeta: Copy { const IS_SIGNED: u64; }",
        "impl IntMeta for i8 { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for i16 { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for i32 { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for i64 { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for i128 { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for isize { const IS_SIGNED: u64 = 1; }",
        "impl IntMeta for u8 { const IS_SIGNED: u64 = 0; }",
        "impl IntMeta for u16 { const IS_SIGNED: u64 = 0; }",
        "impl IntMeta for u32 { const IS_SIGNED: u64 = 0; }",
        "impl IntMeta for u64 { const IS_SIGNED: u64 = 0; }",
        "impl IntMeta for u128 { const IS_SIGNED: u64 = 0; }",
        "impl IntMeta for usize { const IS_SIGNED: u64 = 0; }",
        "const fn type_is_signed<T: IntMeta>() -> u64 { T::IS_SIGNED }",
        "const fn val_is_signed<T: IntMeta>(_: T) -> u64 { T::IS_SIGNED }",
        "const fn field_size<S, F>(_: fn(&S) -> &F) -> u64 { size_of::<F>() as u64 }",
        "const fn field_is_signed<S, F: IntMeta>(_: fn(&S) -> &F) -> u64 { F::IS_SIGNED }",
        "#[repr(transparent)] pub struct SyncPtr(pub *const libc::c_void);",
        "unsafe impl Sync for SyncPtr {}",
        "const fn field_elem_is_signed<S, F: IntMeta, const N: usize>(_: fn(&S) -> &[F; N]) -> u64 { F::IS_SIGNED }",
        "const _: fn() = || {",
        "    fn assert_send_sync<T: Send + Sync>() {}",
        "    assert_send_sync::<libc::stat>();",
        "    assert_send_sync::<libc::stat64>();",
        "};",
    ]

    for name in sorted(active_types):
        ta = api["type_aliases"][name]
        lines.append(f"#[no_mangle] pub static __abi_tsz_{name}: u64 = size_of::<libc::{name}>() as u64;")
        lines.append(f"#[no_mangle] pub static __abi_tal_{name}: u64 = align_of::<libc::{name}>() as u64;")
        if ta["is_external"]:
            if name not in ("c_float", "c_double"):
                lines.append(f"#[no_mangle] pub static __abi_tsgn_{name}: u64 = type_is_signed::<libc::{name}>();")
        elif ta["target_ast"] is not None and is_integer_type(api, ta["target_ast"]):
            lines.append(f"#[no_mangle] pub static __abi_tsgn_{name}: u64 = type_is_signed::<libc::{name}>();")

    for sname in sorted(active_structs):
        lines.append(f"#[no_mangle] pub static __abi_ssz_{sname}: u64 = size_of::<libc::{sname}>() as u64;")
        lines.append(f"#[no_mangle] pub static __abi_sal_{sname}: u64 = align_of::<libc::{sname}>() as u64;")
        st = api["structs"][sname]
        for fname, fty in st["fields"]:
            if (sname, fname) not in active_fields:
                continue
            lines.append(f"#[no_mangle] pub static __abi_foff_{sname}__{fname}: u64 = offset_of!(libc::{sname}, {fname}) as u64;")
            lines.append(f"#[no_mangle] pub static __abi_fsz_{sname}__{fname}: u64 = field_size(|s: &libc::{sname}| &s.{fname});")
            if is_integer_type(api, fty) and (sname, fname) not in skip_fsgn:
                lines.append(f"#[no_mangle] pub static __abi_fsgn_{sname}__{fname}: u64 = field_is_signed(|s: &libc::{sname}| &s.{fname});")
            else:
                fk, fv = resolve_type_leaf(api, fty)
                if fk == "array" and is_integer_type(api, fv["type"]) and (sname, fname) not in skip_fasgn:
                    lines.append(f"#[no_mangle] pub static __abi_fasgn_{sname}__{fname}: u64 = field_elem_is_signed(|s: &libc::{sname}| &s.{fname});")

    for cname in sorted(active_consts):
        cinfo = api["constants"][cname]
        cty = cinfo["type_ast"]
        ck, cv = resolve_type_leaf(api, cty)
        if is_integer_type(api, cty):
            if is_signed_integer_type(api, cty):
                lines.append(f"#[no_mangle] pub static __abi_cneg_{cname}: u64 = if (libc::{cname} as i64) < 0 {{ 1 }} else {{ 0 }};")
                lines.append(f"#[no_mangle] pub static __abi_cval_{cname}: u64 = (libc::{cname} as i64) as u64;")
            else:
                lines.append(f"#[no_mangle] pub static __abi_cneg_{cname}: u64 = 0;")
                lines.append(f"#[no_mangle] pub static __abi_cval_{cname}: u64 = libc::{cname} as u64;")
            lines.append(f"#[no_mangle] pub static __abi_csgn_{cname}: u64 = val_is_signed(libc::{cname});")
        elif ck == "raw_pointer":
            lines.append(f"#[no_mangle] pub static __abi_cptr_{cname}: SyncPtr = SyncPtr(libc::{cname} as *const libc::c_void);")
        elif ck == "struct":
            lines.append(f"#[no_mangle] pub static __abi_bytes_{cname}: libc::{cv} = libc::{cname};")

    for rfname in sorted(active_rust_fns):
        _, r_expr = RUST_FN_PROBES[rfname]
        lines.append(f"#[no_mangle] pub static __abi_rfn_{rfname}: u64 = {r_expr};")

    rs_path = os.path.join(tmp_dir, "rust_layout.rs")
    with open(rs_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    obj_path = os.path.join(tmp_dir, "rust_layout.o")
    cmd_probe = [
        rustc_bin,
        "--edition",
        "2021",
        "--crate-name",
        "rust_layout",
        "--crate-type",
        "lib",
        "--target",
        target,
        "--emit=obj",
        "-C",
        "opt-level=2",
        "-C",
        "codegen-units=1",
        "--extern",
        f"libc={libc_rlib}",
        rs_path,
        "-o",
        obj_path,
    ]
    subprocess.run(cmd_probe, check=True)
    return obj_path


def build_c_layout_probe(
    cc,
    base_path,
    api,
    tmp_dir,
    label,
    active_consts,
    active_types,
    active_structs,
    active_fields,
    skip_fsgn,
    skip_fasgn,
    active_rust_fns,
):
    lines = format_c_headers_block(base_path).splitlines()
    lines.append("#define IS_SIGNED_TY(T) (((T)-1 < (T)0) ? 1ULL : 0ULL)")
    lines.append("#define IS_SIGNED_EXPR(E) (((__typeof__(E))-1 < (__typeof__(E))0) ? 1ULL : 0ULL)")
    marker_to_item = {}

    for name in sorted(active_types):
        ta = api["type_aliases"][name]
        cty = C_ALIAS_TO_C.get(name, name)
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("type", name)
        lines.append(f"const uint64_t __abi_tsz_{name} = (uint64_t)sizeof({cty});")
        lines.append(f"const uint64_t __abi_tal_{name} = (uint64_t)_Alignof({cty});")
        if ta["is_external"]:
            if name not in ("c_float", "c_double"):
                lines.append(f"const uint64_t __abi_tsgn_{name} = IS_SIGNED_TY({cty});")
        elif ta["target_ast"] is not None and is_integer_type(api, ta["target_ast"]):
            lines.append(f"const uint64_t __abi_tsgn_{name} = IS_SIGNED_TY({cty});")

    for sname in sorted(active_structs):
        cty = c_struct_type_name(sname)
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("struct", sname)
        lines.append(f"const uint64_t __abi_ssz_{sname} = (uint64_t)sizeof({cty});")
        lines.append(f"const uint64_t __abi_sal_{sname} = (uint64_t)_Alignof({cty});")
        st = api["structs"][sname]
        for fname, fty in st["fields"]:
            if (sname, fname) not in active_fields:
                continue
            lineno = len(lines) + 1
            marker_to_item[lineno] = ("field", f"{sname}.{fname}")
            lines.append(f"const uint64_t __abi_foff_{sname}__{fname} = (uint64_t)offsetof({cty}, {fname});")
            lines.append(f"const uint64_t __abi_fsz_{sname}__{fname} = (uint64_t)sizeof((({cty} *)0)->{fname});")
            if is_integer_type(api, fty) and (sname, fname) not in skip_fsgn:
                lines.append(f"const uint64_t __abi_fsgn_{sname}__{fname} = IS_SIGNED_EXPR((({cty} *)0)->{fname});")
            else:
                fk, fv = resolve_type_leaf(api, fty)
                if fk == "array" and is_integer_type(api, fv["type"]) and (sname, fname) not in skip_fasgn:
                    lines.append(f"const uint64_t __abi_fasgn_{sname}__{fname} = IS_SIGNED_EXPR((({cty} *)0)->{fname}[0]);")

    for cname in sorted(active_consts):
        cinfo = api["constants"][cname]
        cty = cinfo["type_ast"]
        ck, cv = resolve_type_leaf(api, cty)
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("const", cname)
        if is_integer_type(api, cty):
            lines.append(f"const uint64_t __abi_cneg_{cname} = ((({cname}) < 0) ? 1ULL : 0ULL);")
            lines.append(f"const uint64_t __abi_cval_{cname} = ((({cname}) < 0) ? (uint64_t)(int64_t)({cname}) : (uint64_t)({cname}));")
            lines.append(f"const uint64_t __abi_csgn_{cname} = IS_SIGNED_EXPR({cname});")
        elif ck == "raw_pointer":
            lines.append(f"const uint64_t __abi_cptr_{cname} = (uint64_t)(uintptr_t)({cname});")
        elif ck == "struct":
            scty = c_struct_type_name(cv)
            lines.append(f"const {scty} __abi_bytes_{cname} = {cname};")

    for rfname in sorted(active_rust_fns):
        c_expr, _ = RUST_FN_PROBES[rfname]
        lineno = len(lines) + 1
        marker_to_item[lineno] = ("rust_fn", rfname)
        lines.append(f"const uint64_t __abi_rfn_{rfname} = {c_expr};")

    c_path = os.path.join(tmp_dir, f"c_layout_{label}.c")
    with open(c_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    obj_path = os.path.join(tmp_dir, f"c_layout_{label}.o")
    res = run_c_compiler(
        cc,
        base_path,
        c_path,
        out_obj=obj_path,
        extra_flags=["-fmax-errors=0", "-Wno-type-limits", "-Wno-sign-compare"],
    )
    err_map = parse_gcc_marker_errors(res.stderr, marker_to_item)
    return obj_path, res.returncode, err_map, res.stderr


def probe_c_availability(cc, base_path, api, tmp_dir, label):
    header_code = format_c_headers_block(base_path)
    lines = header_code.splitlines()
    marker = {}

    for name in sorted(api["type_aliases"]):
        cty = C_ALIAS_TO_C.get(name, name)
        lineno = len(lines) + 1
        marker[lineno] = ("type", name)
        lines.append(f"const size_t __chk_t_{name} = sizeof({cty});")

    for sname, st in sorted(api["structs"].items()):
        if st["is_opaque"]:
            continue
        cty = c_struct_type_name(sname)
        lineno = len(lines) + 1
        marker[lineno] = ("struct", sname)
        lines.append(f"const size_t __chk_s_{sname} = sizeof({cty});")
        for fname, fty in st["fields"]:
            lineno = len(lines) + 1
            marker[lineno] = ("field", f"{sname}.{fname}")
            lines.append(f"const size_t __chk_f_{sname}__{fname} = offsetof({cty}, {fname});")
            if is_integer_type(api, fty):
                lineno = len(lines) + 1
                marker[lineno] = ("field_int", f"{sname}.{fname}")
                lines.append(f"const uint64_t __chk_fi_{sname}__{fname} = (((__typeof__((({cty} *)0)->{fname}))-1 < (__typeof__((({cty} *)0)->{fname}))0) ? 1ULL : 0ULL);")
            else:
                fk, fv = resolve_type_leaf(api, fty)
                if fk == "array" and is_integer_type(api, fv["type"]):
                    lineno = len(lines) + 1
                    marker[lineno] = ("field_arr_int", f"{sname}.{fname}")
                    lines.append(f"const uint64_t __chk_fa_{sname}__{fname} = (((__typeof__((({cty} *)0)->{fname}[0]))-1 < (__typeof__((({cty} *)0)->{fname}[0]))0) ? 1ULL : 0ULL);")

    for cname, cinfo in sorted(api["constants"].items()):
        cty = cinfo["type_ast"]
        ck, cv = resolve_type_leaf(api, cty)
        lineno = len(lines) + 1
        marker[lineno] = ("const", cname)
        if is_integer_type(api, cty):
            lines.append(f"const uint64_t __chk_c_{cname} = (uint64_t)({cname});")
        elif ck == "raw_pointer":
            lines.append(f"const uintptr_t __chk_c_{cname} = (uintptr_t)({cname});")
        elif ck == "struct":
            scty = c_struct_type_name(cv)
            lines.append(f"const {scty} __chk_c_{cname} = {cname};")

    c_path = os.path.join(tmp_dir, f"avail_{label}.c")
    with open(c_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")

    res = run_c_compiler(
        cc,
        base_path,
        c_path,
        out_obj=None,
        extra_flags=["-fmax-errors=0", "-Wno-type-limits", "-Wno-sign-compare"],
    )
    err_map = parse_gcc_marker_errors(res.stderr, marker)
    return err_map


def check_dyn_symbols(api, exemptions, base_syms, label, family=""):
    ex_dyn = exemptions.get("dyn_sym", {})
    missing_fns = []
    missing_shims = []
    missing_statics = []
    type_mismatches = []
    provider_counts = {"symbol.c": 0, "libcextern.so": 0, "libvpmpdm.so": 0}
    vpmpdm_only = []
    sym_providers = {}

    sym_types = base_syms.get("sym_types", {})
    providers = base_syms.get("providers", {})

    def inspect_entry(kind, name, link_name, expected_type, missing_list):
        if is_exempt_for_base(ex_dyn, name, label, family):
            return
        if link_name not in base_syms["all"]:
            missing_list.append(name)
            return
        provs = list(providers.get(link_name, []))
        sym_providers[f"{kind}:{name}"] = provs
        for p in provs:
            if p in provider_counts:
                provider_counts[p] += 1
        if provs == ["libvpmpdm.so"]:
            vpmpdm_only.append(name)
        actual_types = sym_types.get(link_name, set())
        if actual_types and "NOTYPE" not in actual_types and expected_type not in actual_types:
            type_mismatches.append(
                {
                    "kind": kind,
                    "name": name,
                    "link_name": link_name,
                    "expected": expected_type,
                    "actual": sorted(actual_types),
                    "providers": provs,
                }
            )

    for name, fn in sorted(api["extern_fns"].items()):
        inspect_entry("fn", name, fn["link_name"], "FUNC", missing_fns)
    for name, fn in sorted(api["shim_fns"].items()):
        inspect_entry("shim", name, fn["link_name"], "FUNC", missing_shims)
    for name, st in sorted(api["statics"].items()):
        inspect_entry("static", name, st["link_name"], "OBJECT", missing_statics)

    return {
        "source_path": base_syms["source_path"],
        "baseline_total": len(base_syms["all"]),
        "missing_fns": missing_fns,
        "missing_shims": missing_shims,
        "missing_statics": missing_statics,
        "type_mismatches": type_mismatches,
        "provider_summary": {
            "counts": provider_counts,
            "libvpmpdm_only": sorted(set(vpmpdm_only)),
        },
        "symbol_providers": sym_providers,
    }


def compare_rodata_symbols(c_syms, r_syms, bit31_consts=None):
    bit31_set = set(bit31_consts or ())
    mismatches = []
    benign_csgn = []
    for k in sorted(c_syms):
        if k not in r_syms:
            mismatches.append({"sym": k, "reason": "missing_in_rust", "c": c_syms[k]})
            continue
        if k.startswith("__abi_cval_"):
            cname = k[len("__abi_cval_"):]
            if cname in bit31_set:
                c_val = c_syms[k]
                r_val = r_syms[k]
                c_low = c_val & 0xFFFFFFFF
                r_low = r_val & 0xFFFFFFFF
                expected_r = c_low | 0xFFFFFFFF00000000 if (c_low & 0x80000000) else c_low
                if not (
                    isinstance(c_val, int)
                    and isinstance(r_val, int)
                    and c_val <= 0xFFFFFFFF
                    and (c_low & 0x80000000) != 0
                    and c_low == r_low
                    and r_val == expected_r
                ):
                    mismatches.append(
                        {"sym": k, "reason": "bit31_value_mismatch", "c": c_val, "rust": r_val}
                    )
                continue
        if k.startswith("__abi_cneg_"):
            cname = k[len("__abi_cneg_"):]
            if cname in bit31_set:
                if c_syms[k] == 0 and r_syms[k] == 1:
                    continue
                mismatches.append({"sym": k, "reason": "bit31_sign_unexpected", "c": c_syms[k], "rust": r_syms[k]})
                continue
        if k.startswith("__abi_csgn_"):
            cname = k[len("__abi_csgn_"):]
            if cname in bit31_set:
                if c_syms[k] == 0 and r_syms[k] == 1:
                    continue
                mismatches.append({"sym": k, "reason": "bit31_csgn_unexpected", "c": c_syms[k], "rust": r_syms[k]})
                continue
            if c_syms[k] != r_syms[k]:
                c_cneg = c_syms.get(f"__abi_cneg_{cname}")
                r_cneg = r_syms.get(f"__abi_cneg_{cname}")
                c_cval = c_syms.get(f"__abi_cval_{cname}")
                r_cval = r_syms.get(f"__abi_cval_{cname}")
                if (
                    c_syms[k] == 1
                    and r_syms[k] == 0
                    and c_cneg == 0
                    and r_cneg == 0
                    and c_cval is not None
                    and c_cval == r_cval
                ):
                    benign_csgn.append({"sym": k, "c": c_syms[k], "rust": r_syms[k], "val": c_cval})
                else:
                    mismatches.append(
                        {
                            "sym": k,
                            "reason": "unsafe_const_sign_diff",
                            "c": c_syms[k],
                            "rust": r_syms[k],
                            "c_cneg": c_cneg,
                            "r_cneg": r_cneg,
                            "c_val": c_cval,
                            "r_val": r_cval,
                        }
                    )
                continue
        if c_syms[k] != r_syms[k]:
            mismatches.append({"sym": k, "c": c_syms[k], "rust": r_syms[k]})
    return mismatches, benign_csgn


def audit_coverage_and_exemptions(api, exemptions, base_labels, base_families, verified_by_base):
    audit_errors = []
    valid_sets = {
        "types": set(api["type_aliases"].keys()),
        "structs": set(api["structs"].keys()),
        "opaque_structs": {k for k, v in api["structs"].items() if v["is_opaque"]},
        "fields": {f"{s}.{f}" for s, st in api["structs"].items() for f, _ in st["fields"]},
        "field_arr_kind": {f"{s}.{f}" for s, st in api["structs"].items() for f, _ in st["fields"]},
        "field_int_kind": {f"{s}.{f}" for s, st in api["structs"].items() for f, _ in st["fields"]},
        "const_bit31_sign": set(api["constants"].keys()),
        "constants": set(api["constants"].keys()),
        "fn_sig": set(api["extern_fns"].keys()) | set(api["shim_fns"].keys()),
        "static_sig": set(api["statics"].keys()),
        "dyn_sym": set(api["extern_fns"].keys()) | set(api["shim_fns"].keys()) | set(api["statics"].keys()),
        "rust_fns": set(api["rust_fns"].keys()) - set(api["shim_fns"].keys()),
        "other_types": set(api["other_types"].keys()),
    }

    for sec, entries in exemptions.items():
        if sec not in valid_sets:
            audit_errors.append(f"unknown exemption section: {sec}")
            continue
        for key, meta in entries.items():
            if key not in valid_sets[sec]:
                audit_errors.append(f"stale exemption {sec}.{key}: not exported by libc")
            if not isinstance(meta, dict) or not meta.get("category") or not meta.get("reason"):
                audit_errors.append(f"malformed exemption {sec}.{key}: requires category and reason")
                continue
            bases = meta.get("bases")
            if not isinstance(bases, list) or not bases:
                audit_errors.append(f"unscoped exemption {sec}.{key}: requires non-empty explicit 'bases' list")
            elif any(not isinstance(b, str) or not b.strip() or b.strip() in ("*", "all") for b in bases):
                audit_errors.append(f"wildcard exemption {sec}.{key}: wildcards in 'bases' are forbidden")

    summary = {}
    for label in base_labels:
        vb = verified_by_base[label]
        shim_names = set(api["shim_fns"].keys())
        cats = {
            "types": (set(api["type_aliases"].keys()), vb["types"], exemptions.get("types", {})),
            "structs": (
                set(api["structs"].keys()),
                vb["structs"],
                {**exemptions.get("structs", {}), **exemptions.get("opaque_structs", {})},
            ),
            "struct_fields": (
                {f"{s}.{f}" for s, st in api["structs"].items() for f, _ in st["fields"]},
                vb["struct_fields"],
                exemptions.get("fields", {}),
            ),
            "constants": (set(api["constants"].keys()), vb["constants"], exemptions.get("constants", {})),
            "extern_fns": (set(api["extern_fns"].keys()), vb["extern_fns"], exemptions.get("fn_sig", {})),
            "shim_fns": (shim_names, vb["shim_fns"], exemptions.get("fn_sig", {})),
            "statics": (set(api["statics"].keys()), vb["statics"], exemptions.get("static_sig", {})),
            "rust_fns": (set(api["rust_fns"].keys()) - shim_names, vb["rust_fns"], exemptions.get("rust_fns", {})),
            "other_types": (set(api["other_types"].keys()), set(), exemptions.get("other_types", {})),
        }
        base_summary = {}
        tot_all = 0
        tot_ver = 0
        tot_ex = 0
        for cname, (universe, verified, ex_map) in cats.items():
            exempted = {k for k in universe if is_exempt_for_base(ex_map, k, label, base_families.get(label))}
            unaccounted = sorted(universe - verified - exempted)
            for u in unaccounted:
                audit_errors.append(f"[{label}] unaccounted {cname}: {u}")
            if cname != "struct_fields":
                tot_all += len(universe)
                tot_ver += len(verified & universe)
                tot_ex += len(exempted - verified)
            base_summary[cname] = {
                "total": len(universe),
                "verified": len(verified & universe),
                "exempted": len(exempted - verified),
                "unaccounted": len(unaccounted),
            }
        base_summary["_total"] = {
            "total": tot_all,
            "verified": tot_ver,
            "exempted": tot_ex,
            "audited": tot_ver + tot_ex,
            "audited_pct": round((tot_ver + tot_ex) * 100.0 / tot_all, 2) if tot_all else 100.0,
            "auto_verified_pct": round(tot_ver * 100.0 / tot_all, 2) if tot_all else 100.0,
        }
        summary[label] = base_summary

    return summary, audit_errors


def main():
    parser = argparse.ArgumentParser(prog="abi-probe/run.py")
    parser.add_argument("--base", action="append", default=[])
    parser.add_argument("--base365", default="")
    parser.add_argument("--base390", default="")
    parser.add_argument("--sym-base", action="append", default=[])
    parser.add_argument("--sym-base365", default="")
    parser.add_argument("--sym-base390", default="")
    parser.add_argument("--toolchain-bin", default="")
    parser.add_argument("--cc", default="")
    parser.add_argument("--readelf", default="")
    parser.add_argument("--rustc", default="")
    parser.add_argument("--rustdoc", default="")
    parser.add_argument("--libc-src", default="")
    parser.add_argument("--exemptions", default="")
    parser.add_argument("--arch", choices=["aarch64", "x86_64"], default="aarch64")
    parser.add_argument("--target", default="")
    parser.add_argument("--discover", action="store_true")
    parser.add_argument("--report-json", default="")
    args = parser.parse_args()

    global ACTIVE_ARCH
    ACTIVE_ARCH = args.arch
    arch_cfg = ARCH_CONFIGS[args.arch]
    if not args.target:
        args.target = arch_cfg["target"]

    here = os.path.dirname(os.path.abspath(__file__))
    repo_root = os.path.dirname(os.path.dirname(here))
    libc_src = args.libc_src or os.path.join(repo_root, "crates", "libc")
    exemptions_path = args.exemptions or os.path.join(here, "exemptions.json")

    bases = resolve_bases(args)
    labeled_sym, unlabeled_sym = resolve_sym_base_overrides(args)
    cc = resolve_cc(args.cc, args.toolchain_bin, arch=args.arch)
    cc_dir = os.path.dirname(os.path.abspath(cc))
    readelf = resolve_tool(f"{arch_cfg['prefix']}-readelf", args.readelf, args.toolchain_bin, [cc_dir], arch=args.arch)
    rustc_bin, rustdoc_bin = resolve_rust_tools(args, repo_root)

    bound_syms, extra_syms = bind_symbol_baselines(readelf, bases, labeled_sym, unlabeled_sym)

    exemptions = {}
    if exemptions_path and os.path.isfile(exemptions_path):
        with open(exemptions_path, "r", encoding="utf-8") as f:
            exemptions = json.load(f)

    tmp_dir = tempfile.mkdtemp(prefix="abi_probe_")
    try:
        doc_dir = os.path.join(tmp_dir, "doc")
        os.makedirs(doc_dir, exist_ok=True)
        doc = generate_rustdoc_json(rustdoc_bin, libc_src, args.target, doc_dir)
        api = extract_libc_api(doc)

        report = {
            "inventory": {
                "format_version": api["format_version"],
                "structs": len(api["structs"]),
                "opaque_structs": sum(1 for s in api["structs"].values() if s["is_opaque"]),
                "struct_pub_fields": sum(len(s["fields"]) for s in api["structs"].values()),
                "unions": len(api["unions"]),
                "type_aliases": len(api["type_aliases"]),
                "constants": len(api["constants"]),
                "extern_fns": len(api["extern_fns"]),
                "shim_fns": len(api["shim_fns"]),
                "statics": len(api["statics"]),
                "rust_fns": len(api["rust_fns"]) - len(api["shim_fns"]),
                "other_types": len(api["other_types"]),
                "total_exports": (
                    len(api["structs"])
                    + len(api["unions"])
                    + len(api["type_aliases"])
                    + len(api["constants"])
                    + len(api["extern_fns"])
                    + len(api["statics"])
                    + len(api["rust_fns"])
                    + len(api["other_types"])
                ),
            },
            "bases": {},
            "extra_sym_bases": {},
        }

        per_base_active = {}
        base_families = {}
        verified_by_base = {}
        union_types = set()
        union_structs = set()
        union_fields = set()
        union_consts = set()
        union_rfns = set()
        rust_skip_fsgn = None
        rust_skip_fasgn = None

        for label, base_path in bases:
            families = detect_base_families(base_path)
            base_families[label] = families
            macro_fns = detect_c_macros(cc, base_path, api, tmp_dir, label)
            sig_res = check_c_signatures(cc, base_path, api, exemptions, tmp_dir, label, families)

            b_types = {k for k in api["type_aliases"] if not is_exempt_for_base(exemptions.get("types", {}), k, label, families)}
            b_structs = {
                k
                for k, v in api["structs"].items()
                if not v["is_opaque"] and not is_exempt_for_base(exemptions.get("structs", {}), k, label, families)
            }
            b_fields = {
                (s, f)
                for s in b_structs
                for f, _ in api["structs"][s]["fields"]
                if not is_exempt_for_base(exemptions.get("fields", {}), f"{s}.{f}", label, families)
            }
            b_consts = {k for k in api["constants"] if not is_exempt_for_base(exemptions.get("constants", {}), k, label, families)}
            b_bit31_consts = {
                k
                for k in b_consts
                if is_exempt_for_base(exemptions.get("const_bit31_sign", {}), k, label, families)
            }
            b_rfns = {
                k
                for k in api["rust_fns"]
                if k not in api["shim_fns"]
                and k in RUST_FN_PROBES
                and not is_exempt_for_base(exemptions.get("rust_fns", {}), k, label, families)
            }
            b_skip_fsgn = {
                tuple(k.split(".", 1))
                for k in exemptions.get("field_int_kind", {})
                if is_exempt_for_base(exemptions.get("field_int_kind", {}), k, label, families)
            }
            b_skip_fasgn = {
                tuple(k.split(".", 1))
                for k in exemptions.get("field_arr_kind", {})
                if is_exempt_for_base(exemptions.get("field_arr_kind", {}), k, label, families)
            }

            avail_err = {}
            if args.discover:
                avail_err = probe_c_availability(cc, base_path, api, tmp_dir, label)
                b_types -= {n for k, n in avail_err if k == "type"}
                b_structs -= {n for k, n in avail_err if k == "struct"}
                b_bad_f = {tuple(n.split(".", 1)) for k, n in avail_err if k == "field"}
                b_fields = {(s, f) for (s, f) in b_fields if s in b_structs and (s, f) not in b_bad_f}
                b_consts -= {n for k, n in avail_err if k == "const"}
                b_bit31_consts &= b_consts
                b_skip_fsgn |= {tuple(n.split(".", 1)) for k, n in avail_err if k == "field_int"}
                b_skip_fasgn |= {tuple(n.split(".", 1)) for k, n in avail_err if k == "field_arr_int"}

            per_base_active[label] = (
                b_types,
                b_structs,
                b_fields,
                b_consts,
                b_bit31_consts,
                b_skip_fsgn,
                b_skip_fasgn,
                b_rfns,
            )
            union_types |= b_types
            union_structs |= b_structs
            union_fields |= b_fields
            union_consts |= b_consts
            union_rfns |= b_rfns
            rust_skip_fsgn = set(b_skip_fsgn) if rust_skip_fsgn is None else (rust_skip_fsgn & b_skip_fsgn)
            rust_skip_fasgn = set(b_skip_fasgn) if rust_skip_fasgn is None else (rust_skip_fasgn & b_skip_fasgn)

            verified_by_base[label] = {
                "types": set(b_types),
                "structs": set(b_structs),
                "struct_fields": {f"{s}.{f}" for s, f in b_fields},
                "constants": set(b_consts),
                "extern_fns": set(sig_res["checked_fns"]),
                "shim_fns": set(sig_res["checked_shims"]),
                "statics": set(sig_res["checked_statics"]),
                "rust_fns": set(b_rfns),
            }

            dyn_res = check_dyn_symbols(api, exemptions, bound_syms[label], label, families)
            sig_failed = sig_res["returncode"] != 0
            report["bases"][label] = {
                "path": base_path,
                "c_avail_errors": {f"{k}:{n}": v for (k, n), v in avail_err.items()},
                "c_macro_fns": sorted(macro_fns),
                "sig_returncode": sig_res["returncode"],
                "sig_compile_failed": sig_failed,
                "sig_checked_fns": len(sig_res["checked_fns"]),
                "sig_checked_shims": len(sig_res["checked_shims"]),
                "sig_checked_statics": len(sig_res["checked_statics"]),
                "sig_errors": {f"{k}:{n}": v for (k, n), v in sig_res["errors"].items()},
                "sig_raw_stderr": sig_res["raw_stderr"][:4000] if (sig_failed and not sig_res["errors"]) else "",
                "layout_mismatches": [],
                "const_sign_type_diffs": [],
                "dyn_sym": dyn_res,
            }

        for e_label, e_syms in extra_syms:
            report["extra_sym_bases"][e_label] = check_dyn_symbols(api, exemptions, e_syms, e_label)

        r_obj = build_rust_layout_probe(
            rustc_bin,
            libc_src,
            args.target,
            api,
            tmp_dir,
            union_consts,
            union_types,
            union_structs,
            union_fields,
            rust_skip_fsgn or set(),
            rust_skip_fasgn or set(),
            union_rfns,
        )
        r_syms = parse_rodata_symbols(r_obj, readelf)
        report["rust_rodata_symbols"] = len(r_syms)

        total_failures = 0
        for label, base_path in bases:
            b_types, b_structs, b_fields, b_consts, b_bit31_consts, b_skip_fsgn, b_skip_fasgn, b_rfns = per_base_active[label]
            c_obj, rc, cerr, cstderr = build_c_layout_probe(
                cc,
                base_path,
                api,
                tmp_dir,
                label,
                b_consts,
                b_types,
                b_structs,
                b_fields,
                b_skip_fsgn,
                b_skip_fasgn,
                b_rfns,
            )
            b_rep = report["bases"][label]
            sig_err_count = len(b_rep["sig_errors"])
            if b_rep["sig_compile_failed"]:
                total_failures += max(1, sig_err_count)
            else:
                total_failures += sig_err_count
            ds = b_rep["dyn_sym"]
            total_failures += (
                len(ds["missing_fns"])
                + len(ds["missing_shims"])
                + len(ds["missing_statics"])
                + len(ds["type_mismatches"])
            )

            if rc != 0:
                b_rep["c_layout_compile_failed"] = True
                b_rep["c_layout_errors"] = {f"{k}:{n}": v for (k, n), v in cerr.items()}
                if not cerr:
                    b_rep["c_layout_stderr"] = cstderr[:4000]
                total_failures += max(1, len(cerr))
                continue

            c_syms = parse_rodata_symbols(c_obj, readelf)
            mismatches, csgn_diffs = compare_rodata_symbols(c_syms, r_syms, bit31_consts=b_bit31_consts)

            b_rep["c_rodata_symbols"] = len(c_syms)
            b_rep["layout_mismatches"] = mismatches
            b_rep["const_sign_type_diffs"] = csgn_diffs
            total_failures += len(mismatches)

        for e_label, ds in report["extra_sym_bases"].items():
            total_failures += (
                len(ds["missing_fns"])
                + len(ds["missing_shims"])
                + len(ds["missing_statics"])
                + len(ds["type_mismatches"])
            )

        cov_summary, audit_errors = audit_coverage_and_exemptions(
            api, exemptions, [label for label, _ in bases], base_families, verified_by_base
        )
        report["coverage"] = cov_summary
        report["audit_errors"] = audit_errors
        if not args.discover:
            total_failures += len(audit_errors)

        if args.report_json:
            with open(args.report_json, "w", encoding="utf-8") as f:
                json.dump(report, f, indent=2, ensure_ascii=False)

        for label, b in report["bases"].items():
            cov = cov_summary[label]["_total"]
            ds = b["dyn_sym"]
            dyn_err = len(ds["missing_fns"]) + len(ds["missing_shims"]) + len(ds["missing_statics"])
            dyn_type_err = len(ds["type_mismatches"])
            sig_err_cnt = max(1, len(b["sig_errors"])) if b["sig_compile_failed"] else len(b["sig_errors"])
            p_counts = ds["provider_summary"]["counts"]
            vpmpdm_only_cnt = len(ds["provider_summary"]["libvpmpdm_only"])
            print(
                f"[{label}] rodata={b.get('c_rodata_symbols', 0)} layout_err={len(b['layout_mismatches'])} "
                f"benign_csgn={len(b['const_sign_type_diffs'])} "
                f"sig_err={sig_err_cnt} (fns={b['sig_checked_fns']}, shims={b['sig_checked_shims']}, statics={b['sig_checked_statics']}) "
                f"dyn_err={dyn_err} dyn_type_err={dyn_type_err} "
                f"(syms={ds['baseline_total']}, sym.c={p_counts['symbol.c']}, cextern={p_counts['libcextern.so']}, vpmpdm={p_counts['libvpmpdm.so']}, vpmpdm_only={vpmpdm_only_cnt}) "
                f"audited={cov['audited']}/{cov['total']} ({cov['audited_pct']}%, auto={cov['auto_verified_pct']}%)"
            )
            for m in b["layout_mismatches"]:
                print(f"  LAYOUT_MISMATCH [{label}]: {m}")
            for k, v in b.get("c_layout_errors", {}).items():
                print(f"  C_LAYOUT_ERROR [{label}] {k}: {v[0]}")
            for k, v in b["sig_errors"].items():
                print(f"  SIG_MISMATCH [{label}] {k}: {v[0]}")
            if b["sig_compile_failed"] and not b["sig_errors"]:
                print(f"  SIG_COMPILE_ERROR [{label}] rc={b['sig_returncode']}: {b['sig_raw_stderr'][:300]}")
            for fn in ds["missing_fns"]:
                print(f"  DYN_SYM_MISSING [{label}] fn: {fn}")
            for fn in ds["missing_shims"]:
                print(f"  DYN_SYM_MISSING [{label}] shim: {fn}")
            for st in ds["missing_statics"]:
                print(f"  DYN_SYM_MISSING [{label}] static: {st}")
            for tm in ds["type_mismatches"]:
                print(f"  DYN_SYM_TYPE_MISMATCH [{label}]: {tm}")

        for e_label, ds in report["extra_sym_bases"].items():
            dyn_err = (
                len(ds["missing_fns"])
                + len(ds["missing_shims"])
                + len(ds["missing_statics"])
                + len(ds["type_mismatches"])
            )
            print(f"[sym:{e_label}] baseline={ds['baseline_total']} missing={dyn_err}")
            for fn in ds["missing_fns"]:
                print(f"  DYN_SYM_MISSING [{e_label}] fn: {fn}")
            for fn in ds["missing_shims"]:
                print(f"  DYN_SYM_MISSING [{e_label}] shim: {fn}")
            for st in ds["missing_statics"]:
                print(f"  DYN_SYM_MISSING [{e_label}] static: {st}")
            for tm in ds["type_mismatches"]:
                print(f"  DYN_SYM_TYPE_MISMATCH [{e_label}]: {tm}")

        if audit_errors and not args.discover:
            for e in audit_errors:
                print(f"  AUDIT_ERROR: {e}")

        if total_failures > 0 and not args.discover:
            sys.stderr.write(f"ABI probe FAILED: {total_failures} failure(s)\n")
            sys.exit(1)
        elif not args.discover:
            labels = " & ".join(label for label, _ in bases)
            print(f"ABI probe PASSED across {labels} (0 failures, 100% coverage audited)")
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


if __name__ == "__main__":
    main()
