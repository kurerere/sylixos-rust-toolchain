use std::collections::HashSet;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_RSP_DEPTH: usize = 16;
const RSP_THRESHOLD_BYTES: usize = 100_000;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arch {
    Aarch64,
    X86_64,
}

impl Arch {
    fn from_name(val: &str) -> Option<Self> {
        match val.to_ascii_lowercase().as_str() {
            "aarch64" | "arm64" => Some(Self::Aarch64),
            "x86_64" | "x64" | "amd64" => Some(Self::X86_64),
            _ => None,
        }
    }

    fn from_argv0(argv0: &str) -> Option<Self> {
        let stem = Path::new(argv0)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(argv0)
            .to_ascii_lowercase();
        if stem.contains("x86_64") || stem.contains("x64") {
            Some(Self::X86_64)
        } else if stem.contains("aarch64") || stem.contains("arm64") {
            Some(Self::Aarch64)
        } else {
            None
        }
    }

    fn e_machine(self) -> u16 {
        match self {
            Self::Aarch64 => 183,
            Self::X86_64 => 62,
        }
    }

    fn static_driver_flags(self) -> &'static [&'static str] {
        match self {
            Self::Aarch64 => &[
                "-fPIC",
                "-ffixed-x18",
                "-mstrict-align",
                "-mno-outline-atomics",
                "-fno-short-enums",
                "-fsigned-char",
            ],
            Self::X86_64 => &[
                "-fPIC",
                "-m64",
                "-mno-red-zone",
                "-mlong-double-64",
                "-fno-omit-frame-pointer",
                "-fno-short-enums",
                "-fsigned-char",
            ],
        }
    }

    fn max_page_size_flag(self) -> &'static str {
        match self {
            Self::Aarch64 => "-Wl,-z,max-page-size=0x10000",
            Self::X86_64 => "-Wl,-z,max-page-size=0x1000",
        }
    }

    fn cc_env_var(self) -> &'static str {
        match self {
            Self::Aarch64 => "SYLIXOS_CC",
            Self::X86_64 => "SYLIXOS_X86_64_CC",
        }
    }

    fn default_cc_name(self) -> &'static str {
        match self {
            Self::Aarch64 => "aarch64-sylixos-elf-gcc",
            Self::X86_64 => "x86_64-sylixos-elf-gcc",
        }
    }

    fn fallback_cc_path(self) -> &'static str {
        match self {
            Self::Aarch64 => {
                "/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin/aarch64-sylixos-elf-gcc"
            }
            Self::X86_64 => {
                "/opt/acoinfo/realevo-stream/compiler/x86_64-sylixos-toolchain/bin/x86_64-sylixos-elf-gcc"
            }
        }
    }
}

fn parse_arch_and_strip_flag(argv0: &str, raw_args: &[String]) -> Result<(Arch, Vec<String>), String> {
    let mut explicit_arch: Option<Arch> = None;
    let mut rest = Vec::with_capacity(raw_args.len());
    let mut i = 0;
    while i < raw_args.len() {
        let arg = &raw_args[i];
        if let Some(val) = arg.strip_prefix("--arch=") {
            explicit_arch = Some(
                Arch::from_name(val)
                    .ok_or_else(|| format!("error: unsupported --arch value: {val}"))?,
            );
            i += 1;
            continue;
        }
        if arg == "--arch" {
            let val = raw_args
                .get(i + 1)
                .ok_or_else(|| "error: --arch requires a value (aarch64 or x86_64)".to_string())?;
            explicit_arch = Some(
                Arch::from_name(val)
                    .ok_or_else(|| format!("error: unsupported --arch value: {val}"))?,
            );
            i += 2;
            continue;
        }
        rest.push(arg.clone());
        i += 1;
    }

    let arch = explicit_arch.or_else(|| Arch::from_argv0(argv0)).ok_or_else(|| {
        format!(
            "error: cannot infer target architecture from '{argv0}'; invoke as aarch64-sylixos-rust-ld / x86_64-sylixos-rust-ld or pass --arch=aarch64|x86_64"
        )
    })?;
    Ok((arch, rest))
}

fn is_arch_elf(path: &Path, expected_machine: u16) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut hdr = [0u8; 20];
    if f.read_exact(&mut hdr).is_err() {
        return false;
    }
    hdr[0..4] == [0x7f, b'E', b'L', b'F']
        && hdr[4] == 2
        && hdr[5] == 1
        && u16::from_le_bytes([hdr[18], hdr[19]]) == expected_machine
}

fn path_contains_debug(path: &Path) -> bool {
    path.components().any(|c| match c {
        Component::Normal(s) => s == "Debug",
        _ => false,
    })
}

fn resolve_sylixos_base_from_dir(base: &Path, arch: Arch) -> Result<(PathBuf, PathBuf), String> {
    if !base.is_dir() {
        return Err(format!("error: SylixOS Base does not exist: {}", base.display()));
    }

    let mut candidates: Vec<(PathBuf, PathBuf)> = Vec::new();
    match arch {
        Arch::Aarch64 => {
            candidates.push((
                base.join("libsylixos").join("Release"),
                base.join("libcextern").join("Release"),
            ));
            candidates.push((
                base.join("libsylixos").join("build").join("ARM64_GENERIC").join("Release"),
                base.join("libcextern").join("build").join("ARM64_GENERIC").join("Release"),
            ));
            let syl_build = base.join("libsylixos").join("build");
            if let Ok(rd) = fs::read_dir(&syl_build) {
                let mut entries: Vec<String> = rd
                    .filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                entries.sort();
                for entry in entries {
                    if entry.starts_with("ARM64_") && entry != "ARM64_GENERIC" {
                        candidates.push((
                            syl_build.join(&entry).join("Release"),
                            base.join("libcextern").join("build").join(&entry).join("Release"),
                        ));
                    }
                }
            }
        }
        Arch::X86_64 => {
            candidates.push((
                base.join("libsylixos").join("build").join("X86_64").join("Release"),
                base.join("libcextern").join("build").join("X86_64").join("Release"),
            ));
            candidates.push((
                base.join("libsylixos").join("Release"),
                base.join("libcextern").join("Release"),
            ));
            let syl_build = base.join("libsylixos").join("build");
            if let Ok(rd) = fs::read_dir(&syl_build) {
                let mut entries: Vec<String> = rd
                    .filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                entries.sort();
                for entry in entries {
                    let upper = entry.to_ascii_uppercase();
                    if (upper.starts_with("X86_64") || upper.starts_with("X64"))
                        && entry != "X86_64"
                    {
                        candidates.push((
                            syl_build.join(&entry).join("Release"),
                            base.join("libcextern").join("build").join(&entry).join("Release"),
                        ));
                    }
                }
            }
        }
    }

    let machine = arch.e_machine();
    for (syl_dir, ext_dir) in candidates {
        if path_contains_debug(&syl_dir) || path_contains_debug(&ext_dir) {
            continue;
        }
        let vp = syl_dir.join("libvpmpdm.so");
        let ext = ext_dir.join("libcextern.so");
        if syl_dir.is_dir()
            && ext_dir.is_dir()
            && vp.is_file()
            && ext.is_file()
            && is_arch_elf(&vp, machine)
            && is_arch_elf(&ext, machine)
        {
            return Ok((syl_dir, ext_dir));
        }
    }

    match arch {
        Arch::Aarch64 => Err(format!(
            "error: could not find AArch64 Release libsylixos and libcextern under SYLIXOS_BASE={}",
            base.display()
        )),
        Arch::X86_64 => Err(format!(
            "error: could not find X86_64 Release libsylixos and libcextern under {}",
            base.display()
        )),
    }
}

fn resolve_sylixos_base(arch: Arch) -> Result<(PathBuf, PathBuf), String> {
    let base_str = match arch {
        Arch::Aarch64 => env::var("SYLIXOS_BASE").unwrap_or_default().trim().to_string(),
        Arch::X86_64 => {
            let x86 = env::var("SYLIXOS_X86_64_BASE").unwrap_or_default();
            if !x86.trim().is_empty() {
                x86.trim().to_string()
            } else {
                env::var("SYLIXOS_BASE").unwrap_or_default().trim().to_string()
            }
        }
    };
    if base_str.is_empty() {
        return match arch {
            Arch::Aarch64 => Err("error: SYLIXOS_BASE environment variable is not set".to_string()),
            Arch::X86_64 => Err(
                "error: SYLIXOS_X86_64_BASE or SYLIXOS_BASE environment variable is not set"
                    .to_string(),
            ),
        };
    }
    resolve_sylixos_base_from_dir(Path::new(&base_str), arch)
}

fn is_executable_file(path: &Path) -> bool {
    path.is_file()
        && fs::metadata(path)
            .map(|m| (m.permissions().mode() & 0o111) != 0)
            .unwrap_or(false)
}

fn which_in_path(name: &str, path_var: Option<&str>) -> Option<PathBuf> {
    let paths = path_var?;
    for dir in env::split_paths(paths) {
        let candidate = dir.join(name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn resolve_cc_with_env(
    arch: Arch,
    cc_override: Option<&str>,
    path_var: Option<&str>,
    fallback: &Path,
) -> Result<PathBuf, String> {
    if let Some(raw) = cc_override {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let found = if trimmed.contains(std::path::MAIN_SEPARATOR) {
                let p = PathBuf::from(trimmed);
                is_executable_file(&p).then_some(p)
            } else {
                which_in_path(trimmed, path_var)
            };
            return found
                .ok_or_else(|| format!("error: {} is not executable: {trimmed}", arch.cc_env_var()));
        }
    }

    if let Some(found) = which_in_path(arch.default_cc_name(), path_var) {
        return Ok(found);
    }

    if is_executable_file(fallback) {
        return Ok(fallback.to_path_buf());
    }

    Err(format!(
        "error: {} not found in PATH or default location",
        arch.default_cc_name()
    ))
}

fn resolve_cc(arch: Arch) -> Result<PathBuf, String> {
    let cc_override = env::var(arch.cc_env_var()).ok();
    let path_var = env::var("PATH").ok();
    resolve_cc_with_env(
        arch,
        cc_override.as_deref(),
        path_var.as_deref(),
        Path::new(arch.fallback_cc_path()),
    )
}

fn shlex_split_posix(input: &str) -> Result<Vec<String>, ()> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch.is_ascii_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut current));
                in_token = false;
            }
            continue;
        }
        in_token = true;
        match ch {
            '\'' => {
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(c);
                }
                if !closed {
                    return Err(());
                }
            }
            '"' => {
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        match chars.peek().copied() {
                            Some(n @ ('"' | '\\' | '$' | '`')) => {
                                chars.next();
                                current.push(n);
                            }
                            Some('\n') => {
                                chars.next();
                            }
                            Some(_) => {
                                current.push('\\');
                            }
                            None => return Err(()),
                        }
                    } else {
                        current.push(c);
                    }
                }
                if !closed {
                    return Err(());
                }
            }
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(n) => current.push(n),
                None => return Err(()),
            },
            _ => current.push(ch),
        }
    }

    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn expand_args_depth(argv: &[String], depth: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(argv.len());
    for arg in argv {
        if depth < MAX_RSP_DEPTH
            && let Some(rsp) = arg.strip_prefix('@')
            && !rsp.is_empty()
        {
            let rsp_path = Path::new(rsp);
            if rsp_path.is_file()
                && let Ok(bytes) = fs::read(rsp_path)
            {
                let content = String::from_utf8_lossy(&bytes);
                let tokens: Vec<String> = match shlex_split_posix(&content) {
                    Ok(t) => t,
                    Err(()) => content.split_whitespace().map(str::to_string).collect(),
                };
                out.extend(expand_args_depth(&tokens, depth + 1));
                continue;
            }
        }
        out.push(arg.clone());
    }
    out
}

fn expand_args(argv: &[String]) -> Vec<String> {
    expand_args_depth(argv, 0)
}

fn strip_c_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_anonymous_version_script(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let p = Path::new(path);
    if !p.is_file() {
        return false;
    }
    let Ok(bytes) = fs::read(p) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let stripped = strip_c_comments(&text);
    stripped.trim_start().starts_with('{')
}

fn is_disallowed_exact(tok: &str) -> bool {
    matches!(
        tok,
        "--eh-frame-hdr"
            | "-pie"
            | "-static-pie"
            | "--hash-style=gnu"
            | "--hash-style=both"
            | "--hash-style=sysv"
            | "-lpthread"
            | "-pthread"
            | "-ldl"
            | "-lrt"
            | "-lutil"
            | "-lgcc_s"
            | "-lunwind"
            | "-zrelro"
            | "-znow"
            | "--enable-new-dtags"
            | "--disable-new-dtags"
    )
}

fn is_disallowed_lib(val: &str) -> bool {
    matches!(val, "pthread" | "dl" | "rt" | "util" | "gcc_s" | "unwind")
}

fn is_disallowed_z(val: &str) -> bool {
    matches!(val, "relro" | "now") || val.starts_with("max-page-size=")
}

fn is_rpath_flag(tok: &str) -> bool {
    matches!(tok, "-rpath" | "--rpath")
}

fn is_rpath_eq(tok: &str) -> bool {
    tok.starts_with("-rpath=") || tok.starts_with("--rpath=")
}

enum PendingWl {
    None,
    DropNext,
    DropIfDisallowedLib,
    DropIfDisallowedZ,
    VersionScript(String),
}

fn filter_wl_tokens(tokens: &[&str], pending: &mut PendingWl) -> Vec<String> {
    let mut kept = Vec::new();
    let mut i = 0;
    let n = tokens.len();

    match std::mem::replace(pending, PendingWl::None) {
        PendingWl::None => {}
        PendingWl::DropNext => {
            if i < n {
                i += 1;
            }
        }
        PendingWl::DropIfDisallowedLib => {
            if i < n {
                if !is_disallowed_lib(tokens[i]) {
                    kept.push("-l".to_string());
                    kept.push(tokens[i].to_string());
                }
                i += 1;
            }
        }
        PendingWl::DropIfDisallowedZ => {
            if i < n {
                if !is_disallowed_z(tokens[i]) {
                    kept.push("-z".to_string());
                    kept.push(tokens[i].to_string());
                }
                i += 1;
            }
        }
        PendingWl::VersionScript(flag) => {
            if i < n {
                if is_anonymous_version_script(tokens[i]) {
                    kept.push(flag);
                    kept.push(tokens[i].to_string());
                }
                i += 1;
            }
        }
    }

    while i < n {
        let tok = tokens[i];
        if is_disallowed_exact(tok) || is_rpath_eq(tok) {
            i += 1;
            continue;
        }
        if is_rpath_flag(tok) || tok == "--hash-style" {
            if i + 1 < n {
                i += 2;
            } else {
                *pending = PendingWl::DropNext;
                i += 1;
            }
            continue;
        }
        if tok == "-l" {
            if i + 1 < n {
                if !is_disallowed_lib(tokens[i + 1]) {
                    kept.push(tok.to_string());
                    kept.push(tokens[i + 1].to_string());
                }
                i += 2;
            } else {
                *pending = PendingWl::DropIfDisallowedLib;
                i += 1;
            }
            continue;
        }
        if tok == "-z" {
            if i + 1 < n {
                if !is_disallowed_z(tokens[i + 1]) {
                    kept.push(tok.to_string());
                    kept.push(tokens[i + 1].to_string());
                }
                i += 2;
            } else {
                *pending = PendingWl::DropIfDisallowedZ;
                i += 1;
            }
            continue;
        }
        if let Some(zval) = tok.strip_prefix("-z")
            && !zval.is_empty()
            && is_disallowed_z(zval)
        {
            i += 1;
            continue;
        }
        if let Some(path) = tok.strip_prefix("--version-script=") {
            if is_anonymous_version_script(path) {
                kept.push(tok.to_string());
            }
            i += 1;
            continue;
        }
        if tok == "--version-script" {
            if i + 1 < n {
                if is_anonymous_version_script(tokens[i + 1]) {
                    kept.push(tok.to_string());
                    kept.push(tokens[i + 1].to_string());
                }
                i += 2;
            } else {
                *pending = PendingWl::VersionScript(tok.to_string());
                i += 1;
            }
            continue;
        }
        kept.push(tok.to_string());
        i += 1;
    }

    kept
}

fn detect_cdylib(args: &[String]) -> bool {
    for arg in args {
        if arg == "-shared" || arg == "--shared" {
            return true;
        }
        if let Some(rest) = arg.strip_prefix("-Wl,")
            && rest.split(',').any(|t| t == "-shared" || t == "--shared")
        {
            return true;
        }
    }
    false
}

fn filter_args(arch: Arch, args: &[String]) -> (bool, Vec<String>) {
    let is_cdylib = detect_cdylib(args);
    let static_set: HashSet<&str> = arch.static_driver_flags().iter().copied().collect();
    let mut filtered = Vec::with_capacity(args.len());
    let mut pending_wl = PendingWl::None;
    let mut i = 0;
    let n = args.len();

    while i < n {
        let arg = &args[i];
        if let Some(wl) = arg.strip_prefix("-Wl,") {
            let tokens: Vec<&str> = wl.split(',').collect();
            let kept = filter_wl_tokens(&tokens, &mut pending_wl);
            if !kept.is_empty() {
                filtered.push(format!("-Wl,{}", kept.join(",")));
            }
            i += 1;
            continue;
        }

        pending_wl = PendingWl::None;

        if static_set.contains(arg.as_str()) {
            i += 1;
            continue;
        }
        if is_disallowed_exact(arg) || is_rpath_eq(arg) {
            i += 1;
            continue;
        }
        if is_rpath_flag(arg) || arg == "--hash-style" {
            i += if i + 1 < n { 2 } else { 1 };
            continue;
        }
        if arg == "-l" && i + 1 < n && is_disallowed_lib(&args[i + 1]) {
            i += 2;
            continue;
        }
        if arg == "-z" && i + 1 < n && is_disallowed_z(&args[i + 1]) {
            i += 2;
            continue;
        }
        if let Some(zval) = arg.strip_prefix("-z")
            && !zval.is_empty()
            && is_disallowed_z(zval)
        {
            i += 1;
            continue;
        }
        if let Some(path) = arg.strip_prefix("--version-script=") {
            if is_anonymous_version_script(path) {
                filtered.push(arg.clone());
            }
            i += 1;
            continue;
        }
        if arg == "--version-script" && i + 1 < n {
            if is_anonymous_version_script(&args[i + 1]) {
                filtered.push(arg.clone());
                filtered.push(args[i + 1].clone());
            }
            i += 2;
            continue;
        }

        filtered.push(arg.clone());
        i += 1;
    }

    (is_cdylib, filtered)
}

fn has_top_level_shared(args: &[String]) -> bool {
    args.iter().any(|a| a == "-shared" || a == "--shared")
}

fn has_wl_shared(args: &[String]) -> bool {
    args.iter().any(|a| {
        a.strip_prefix("-Wl,")
            .map(|rest| rest.split(',').any(|t| t == "-shared" || t == "--shared"))
            .unwrap_or(false)
    })
}

fn has_lib_dir(args: &[String], dir: &Path) -> bool {
    let target = format!("-L{}", dir.display());
    let mut i = 0;
    while i < args.len() {
        if args[i] == target {
            return true;
        }
        if args[i] == "-L" && i + 1 < args.len() && Path::new(&args[i + 1]) == dir {
            return true;
        }
        i += 1;
    }
    false
}

fn build_final_args(
    arch: Arch,
    raw_args: &[String],
    syl_dir: &Path,
    ext_dir: &Path,
) -> Vec<String> {
    let expanded = expand_args(raw_args);
    let (is_cdylib, filtered) = filter_args(arch, &expanded);

    let mut pre_args: Vec<String> = arch
        .static_driver_flags()
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    pre_args.push(arch.max_page_size_flag().to_string());
    pre_args.push("-Wl,--hash-style=sysv".to_string());

    if !has_lib_dir(&filtered, syl_dir) {
        pre_args.push(format!("-L{}", syl_dir.display()));
    }
    if !has_lib_dir(&filtered, ext_dir) {
        pre_args.push(format!("-L{}", ext_dir.display()));
    }

    let mut post_args: Vec<String> = Vec::new();
    if is_cdylib {
        if arch == Arch::X86_64 && !has_wl_shared(&filtered) {
            post_args.push("-Wl,-shared".to_string());
        }
        if !has_top_level_shared(&filtered) {
            post_args.push("-shared".to_string());
        }
        post_args.extend(
            ["-Wl,-Bdynamic", "-lm", "-ldsohandle", "-lcextern"]
                .into_iter()
                .map(str::to_string),
        );
    } else {
        post_args.extend(
            [
                "-Wl,-shared",
                "-shared",
                "-Wl,-Bdynamic",
                "-Wl,--no-as-needed",
                "-lvpmpdm",
                "-Wl,--as-needed",
                "-lm",
                "-ldsohandle",
                "-lcextern",
            ]
            .into_iter()
            .map(str::to_string),
        );
    }

    let mut final_args = Vec::with_capacity(pre_args.len() + filtered.len() + post_args.len());
    final_args.extend(pre_args);
    final_args.extend(filtered);
    final_args.extend(post_args);
    final_args
}

fn format_rsp_content(args: &[String]) -> String {
    let mut out = String::new();
    for a in args {
        out.push('"');
        for ch in a.chars() {
            match ch {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                _ => out.push(ch),
            }
        }
        out.push_str("\"\n");
    }
    out
}

fn create_temp_rsp(content: &str) -> Result<PathBuf, String> {
    let dir = env::temp_dir();
    let pid = std::process::id();
    for _ in 0..1024 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("sylixos-ld-{pid}-{seq}.rsp"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(content.as_bytes())
                    .map_err(|e| format!("error: failed to write {}: {e}", path.display()))?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("error: failed to create {}: {e}", path.display())),
        }
    }
    Err("error: failed to allocate temporary response file".to_string())
}

fn run_via_rsp(cc: &Path, final_args: &[String]) -> Result<i32, String> {
    let rsp_content = format_rsp_content(final_args);
    let rsp_path = create_temp_rsp(&rsp_content)?;
    let status = Command::new(cc)
        .arg(format!("@{}", rsp_path.display()))
        .status();
    let _ = fs::remove_file(&rsp_path);

    let status = status.map_err(|e| format!("error: failed to run {}: {e}", cc.display()))?;
    if let Some(code) = status.code() {
        Ok(code)
    } else if let Some(sig) = status.signal() {
        Ok(128 + sig)
    } else {
        Ok(1)
    }
}

fn run() -> Result<i32, String> {
    let mut args_iter = env::args();
    let argv0 = args_iter.next().unwrap_or_default();
    let raw_args: Vec<String> = args_iter.collect();

    let (arch, cli_args) = parse_arch_and_strip_flag(&argv0, &raw_args)?;
    let (syl_dir, ext_dir) = resolve_sylixos_base(arch)?;
    let cc = resolve_cc(arch)?;
    let final_args = build_final_args(arch, &cli_args, &syl_dir, &ext_dir);

    let total_len: usize = final_args.iter().map(|a| a.len() + 1).sum();
    if total_len < RSP_THRESHOLD_BYTES {
        let err = Command::new(&cc).args(&final_args).exec();
        return Err(format!("error: failed to exec {}: {err}", cc.display()));
    }

    run_via_rsp(&cc, &final_args)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(prefix: &str) -> Self {
            let pid = std::process::id();
            for _ in 0..1024 {
                let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
                let dir = env::temp_dir().join(format!("sylixos-ld-test-{prefix}-{pid}-{seq}"));
                if fs::create_dir(&dir).is_ok() {
                    return Self(dir);
                }
            }
            panic!("failed to create temp test dir");
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_dummy_elf(path: &Path, e_machine: u16) {
        let mut hdr = [0u8; 20];
        hdr[0..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
        hdr[4] = 2;
        hdr[5] = 1;
        hdr[18..20].copy_from_slice(&e_machine.to_le_bytes());
        fs::write(path, hdr).unwrap();
    }

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|v| (*v).to_string()).collect()
    }

    fn count_arg(args: &[String], needle: &str) -> usize {
        args.iter().filter(|a| a.as_str() == needle).count()
    }

    #[test]
    fn test_arch_dispatch_from_argv0_and_flag() {
        let (a, rest) = parse_arch_and_strip_flag("/opt/bin/aarch64-sylixos-rust-ld", &s(&["a.o"]))
            .unwrap();
        assert_eq!(a, Arch::Aarch64);
        assert_eq!(rest, s(&["a.o"]));

        let (a, rest) =
            parse_arch_and_strip_flag("x86_64-sylixos-rust-ld", &s(&["-o", "app"])).unwrap();
        assert_eq!(a, Arch::X86_64);
        assert_eq!(rest, s(&["-o", "app"]));

        let (a, rest) = parse_arch_and_strip_flag(
            "sylixos-rust-ld",
            &s(&["--arch=x86_64", "main.o"]),
        )
        .unwrap();
        assert_eq!(a, Arch::X86_64);
        assert_eq!(rest, s(&["main.o"]));

        let (a, rest) = parse_arch_and_strip_flag(
            "x86_64-sylixos-rust-ld",
            &s(&["--arch", "aarch64", "main.o"]),
        )
        .unwrap();
        assert_eq!(a, Arch::Aarch64);
        assert_eq!(rest, s(&["main.o"]));

        assert!(parse_arch_and_strip_flag("sylixos-rust-ld", &s(&["a.o"])).is_err());
        assert!(
            parse_arch_and_strip_flag("sylixos-rust-ld", &s(&["--arch=riscv64", "a.o"])).is_err()
        );
    }

    #[test]
    fn test_aarch64_app_vs_cdylib() {
        let syl = Path::new("/base/libsylixos/Release");
        let ext = Path::new("/base/libcextern/Release");

        let app = build_final_args(Arch::Aarch64, &s(&["main.o", "-o", "app"]), syl, ext);
        assert!(app.contains(&"-fPIC".to_string()));
        assert!(app.contains(&"-ffixed-x18".to_string()));
        assert!(app.contains(&"-mstrict-align".to_string()));
        assert!(app.contains(&"-mno-outline-atomics".to_string()));
        assert!(app.contains(&"-fno-short-enums".to_string()));
        assert!(app.contains(&"-fsigned-char".to_string()));
        assert!(app.contains(&"-Wl,-z,max-page-size=0x10000".to_string()));
        assert!(app.contains(&"-Wl,--hash-style=sysv".to_string()));
        assert!(app.contains(&"-L/base/libsylixos/Release".to_string()));
        assert!(app.contains(&"-L/base/libcextern/Release".to_string()));
        assert!(app.contains(&"-Wl,-shared".to_string()));
        assert!(app.contains(&"-shared".to_string()));
        assert!(app.contains(&"-Wl,--no-as-needed".to_string()));
        assert!(app.contains(&"-lvpmpdm".to_string()));
        assert!(app.contains(&"-lcextern".to_string()));

        let cdylib = build_final_args(
            Arch::Aarch64,
            &s(&["-shared", "lib.o", "-o", "libfoo.so"]),
            syl,
            ext,
        );
        assert!(cdylib.contains(&"-shared".to_string()));
        assert!(!cdylib.contains(&"-lvpmpdm".to_string()));
        assert!(!cdylib.contains(&"-Wl,--no-as-needed".to_string()));
        assert!(cdylib.contains(&"-ldsohandle".to_string()));
        assert!(cdylib.contains(&"-lcextern".to_string()));
    }

    #[test]
    fn test_x86_64_app_vs_cdylib() {
        let syl = Path::new("/base/libsylixos/build/X86_64/Release");
        let ext = Path::new("/base/libcextern/build/X86_64/Release");

        let app = build_final_args(Arch::X86_64, &s(&["main.o", "-o", "app"]), syl, ext);
        assert!(app.contains(&"-fPIC".to_string()));
        assert!(app.contains(&"-m64".to_string()));
        assert!(app.contains(&"-mno-red-zone".to_string()));
        assert!(app.contains(&"-mlong-double-64".to_string()));
        assert!(app.contains(&"-fno-omit-frame-pointer".to_string()));
        assert!(app.contains(&"-fno-short-enums".to_string()));
        assert!(app.contains(&"-fsigned-char".to_string()));
        assert!(app.contains(&"-Wl,-z,max-page-size=0x1000".to_string()));
        assert!(app.contains(&"-Wl,--hash-style=sysv".to_string()));
        assert!(app.contains(&"-lvpmpdm".to_string()));

        let cdylib = build_final_args(
            Arch::X86_64,
            &s(&["-shared", "lib.o", "-o", "libfoo.so"]),
            syl,
            ext,
        );
        assert!(cdylib.contains(&"-Wl,-shared".to_string()));
        assert!(cdylib.contains(&"-shared".to_string()));
        assert!(!cdylib.contains(&"-lvpmpdm".to_string()));
        assert!(cdylib.contains(&"-lcextern".to_string()));
    }

    #[test]
    fn test_strip_disallowed_flags_and_rpath_variants() {
        let syl = Path::new("/base/libsylixos/Release");
        let ext = Path::new("/base/libcextern/Release");

        let raw = s(&[
            "-pie",
            "-static-pie",
            "--eh-frame-hdr",
            "-Wl,--eh-frame-hdr,-z,relro,-z,now,--hash-style=gnu,--as-needed",
            "-z",
            "relro",
            "-z",
            "now",
            "-zrelro",
            "-znow",
            "-z",
            "max-page-size=4096",
            "-zmax-page-size=8192",
            "-Wl,-zmax-page-size=4096,-z,noexecstack",
            "--hash-style=both",
            "-lpthread",
            "-pthread",
            "-ldl",
            "-lrt",
            "-lutil",
            "-lgcc_s",
            "-lunwind",
            "-l",
            "pthread",
            "-l",
            "m",
            "-Wl,-l,dl,-l,z",
            "-rpath",
            "/tmp/lib1",
            "-rpath=/tmp/lib2",
            "--rpath",
            "/tmp/lib3",
            "--rpath=/tmp/lib4",
            "-Wl,-rpath,/tmp/lib5",
            "-Wl,-rpath=/tmp/lib6",
            "-Wl,-rpath",
            "-Wl,/tmp/lib7",
            "-Wl,--enable-new-dtags,--disable-new-dtags,--gc-sections",
            "--enable-new-dtags",
            "--disable-new-dtags",
            "-Wl,-rpath-link,/keep/this",
            "main.o",
        ]);

        let out = build_final_args(Arch::Aarch64, &raw, syl, ext);
        let joined = out.join(" ");

        for forbidden in [
            "-pie",
            "-static-pie",
            "--eh-frame-hdr",
            "relro",
            "-znow",
            "--hash-style=gnu",
            "--hash-style=both",
            "-lpthread",
            "-pthread",
            "-ldl",
            "-lrt",
            "-lutil",
            "-lgcc_s",
            "-lunwind",
            "/tmp/lib1",
            "/tmp/lib2",
            "/tmp/lib3",
            "/tmp/lib4",
            "/tmp/lib5",
            "/tmp/lib6",
            "/tmp/lib7",
            "--enable-new-dtags",
            "--disable-new-dtags",
            "max-page-size=4096",
            "max-page-size=8192",
        ] {
            assert!(
                !joined.contains(forbidden),
                "forbidden token '{forbidden}' leaked into: {joined}"
            );
        }

        assert!(out.contains(&"-Wl,--as-needed".to_string()));
        assert!(out.contains(&"-Wl,-z,noexecstack".to_string()));
        assert!(out.contains(&"-Wl,-l,z".to_string()));
        assert!(out.contains(&"-Wl,--gc-sections".to_string()));
        assert!(out.contains(&"-Wl,-rpath-link,/keep/this".to_string()));
        assert!(out.contains(&"main.o".to_string()));
        assert_eq!(count_arg(&out, "-Wl,-z,max-page-size=0x10000"), 1);
        assert_eq!(count_arg(&out, "-Wl,--hash-style=sysv"), 1);
    }

    #[test]
    fn test_version_script_anonymous_kept_named_stripped() {
        let tmp = TempDirGuard::new("verscript");
        let anon = tmp.path().join("anon.ver");
        let named = tmp.path().join("named.ver");
        let missing = tmp.path().join("missing.ver");

        fs::write(&anon, "/* header */\n// line\n  { global: foo; local: *; };\n").unwrap();
        fs::write(&named, "/* header */\nSYM_1.0 { global: foo; local: *; };\n").unwrap();

        let anon_s = anon.to_str().unwrap();
        let named_s = named.to_str().unwrap();
        let missing_s = missing.to_str().unwrap();

        let syl = Path::new("/base/libsylixos/Release");
        let ext = Path::new("/base/libcextern/Release");

        let raw = vec![
            format!("-Wl,--version-script={anon_s}"),
            format!("-Wl,--version-script={named_s}"),
            "-Wl,--version-script".to_string(),
            format!("-Wl,{anon_s}"),
            "-Wl,--version-script".to_string(),
            format!("-Wl,{named_s}"),
            format!("--version-script={anon_s}"),
            format!("--version-script={named_s}"),
            "--version-script".to_string(),
            anon_s.to_string(),
            "--version-script".to_string(),
            missing_s.to_string(),
            "obj.o".to_string(),
        ];

        let out = build_final_args(Arch::Aarch64, &raw, syl, ext);
        let joined = out.join(" ");

        assert!(out.contains(&format!("-Wl,--version-script={anon_s}")));
        assert!(out.contains(&format!("-Wl,--version-script,{anon_s}")));
        assert!(out.contains(&format!("--version-script={anon_s}")));
        assert!(out.windows(2).any(|w| w[0] == "--version-script" && w[1] == anon_s));
        assert!(!joined.contains(named_s));
        assert!(!joined.contains(missing_s));
    }

    #[test]
    fn test_rsp_expand_and_format_roundtrip() {
        let tmp = TempDirGuard::new("rsp");
        let inner = tmp.path().join("inner.rsp");
        let outer = tmp.path().join("outer.rsp");

        fs::write(&inner, "\"path with spaces/a.o\" -Wl,-rpath,/bad/dir -pie\n").unwrap();
        fs::write(
            &outer,
            format!("@{} '-Wl,--gc-sections' main.o\n", inner.display()),
        )
        .unwrap();

        let syl = Path::new("/base/libsylixos/Release");
        let ext = Path::new("/base/libcextern/Release");
        let out = build_final_args(
            Arch::Aarch64,
            &[format!("@{}", outer.display())],
            syl,
            ext,
        );

        assert!(out.contains(&"path with spaces/a.o".to_string()));
        assert!(out.contains(&"-Wl,--gc-sections".to_string()));
        assert!(out.contains(&"main.o".to_string()));
        assert!(!out.iter().any(|a| a.contains("/bad/dir")));
        assert!(!out.contains(&"-pie".to_string()));

        let formatted = format_rsp_content(&s(&["a b", "c\"d\\e"]));
        let reparsed = shlex_split_posix(&formatted).unwrap();
        assert_eq!(reparsed, s(&["a b", "c\"d\\e"]));
    }

    #[test]
    fn test_static_abi_flags_idempotent() {
        let syl = Path::new("/base/libsylixos/Release");
        let ext = Path::new("/base/libcextern/Release");

        let pre_from_rustc = s(&[
            "-fPIC",
            "-ffixed-x18",
            "-mstrict-align",
            "-mno-outline-atomics",
            "-fno-short-enums",
            "-fsigned-char",
            "-Wl,--hash-style=sysv",
            "-Wl,-z,max-page-size=0x10000",
            "-fPIC",
            "-ffixed-x18",
            "-L/base/libsylixos/Release",
            "-L/base/libcextern/Release",
            "main.o",
        ]);
        let out = build_final_args(Arch::Aarch64, &pre_from_rustc, syl, ext);
        for flag in [
            "-fPIC",
            "-ffixed-x18",
            "-mstrict-align",
            "-mno-outline-atomics",
            "-fno-short-enums",
            "-fsigned-char",
            "-Wl,--hash-style=sysv",
            "-Wl,-z,max-page-size=0x10000",
            "-L/base/libsylixos/Release",
            "-L/base/libcextern/Release",
        ] {
            assert_eq!(count_arg(&out, flag), 1, "expected 1 occurrence of {flag} in {out:?}");
        }

        let x86_pre = s(&[
            "-fPIC",
            "-m64",
            "-mno-red-zone",
            "-mlong-double-64",
            "-fno-omit-frame-pointer",
            "-fno-short-enums",
            "-fsigned-char",
            "-Wl,--hash-style=sysv",
            "-Wl,-z,max-page-size=0x1000",
            "main.o",
        ]);
        let x86_out = build_final_args(Arch::X86_64, &x86_pre, syl, ext);
        for flag in [
            "-fPIC",
            "-m64",
            "-mno-red-zone",
            "-mlong-double-64",
            "-fno-omit-frame-pointer",
            "-fno-short-enums",
            "-fsigned-char",
            "-Wl,--hash-style=sysv",
            "-Wl,-z,max-page-size=0x1000",
        ] {
            assert_eq!(
                count_arg(&x86_out, flag),
                1,
                "expected 1 occurrence of {flag} in {x86_out:?}"
            );
        }
    }

    #[test]
    fn test_base_and_cc_resolution() {
        let tmp = TempDirGuard::new("base");
        let a64_syl = tmp.path().join("libsylixos/Release");
        let a64_ext = tmp.path().join("libcextern/Release");
        let x64_syl = tmp.path().join("libsylixos/build/X86_64/Release");
        let x64_ext = tmp.path().join("libcextern/build/X86_64/Release");
        fs::create_dir_all(&a64_syl).unwrap();
        fs::create_dir_all(&a64_ext).unwrap();
        fs::create_dir_all(&x64_syl).unwrap();
        fs::create_dir_all(&x64_ext).unwrap();

        write_dummy_elf(&a64_syl.join("libvpmpdm.so"), 183);
        write_dummy_elf(&a64_ext.join("libcextern.so"), 183);
        write_dummy_elf(&x64_syl.join("libvpmpdm.so"), 62);
        write_dummy_elf(&x64_ext.join("libcextern.so"), 62);

        let (s1, e1) = resolve_sylixos_base_from_dir(tmp.path(), Arch::Aarch64).unwrap();
        assert_eq!(s1, a64_syl);
        assert_eq!(e1, a64_ext);

        let (s2, e2) = resolve_sylixos_base_from_dir(tmp.path(), Arch::X86_64).unwrap();
        assert_eq!(s2, x64_syl);
        assert_eq!(e2, x64_ext);

        let fake_cc = tmp.path().join("my-gcc");
        fs::write(&fake_cc, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&fake_cc, fs::Permissions::from_mode(0o755)).unwrap();

        let resolved = resolve_cc_with_env(
            Arch::Aarch64,
            Some(fake_cc.to_str().unwrap()),
            None,
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert_eq!(resolved, fake_cc);

        let resolved_by_path = resolve_cc_with_env(
            Arch::Aarch64,
            Some("my-gcc"),
            Some(tmp.path().to_str().unwrap()),
            Path::new("/nonexistent"),
        )
        .unwrap();
        assert_eq!(resolved_by_path, fake_cc);

        let fallback_only = resolve_cc_with_env(Arch::Aarch64, None, Some(""), &fake_cc).unwrap();
        assert_eq!(fallback_only, fake_cc);

        assert!(
            resolve_cc_with_env(
                Arch::Aarch64,
                Some("/nonexistent/gcc"),
                None,
                &fake_cc
            )
            .is_err()
        );
    }

    #[test]
    fn test_run_via_rsp_writes_and_cleans_up() {
        let tmp = TempDirGuard::new("rspexec");
        let dump = tmp.path().join("rsp_dump.txt");
        let seen_path = tmp.path().join("rsp_path.txt");
        let mock_cc = tmp.path().join("mock-cc");
        let script = format!(
            "#!/bin/sh\narg=\"$1\"\np=\"${{arg#@}}\"\nprintf '%s' \"$p\" > \"{}\"\ncat \"$p\" > \"{}\"\nexit 0\n",
            seen_path.display(),
            dump.display()
        );
        fs::write(&mock_cc, script).unwrap();
        fs::set_permissions(&mock_cc, fs::Permissions::from_mode(0o755)).unwrap();

        let args = s(&["-fPIC", "dir with space/a.o", "-o", "out.elf"]);
        let code = run_via_rsp(&mock_cc, &args).unwrap();
        assert_eq!(code, 0);

        let rsp_file_str = fs::read_to_string(&seen_path).unwrap();
        assert!(!Path::new(&rsp_file_str).exists());
        let dumped = fs::read_to_string(&dump).unwrap();
        assert_eq!(shlex_split_posix(&dumped).unwrap(), args);
    }

    #[test]
    fn test_wrong_machine_rejected_and_rsp_edge_cases() {
        let tmp = TempDirGuard::new("edges");
        let syl = tmp.path().join("libsylixos/Release");
        let ext = tmp.path().join("libcextern/Release");
        fs::create_dir_all(&syl).unwrap();
        fs::create_dir_all(&ext).unwrap();
        write_dummy_elf(&syl.join("libvpmpdm.so"), 62);
        write_dummy_elf(&ext.join("libcextern.so"), 62);

        assert!(resolve_sylixos_base_from_dir(tmp.path(), Arch::Aarch64).is_err());
        assert!(resolve_sylixos_base_from_dir(tmp.path(), Arch::X86_64).is_ok());

        let broken_rsp = tmp.path().join("broken.rsp");
        fs::write(&broken_rsp, "\"unterminated -pie main.o").unwrap();
        let expanded = expand_args(&[format!("@{}", broken_rsp.display())]);
        assert!(expanded.contains(&"main.o".to_string()));

        let loop_rsp = tmp.path().join("loop.rsp");
        fs::write(&loop_rsp, format!("@{} done.o", loop_rsp.display())).unwrap();
        let loop_expanded = expand_args(&[format!("@{}", loop_rsp.display())]);
        assert!(loop_expanded.contains(&"done.o".to_string()));
    }
}
