#!/usr/bin/env python3
import argparse
import os
import re
import shutil
import subprocess
import sys

sys.dont_write_bytecode = True


ARCH_CONFIGS = {
    "aarch64": {
        "target": "aarch64-unknown-sylixos",
        "toolchain_bin": "/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin",
        "prefix": "aarch64-sylixos-elf",
        "cc_env": "SYLIXOS_CC",
        "machine_re": r"Machine:\s+AArch64\b",
        "min_load_align": 0x10000,
        "e_machine": 183,
    },
    "x86_64": {
        "target": "x86_64-unknown-sylixos",
        "toolchain_bin": "/opt/acoinfo/realevo-stream/compiler/x86_64-sylixos-toolchain/bin",
        "prefix": "x86_64-sylixos-elf",
        "cc_env": "SYLIXOS_X86_64_CC",
        "machine_re": r"Machine:\s+Advanced Micro Devices X86-64\b",
        "min_load_align": 0x1000,
        "e_machine": 62,
    },
}

CRT_WEAK_EXACT = {
    "__register_frame_info",
    "__deregister_frame_info",
    "_Jv_RegisterClasses",
    "__gmon_start__",
}

CDYLIB_HOST_VPMPDM_SYMS = {
    "__gnu_unwind_object_mutex",
    "__gnu_unwind_seen_objects",
    "__gnu_unwind_unseen_objects",
    "environ",
}

FORBIDDEN_VIS = {"HIDDEN", "INTERNAL"}

DEFAULT_NEEDED_APP = {"libvpmpdm.so", "libcextern.so"}
DEFAULT_NEEDED_CDYLIB = {"libcextern.so"}

EL0_TRAP_MRS_BASES = {
    0xD5380600: "id_aa64isar0_el1",
    0xD5380400: "id_aa64pfr0_el1",
}

INLINE_LSE_RE = re.compile(
    r"^(?:cas(?:a|l|al)?(?:b|h)?|casp(?:a|l|al)?|swp(?:a|l|al)?(?:b|h)?|"
    r"(?:ld|st)(?:add|clr|eor|set|smax|smin|umax|umin)(?:a|l|al)?(?:b|h)?)$"
)

OUTLINE_LSE_RE = re.compile(r"__aarch64_(cas|swp|ldadd|ldclr|ldset|ldeor)[0-9_a-z]*")

HOST_PATH_BYTES_RE = re.compile(rb"/(?:home|Users)/[A-Za-z0-9._-]+(?:/[^\x00\s\"'<>]{1,120})?")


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


def resolve_tool(name, arch_cfg, explicit_path="", toolchain_bin=""):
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
    env_cc = os.environ.get(arch_cfg["cc_env"], "").strip()
    if env_cc:
        cc_path = env_cc if os.sep in env_cc else (shutil.which(env_cc) or "")
        if cc_path:
            search_dirs.append(os.path.dirname(os.path.abspath(cc_path)))

    for directory in search_dirs:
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
        f"or pass --toolchain-bin / --readelf / --objdump\n"
    )
    sys.exit(1)


def resolve_bases(args):
    bases = []
    explicit = bool(args.base or args.base365 or args.base390)
    if explicit:
        if args.base365:
            bases.append(args.base365)
        if args.base390:
            bases.append(args.base390)
        if args.base:
            bases.extend(args.base)
    else:
        env365 = os.environ.get("SYLIXOS_BASE365", "").strip()
        env390 = os.environ.get("SYLIXOS_BASE390", "").strip()
        if args.arch == "x86_64":
            env_x86 = os.environ.get("SYLIXOS_X86_64_BASE", "").strip()
            if env_x86:
                bases.append(env_x86)
        elif env365 or env390:
            if env365:
                bases.append(env365)
            if env390:
                bases.append(env390)
        if not bases:
            env_base = os.environ.get("SYLIXOS_BASE", "").strip()
            if env_base:
                bases.append(env_base)

    deduped = []
    seen = set()
    for b in bases:
        norm = os.path.normpath(b)
        if norm not in seen:
            seen.add(norm)
            deduped.append(b)

    if not deduped:
        sys.stderr.write(
            "error: no SylixOS Base directory specified\n"
            "hint: set SYLIXOS_BASE (or SYLIXOS_BASE365 / SYLIXOS_BASE390 / SYLIXOS_X86_64_BASE), "
            "or pass --base <path> / --base365 <path> --base390 <path>\n"
        )
        sys.exit(1)

    for b in deduped:
        if not os.path.isdir(b):
            sys.stderr.write(f"error: SylixOS Base directory does not exist: {b}\n")
            sys.exit(1)

    return deduped


def resolve_base_dirs(base, arch):
    if arch == "x86_64":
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
    expected_machine = ARCH_CONFIGS[arch]["e_machine"]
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
    raise RuntimeError(f"cannot locate {arch} Release symbol.c/libvpmpdm.so/libcextern.so in {base}")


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
                and vis not in FORBIDDEN_VIS
                and name
            ):
                syms.setdefault(name, set()).add(sym_type)
    return syms


def read_soname(readelf, so_path):
    out = subprocess.check_output([readelf, "-dW", so_path], text=True, errors="replace")
    for line in out.splitlines():
        m = re.search(r"\(SONAME\)\s+Library soname:\s+\[([^\]]+)\]", line)
        if m:
            return m.group(1)
    return os.path.basename(so_path)


def merge_type_maps(maps):
    merged = {}
    for mp in maps:
        for name, types in mp.items():
            merged.setdefault(name, set()).update(types)
    return merged


def intersect_type_maps(map_a, map_b):
    out = {}
    for name in set(map_a) & set(map_b):
        inter = map_a[name] & map_b[name]
        out[name] = inter if inter else (map_a[name] | map_b[name])
    return out


def load_base_symbols(readelf, base_path, arch):
    syl_dir, ext_dir = resolve_base_dirs(base_path, arch)
    with open(os.path.join(syl_dir, "symbol.c"), "r", encoding="utf-8", errors="replace") as f:
        sym_c_text = f.read()
    sym_c = {}
    for m in re.finditer(r"^\s*SYMBOL_ITEM_(\w+)\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", sym_c_text, re.M):
        kind, name = m.group(1), m.group(2)
        if kind == "FUNC":
            sym_c.setdefault(name, set()).add("FUNC")
        elif kind == "OBJ":
            sym_c.setdefault(name, set()).add("OBJECT")
        else:
            sym_c.setdefault(name, set()).add("NOTYPE")
    sym_vp = read_dynsym_defined(readelf, os.path.join(syl_dir, "libvpmpdm.so"))
    sym_ext = read_dynsym_defined(readelf, os.path.join(ext_dir, "libcextern.so"))
    vp_host_hooks = {k: v for k, v in sym_vp.items() if k in CDYLIB_HOST_VPMPDM_SYMS}
    app_map = merge_type_maps([sym_c, sym_ext, sym_vp])
    cdylib_map = merge_type_maps([sym_c, sym_ext, vp_host_hooks])
    return {
        "sym_c": sym_c,
        "libcextern": sym_ext,
        "libvpmpdm": sym_vp,
        "app": app_map,
        "cdylib": cdylib_map,
    }


def collect_extra_libs(readelf, extra_libs, sysroot, arch_cfg):
    so_paths = []
    seen = set()

    def add_so(p):
        norm = os.path.abspath(p)
        if norm not in seen:
            seen.add(norm)
            so_paths.append(norm)

    for item in extra_libs:
        if os.path.isfile(item):
            add_so(item)
        elif os.path.isdir(item):
            for entry in sorted(os.listdir(item)):
                if ".so" in entry:
                    cand = os.path.join(item, entry)
                    if os.path.isfile(cand) and elf_matches_machine(cand, arch_cfg["e_machine"]):
                        add_so(cand)
        else:
            raise RuntimeError(f"--extra-lib path does not exist: {item}")

    if sysroot:
        if not os.path.isdir(sysroot):
            raise RuntimeError(f"--sysroot directory does not exist: {sysroot}")
        target = arch_cfg["target"]
        cand_dirs = [
            os.path.join(sysroot, "lib", "rustlib", target, "lib"),
            os.path.join(sysroot, target, "lib"),
            sysroot,
        ]
        found_dir = None
        for d in cand_dirs:
            if os.path.isdir(d):
                found_dir = d
                for entry in sorted(os.listdir(d)):
                    if ".so" in entry:
                        cand = os.path.join(d, entry)
                        if os.path.isfile(cand) and elf_matches_machine(cand, arch_cfg["e_machine"]):
                            add_so(cand)
                if found_dir != sysroot:
                    break

    extra_needed = set()
    extra_syms = {}
    for so in so_paths:
        if not elf_matches_machine(so, arch_cfg["e_machine"]):
            raise RuntimeError(f"extra library arch mismatch for {arch_cfg['target']}: {so}")
        soname = read_soname(readelf, so)
        extra_needed.add(soname)
        extra_needed.add(os.path.basename(so))
        defined = read_dynsym_defined(readelf, so)
        for name, types in defined.items():
            extra_syms.setdefault(name, set()).update(types)
    return extra_needed, extra_syms


def check_elf_header(readelf, path, arch_cfg):
    out = subprocess.check_output([readelf, "-h", path], text=True, errors="replace")
    errors = []
    checks = {
        "Class": r"Class:\s+ELF64\b",
        "Data": r"Data:\s+2's complement,\s+little endian\b",
        "Machine": arch_cfg["machine_re"],
        "Type": r"Type:\s+DYN\b",
    }
    for key, pat in checks.items():
        if not re.search(pat, out):
            errors.append(f"ELF header check failed for {key}")
    return errors


def check_program_headers(readelf, path, arch_cfg):
    out = subprocess.check_output([readelf, "-lW", path], text=True, errors="replace")
    errors = []
    min_align = arch_cfg["min_load_align"]
    for line in out.splitlines():
        s = line.strip()
        if s.startswith("GNU_RELRO"):
            errors.append("forbidden PT_GNU_RELRO program header present")
        elif s.startswith("GNU_EH_FRAME"):
            errors.append("forbidden PT_GNU_EH_FRAME program header present")
        elif s.startswith("TLS"):
            errors.append("forbidden PT_TLS program header present (target uses emulated TLS)")
        elif s.startswith("INTERP"):
            errors.append("forbidden PT_INTERP program header present")
        elif s.startswith("GNU_STACK"):
            parts = s.split()
            flags_str = "".join(parts[6:-1]) if len(parts) >= 8 else ""
            if "E" in flags_str:
                errors.append(f"forbidden executable PT_GNU_STACK program header ({flags_str})")
        elif s.startswith("LOAD"):
            parts = s.split()
            align_str = parts[-1]
            try:
                align = int(align_str, 16) if align_str.startswith("0x") else int(align_str)
                if align < min_align:
                    errors.append(f"PT_LOAD alignment {align_str} < {hex(min_align)}")
            except ValueError:
                errors.append(f"failed to parse PT_LOAD alignment: {s}")
    return errors


def check_sections(readelf, path):
    out = subprocess.check_output([readelf, "-SW", path], text=True, errors="replace")
    errors = []
    for line in out.splitlines():
        m = re.search(r"\[\s*\d+\]\s+(\S+)", line)
        if not m:
            continue
        sec = m.group(1)
        if sec == ".eh_frame_hdr":
            errors.append("forbidden .eh_frame_hdr section present")
        if sec.startswith(".gnu.version"):
            errors.append(f"forbidden section {sec} present")
    return errors


def check_dynamic(readelf, path):
    out = subprocess.check_output([readelf, "-dW", path], text=True, errors="replace")
    errors = []
    tags = set()
    needed = []
    for line in out.splitlines():
        m_tag = re.search(r"\(([A-Z0-9_]+)\)", line)
        if m_tag:
            tags.add(m_tag.group(1))
        m_need = re.search(r"\(NEEDED\)\s+Shared library:\s+\[([^\]]+)\]", line)
        if m_need:
            needed.append(m_need.group(1))

    if "HASH" not in tags:
        errors.append("missing DT_HASH dynamic tag")
    if "GNU_HASH" in tags:
        errors.append("forbidden DT_GNU_HASH dynamic tag present")
    if "RPATH" in tags:
        errors.append("forbidden DT_RPATH dynamic tag present")
    if "RUNPATH" in tags:
        errors.append("forbidden DT_RUNPATH dynamic tag present")
    for ver_tag in ("VERSYM", "VERDEF", "VERDEFNUM", "VERNEED", "VERNEEDNUM"):
        if ver_tag in tags:
            errors.append(f"forbidden DT_{ver_tag} dynamic tag present")
    return errors, needed


def check_disassembly(objdump, path, arch, allow_lse=False):
    if arch != "aarch64":
        return []
    out = subprocess.check_output([objdump, "-d", path], text=True, errors="replace")
    errors = []
    insn_re = re.compile(r"^\s*[0-9a-fA-F]+:\s+([0-9a-fA-F]+)\s+(.*)$")
    x18_re = re.compile(r"\b[xw]18\b", re.IGNORECASE)

    for line in out.splitlines():
        m = insn_re.match(line)
        if not m:
            continue
        word_hex = m.group(1)
        raw_insn = m.group(2)
        if not allow_lse and OUTLINE_LSE_RE.search(raw_insn):
            errors.append(f"forbidden LSE outline-atomic reference in disassembly: {line.strip()}")
            if len(errors) >= 10:
                break
        cleaned = re.sub(r"<[^>]*>", "", raw_insn)
        cleaned = re.sub(r"//.*", "", cleaned)
        tokens = cleaned.split()
        mnemonic = tokens[0].lower() if tokens else ""
        if not allow_lse and mnemonic and INLINE_LSE_RE.match(mnemonic):
            errors.append(f"forbidden inline ARMv8.1 LSE instruction '{mnemonic}' in disassembly: {line.strip()}")
            if len(errors) >= 10:
                break
        if x18_re.search(cleaned):
            errors.append(f"forbidden x18/w18 register operand in disassembly: {line.strip()}")
            if len(errors) >= 10:
                break
        if len(word_hex) == 8 and mnemonic == "mrs":
            word_val = int(word_hex, 16)
            base_word = word_val & 0xFFFFFFE0
            if base_word in EL0_TRAP_MRS_BASES and word_val != base_word:
                sysreg = EL0_TRAP_MRS_BASES[base_word]
                errors.append(
                    f"forbidden unpinned mrs for {sysreg} (0x{word_hex.lower()}): {line.strip()}; "
                    f'pin output to out("x0") so ECS 3.9.0+ SRTP archSrtpEL0TrapHandle matches 0x{base_word:08x}'
                )
                if len(errors) >= 10:
                    break
    return errors


def check_undefined_symbols(readelf, path, allowed_map, vpmpdm_only_syms, effective_mode, arch, allow_lse=False):
    out = subprocess.check_output([readelf, "-W", "--dyn-syms", path], text=True, errors="replace")
    errors = []
    seen = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 8 or not parts[0].endswith(":"):
            continue
        sym_type = parts[3]
        bind = parts[4]
        ndx = parts[6]
        name = parts[7].split("@")[0]
        if ndx != "UND" or not name or name in seen:
            continue
        seen.add(name)
        if arch == "aarch64" and not allow_lse and OUTLINE_LSE_RE.match(name):
            errors.append(f"forbidden LSE outline-atomic undefined symbol: {name}")
            continue
        if bind == "LOCAL":
            continue
        if bind == "WEAK" and (name in CRT_WEAK_EXACT or name.startswith("_ITM_")):
            continue
        if name not in allowed_map:
            if effective_mode == "cdylib" and name in vpmpdm_only_syms:
                errors.append(
                    f"undefined dynamic symbol provided only by libvpmpdm.so (forbidden in cdylib): {name}"
                )
            else:
                errors.append(f"undefined dynamic symbol not in allowed baseline ({bind}): {name}")
            continue
        base_types = allowed_map[name]
        if sym_type in ("FUNC", "OBJECT") and base_types and "NOTYPE" not in base_types and sym_type not in base_types:
            errors.append(
                f"undefined dynamic symbol type mismatch for {name}: expected {sym_type}, baseline has {sorted(base_types)}"
            )
    return errors


def check_host_paths(path):
    errors = []
    try:
        data = open(path, "rb").read()
    except OSError as exc:
        return [f"failed to read ELF for host path scan: {exc}"]
    hits = []
    seen = set()
    for m in HOST_PATH_BYTES_RE.finditer(data):
        val = m.group(0).decode("utf-8", errors="replace")
        if val not in seen:
            seen.add(val)
            hits.append(val)
            if len(hits) >= 5:
                break
    for h in hits:
        errors.append(f"forbidden host path string in release ELF: {h}")
    return errors


def infer_mode(readelf, path, needed):
    if "libvpmpdm.so" in needed:
        return "app"
    out = subprocess.check_output([readelf, "-W", "--dyn-syms", path], text=True, errors="replace")
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 8 and parts[0].endswith(":"):
            if parts[6] != "UND" and parts[7].split("@")[0] == "main":
                return "app"
    return "cdylib"


def check_one(
    readelf,
    objdump,
    path,
    mode,
    baseline,
    extra_needed,
    extra_syms,
    arch,
    arch_cfg,
    allow_lse=False,
    strict_release=False,
):
    if not os.path.isfile(path):
        return [f"file not found: {path}"], None

    errors = []
    errors.extend(check_elf_header(readelf, path, arch_cfg))
    errors.extend(check_program_headers(readelf, path, arch_cfg))
    errors.extend(check_sections(readelf, path))
    dyn_errors, needed = check_dynamic(readelf, path)
    errors.extend(dyn_errors)

    effective_mode = infer_mode(readelf, path, needed) if mode == "auto" else mode
    if effective_mode == "app":
        if "libvpmpdm.so" not in needed:
            errors.append("app ELF missing required DT_NEEDED libvpmpdm.so")
        allowed_needed = DEFAULT_NEEDED_APP | extra_needed
        allowed_map = merge_type_maps([baseline["app"], extra_syms])
    else:
        if "libvpmpdm.so" in needed:
            errors.append("cdylib ELF must NOT have DT_NEEDED libvpmpdm.so")
        allowed_needed = (DEFAULT_NEEDED_CDYLIB | extra_needed) - {"libvpmpdm.so"}
        allowed_map = merge_type_maps([baseline["cdylib"], extra_syms])

    for lib in needed:
        if lib not in allowed_needed:
            hint = ""
            if lib.startswith("libstd-") and lib.endswith(".so"):
                hint = " (pass --sysroot <toolchain> or --extra-lib <libstd.so> for prefer-dynamic)"
            errors.append(f"forbidden non-whitelist DT_NEEDED: {lib}{hint}")

    vpmpdm_only = set(baseline["app"]) - set(baseline["cdylib"])
    errors.extend(check_disassembly(objdump, path, arch, allow_lse=allow_lse))
    errors.extend(
        check_undefined_symbols(
            readelf,
            path,
            allowed_map,
            vpmpdm_only,
            effective_mode,
            arch,
            allow_lse=allow_lse,
        )
    )
    if strict_release:
        errors.extend(check_host_paths(path))
    return errors, (effective_mode, needed, len(allowed_map))


def main():
    parser = argparse.ArgumentParser(prog="check-elf.py")
    parser.add_argument("--arch", choices=["aarch64", "x86_64"], default="aarch64")
    parser.add_argument("--mode", choices=["app", "cdylib", "auto"], default="auto")
    parser.add_argument("--base", action="append", default=[])
    parser.add_argument("--base365", default="")
    parser.add_argument("--base390", default="")
    parser.add_argument("--extra-lib", action="append", default=[])
    parser.add_argument("--sysroot", default="")
    parser.add_argument("--allow-lse", action="store_true")
    parser.add_argument("--strict-release", action="store_true")
    parser.add_argument("--toolchain-bin", default="")
    parser.add_argument("--readelf", default="")
    parser.add_argument("--objdump", default="")
    parser.add_argument("elfs", nargs="+")
    args = parser.parse_args()

    arch_cfg = ARCH_CONFIGS[args.arch]
    prefix = arch_cfg["prefix"]
    bases = resolve_bases(args)
    readelf = resolve_tool(f"{prefix}-readelf", arch_cfg, args.readelf, args.toolchain_bin)
    objdump = resolve_tool(f"{prefix}-objdump", arch_cfg, args.objdump, args.toolchain_bin)

    baseline = None
    for b in bases:
        try:
            syms = load_base_symbols(readelf, b, args.arch)
        except RuntimeError as exc:
            sys.stderr.write(f"error: {exc}\n")
            sys.exit(1)
        if baseline is None:
            baseline = syms
        else:
            baseline = {
                "sym_c": intersect_type_maps(baseline["sym_c"], syms["sym_c"]),
                "libcextern": intersect_type_maps(baseline["libcextern"], syms["libcextern"]),
                "libvpmpdm": intersect_type_maps(baseline["libvpmpdm"], syms["libvpmpdm"]),
                "app": intersect_type_maps(baseline["app"], syms["app"]),
                "cdylib": intersect_type_maps(baseline["cdylib"], syms["cdylib"]),
            }

    try:
        extra_needed, extra_syms = collect_extra_libs(readelf, args.extra_lib, args.sysroot, arch_cfg)
    except RuntimeError as exc:
        sys.stderr.write(f"error: {exc}\n")
        sys.exit(1)

    failed = False
    for path in args.elfs:
        errors, info = check_one(
            readelf,
            objdump,
            path,
            args.mode,
            baseline,
            extra_needed,
            extra_syms,
            args.arch,
            arch_cfg,
            allow_lse=args.allow_lse,
            strict_release=args.strict_release,
        )
        if errors:
            failed = True
            sys.stderr.write(f"FAIL {path}:\n")
            for err in errors:
                sys.stderr.write(f"  - {err}\n")
        else:
            mode_str, needed, sym_count = info
            print(
                f"PASS {path} (mode={mode_str}, needed={needed}, bases={len(bases)}, baseline_syms={sym_count})"
            )

    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
