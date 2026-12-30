#!/usr/bin/env python3
import argparse
import os
import re
import shutil
import subprocess
import sys


SYSTEM_TOOLCHAIN_BIN = "/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin"

CRT_WEAK_EXACT = {
    "__register_frame_info",
    "__deregister_frame_info",
    "_Jv_RegisterClasses",
    "__gmon_start__",
}


def resolve_tool(name, explicit_path="", toolchain_bin=""):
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
    env_cc = os.environ.get("SYLIXOS_CC", "").strip()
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

    candidate = os.path.join(SYSTEM_TOOLCHAIN_BIN, name)
    if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
        return candidate

    sys.stderr.write(
        f"error: tool not found: {name}\n"
        f"hint: add aarch64-sylixos-elf-* to PATH, set SYLIXOS_TOOLCHAIN_BIN / SYLIXOS_CC, "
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
            "hint: set SYLIXOS_BASE (or SYLIXOS_BASE365 / SYLIXOS_BASE390), "
            "or pass --base <path> / --base365 <path> --base390 <path>\n"
        )
        sys.exit(1)

    for b in deduped:
        if not os.path.isdir(b):
            sys.stderr.write(f"error: SylixOS Base directory does not exist: {b}\n")
            sys.exit(1)

    return deduped


def resolve_base_dirs(base):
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
    for syl_dir, ext_dir in candidates:
        if "Debug" in os.path.normpath(syl_dir).split(os.sep):
            continue
        if (
            os.path.isfile(os.path.join(syl_dir, "symbol.c"))
            and os.path.isfile(os.path.join(syl_dir, "libvpmpdm.so"))
            and os.path.isfile(os.path.join(ext_dir, "libcextern.so"))
        ):
            return syl_dir, ext_dir
    raise RuntimeError(f"cannot locate Release symbol.c/libvpmpdm.so/libcextern.so in {base}")


def read_dynsym_defined(readelf, so_path):
    out = subprocess.check_output([readelf, "-Ws", "--dyn-syms", so_path], text=True, errors="replace")
    syms = set()
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 8 and parts[0].endswith(":"):
            bind = parts[4]
            ndx = parts[6]
            name = parts[7].split("@")[0]
            if ndx != "UND" and bind in ("GLOBAL", "WEAK", "UNIQUE") and name:
                syms.add(name)
    return syms


def load_base_symbols(readelf, base_path):
    syl_dir, ext_dir = resolve_base_dirs(base_path)
    with open(os.path.join(syl_dir, "symbol.c"), "r", encoding="utf-8", errors="replace") as f:
        sym_c_text = f.read()
    sym_c = set(re.findall(r"^\s*SYMBOL_ITEM_\w+\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*\)", sym_c_text, re.M))
    sym_vp = read_dynsym_defined(readelf, os.path.join(syl_dir, "libvpmpdm.so"))
    sym_ext = read_dynsym_defined(readelf, os.path.join(ext_dir, "libcextern.so"))
    return sym_c | sym_vp | sym_ext


def check_elf_header(readelf, path):
    out = subprocess.check_output([readelf, "-h", path], text=True, errors="replace")
    errors = []
    checks = {
        "Class": r"Class:\s+ELF64\b",
        "Data": r"Data:\s+2's complement,\s+little endian\b",
        "Machine": r"Machine:\s+AArch64\b",
        "Type": r"Type:\s+DYN\b",
    }
    for key, pat in checks.items():
        if not re.search(pat, out):
            errors.append(f"ELF header check failed for {key}")
    return errors


def check_program_headers(readelf, path):
    out = subprocess.check_output([readelf, "-lW", path], text=True, errors="replace")
    errors = []
    for line in out.splitlines():
        s = line.strip()
        if s.startswith("GNU_RELRO"):
            errors.append("forbidden PT_GNU_RELRO program header present")
        elif s.startswith("GNU_EH_FRAME"):
            errors.append("forbidden PT_GNU_EH_FRAME program header present")
        elif s.startswith("TLS"):
            errors.append("forbidden PT_TLS program header present (target uses emulated TLS)")
        elif s.startswith("LOAD"):
            parts = s.split()
            align_str = parts[-1]
            try:
                align = int(align_str, 16) if align_str.startswith("0x") else int(align_str)
                if align < 0x10000:
                    errors.append(f"PT_LOAD alignment {align_str} < 0x10000")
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
    for ver_tag in ("VERSYM", "VERDEF", "VERDEFNUM", "VERNEED", "VERNEEDNUM"):
        if ver_tag in tags:
            errors.append(f"forbidden DT_{ver_tag} dynamic tag present")
    return errors, needed


EL0_TRAP_MRS_BASES = {
    0xD5380600: "id_aa64isar0_el1",
    0xD5380400: "id_aa64pfr0_el1",
}


def check_disassembly(objdump, path):
    out = subprocess.check_output([objdump, "-d", path], text=True, errors="replace")
    errors = []
    insn_re = re.compile(r"^\s*[0-9a-fA-F]+:\s+([0-9a-fA-F]+)\s+(.*)$")
    x18_re = re.compile(r"\b[xw]18\b", re.IGNORECASE)
    lse_re = re.compile(r"__aarch64_(cas|swp|ldadd|ldclr|ldset|ldeor)[0-9_a-z]*")

    for line in out.splitlines():
        m = insn_re.match(line)
        if not m:
            continue
        word_hex = m.group(1)
        raw_insn = m.group(2)
        if lse_re.search(raw_insn):
            errors.append(f"forbidden LSE outline-atomic reference in disassembly: {line.strip()}")
            if len(errors) >= 10:
                break
        cleaned = re.sub(r"<[^>]*>", "", raw_insn)
        cleaned = re.sub(r"//.*", "", cleaned)
        if x18_re.search(cleaned):
            errors.append(f"forbidden x18/w18 register operand in disassembly: {line.strip()}")
            if len(errors) >= 10:
                break
        if len(word_hex) == 8 and cleaned.lstrip().lower().startswith("mrs"):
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


def check_undefined_symbols(readelf, path, allowed_syms):
    out = subprocess.check_output([readelf, "-Ws", "--dyn-syms", path], text=True, errors="replace")
    errors = []
    lse_re = re.compile(r"__aarch64_(cas|swp|ldadd|ldclr|ldset|ldeor)[0-9_a-z]*")
    for line in out.splitlines():
        parts = line.split()
        if len(parts) < 8 or not parts[0].endswith(":"):
            continue
        bind = parts[4]
        ndx = parts[6]
        name = parts[7].split("@")[0]
        if ndx != "UND" or not name:
            continue
        if lse_re.match(name):
            errors.append(f"forbidden LSE outline-atomic undefined symbol: {name}")
            continue
        if bind == "LOCAL":
            continue
        if bind == "WEAK" and (name in CRT_WEAK_EXACT or name.startswith("_ITM_")):
            continue
        if name not in allowed_syms:
            errors.append(f"undefined dynamic symbol not in base baseline ({bind}): {name}")
    return errors


def infer_mode(readelf, path, needed):
    if "libvpmpdm.so" in needed:
        return "app"
    out = subprocess.check_output([readelf, "-Ws", "--dyn-syms", path], text=True, errors="replace")
    for line in out.splitlines():
        parts = line.split()
        if len(parts) >= 8 and parts[0].endswith(":"):
            if parts[6] != "UND" and parts[7].split("@")[0] == "main":
                return "app"
    return "cdylib"


def check_one(readelf, objdump, path, mode, allowed_syms):
    if not os.path.isfile(path):
        return [f"file not found: {path}"], None

    errors = []
    errors.extend(check_elf_header(readelf, path))
    errors.extend(check_program_headers(readelf, path))
    errors.extend(check_sections(readelf, path))
    dyn_errors, needed = check_dynamic(readelf, path)
    errors.extend(dyn_errors)

    effective_mode = infer_mode(readelf, path, needed) if mode == "auto" else mode
    if effective_mode == "app":
        if "libvpmpdm.so" not in needed:
            errors.append("app ELF missing required DT_NEEDED libvpmpdm.so")
    elif effective_mode == "cdylib":
        if "libvpmpdm.so" in needed:
            errors.append("cdylib ELF must NOT have DT_NEEDED libvpmpdm.so")

    errors.extend(check_disassembly(objdump, path))
    errors.extend(check_undefined_symbols(readelf, path, allowed_syms))
    return errors, (effective_mode, needed)


def main():
    parser = argparse.ArgumentParser(prog="check-elf.py")
    parser.add_argument("--mode", choices=["app", "cdylib", "auto"], default="auto")
    parser.add_argument("--base", action="append", default=[])
    parser.add_argument("--base365", default="")
    parser.add_argument("--base390", default="")
    parser.add_argument("--toolchain-bin", default="")
    parser.add_argument("--readelf", default="")
    parser.add_argument("--objdump", default="")
    parser.add_argument("elfs", nargs="+")
    args = parser.parse_args()

    bases = resolve_bases(args)
    readelf = resolve_tool("aarch64-sylixos-elf-readelf", args.readelf, args.toolchain_bin)
    objdump = resolve_tool("aarch64-sylixos-elf-objdump", args.objdump, args.toolchain_bin)

    allowed_syms = None
    for b in bases:
        try:
            syms = load_base_symbols(readelf, b)
        except RuntimeError as exc:
            sys.stderr.write(f"error: {exc}\n")
            sys.exit(1)
        allowed_syms = syms if allowed_syms is None else (allowed_syms & syms)

    failed = False
    for path in args.elfs:
        errors, info = check_one(readelf, objdump, path, args.mode, allowed_syms)
        if errors:
            failed = True
            sys.stderr.write(f"FAIL {path}:\n")
            for err in errors:
                sys.stderr.write(f"  - {err}\n")
        else:
            mode_str, needed = info
            print(
                f"PASS {path} (mode={mode_str}, needed={needed}, bases={len(bases)}, baseline_syms={len(allowed_syms)})"
            )

    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
