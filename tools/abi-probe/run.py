#!/usr/bin/env python3
import argparse
import glob
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile


SYSTEM_TOOLCHAIN_BIN = "/opt/acoinfo/realevo-stream/compiler/aarch64-sylixos-toolchain/bin"


def resolve_tool(name, explicit_path="", toolchain_bin="", extra_dirs=None):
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

    candidate = os.path.join(SYSTEM_TOOLCHAIN_BIN, name)
    if os.path.isfile(candidate) and os.access(candidate, os.X_OK):
        return candidate

    sys.stderr.write(
        f"error: tool not found: {name}\n"
        f"hint: add aarch64-sylixos-elf-* to PATH, set SYLIXOS_TOOLCHAIN_BIN / SYLIXOS_CC, "
        f"or pass --toolchain-bin / --cc / --readelf\n"
    )
    sys.exit(1)


def resolve_cc(explicit_cc, toolchain_bin):
    if explicit_cc:
        return resolve_tool("aarch64-sylixos-elf-gcc", explicit_cc, toolchain_bin)
    env_cc = os.environ.get("SYLIXOS_CC", "").strip()
    if env_cc:
        return resolve_tool("aarch64-sylixos-elf-gcc", env_cc, toolchain_bin)
    return resolve_tool("aarch64-sylixos-elf-gcc", "", toolchain_bin)


def parse_base_spec(spec, fallback_idx):
    if "=" in spec and not os.path.isdir(spec):
        label, path = spec.split("=", 1)
        if label and path:
            return label, path
    name = os.path.basename(os.path.normpath(spec)) or f"base{fallback_idx}"
    return name, spec


def resolve_bases(args):
    entries = []
    explicit = bool(args.base or args.base390 or args.base365)
    if explicit:
        if args.base390:
            entries.append(("ecs390", args.base390))
        if args.base365:
            entries.append(("ecs365", args.base365))
        for idx, spec in enumerate(args.base or [], start=1):
            entries.append(parse_base_spec(spec, idx))
    else:
        env390 = os.environ.get("SYLIXOS_BASE390", "").strip()
        env365 = os.environ.get("SYLIXOS_BASE365", "").strip()
        if env390:
            entries.append(("ecs390", env390))
        if env365:
            entries.append(("ecs365", env365))
        if not entries:
            env_base = os.environ.get("SYLIXOS_BASE", "").strip()
            if env_base:
                entries.append(parse_base_spec(env_base, 1))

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
                chunks = m.group(1).strip().split()
                for c in chunks:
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
        if size != 8:
            raise RuntimeError(f"Symbol {name} has unexpected size {size} in {obj_path}")
        raw = hex_data[ndx][val:val + 8]
        if len(raw) != 8:
            raise RuntimeError(f"Symbol {name} out of bounds in {obj_path}")
        if name.startswith("__abi_sval_"):
            symbols[name] = ("i64", struct.unpack("<q", raw)[0])
        else:
            symbols[name] = ("u64", struct.unpack("<Q", raw)[0])
    return symbols


def compile_c_probe(base_path, c_probe, out_obj, cc):
    inc = [
        f"-I{base_path}/libsylixos/SylixOS",
        f"-I{base_path}/libsylixos/SylixOS/include",
        f"-I{base_path}/libsylixos/SylixOS/include/network",
    ]
    cmd = [
        cc,
        "-fPIC",
        "-ffixed-x18",
        "-mstrict-align",
        "-fno-short-enums",
        "-fsigned-char",
        "-O2",
        *inc,
        "-c",
        c_probe,
        "-o",
        out_obj,
    ]
    subprocess.run(cmd, check=True)


def resolve_cargo(explicit_cargo, rustc_path):
    if explicit_cargo:
        found = (
            explicit_cargo
            if os.sep in explicit_cargo and os.access(explicit_cargo, os.X_OK)
            else shutil.which(explicit_cargo)
        )
        if found:
            return found
        sys.stderr.write(f"error: cargo not executable: {explicit_cargo}\n")
        sys.exit(1)

    env_cargo = os.environ.get("CARGO_BIN", "").strip()
    if env_cargo and os.access(env_cargo, os.X_OK):
        return env_cargo

    if rustc_path:
        sibling = os.path.join(os.path.dirname(os.path.abspath(rustc_path)), "cargo")
        if os.path.isfile(sibling) and os.access(sibling, os.X_OK):
            return sibling

    found = shutil.which("cargo")
    if found:
        return found

    sys.stderr.write("error: cargo not found in PATH or toolchain bin; pass --cargo or set CARGO_BIN\n")
    sys.exit(1)


def compile_rust_probe(probe_dir, rustc_path, cargo_bin, target, out_obj, build_dir):
    env = os.environ.copy()
    if rustc_path:
        env["RUSTC"] = rustc_path
    else:
        env["RUSTC_BOOTSTRAP"] = "1"
    env["CARGO_TARGET_DIR"] = build_dir
    cmd = [
        cargo_bin,
        "build",
        "--manifest-path",
        os.path.join(probe_dir, "Cargo.toml"),
        "--release",
        "--target",
        target,
    ]
    if target.endswith(".json"):
        cmd.extend(["-Z", "build-std=core", "-Z", "json-target-spec"])
    elif not rustc_path:
        cmd.extend(["-Z", "build-std=core"])
    subprocess.run(cmd, env=env, check=True)
    target_dir_name = os.path.splitext(os.path.basename(target))[0]
    release_dir = os.path.join(build_dir, target_dir_name, "release")
    libc_rlibs = sorted(
        glob.glob(os.path.join(release_dir, "**", "liblibc-*.rlib"), recursive=True)
    )
    if not libc_rlibs:
        raise RuntimeError(f"No liblibc rlib found under {release_dir}")
    deps_dir = os.path.dirname(libc_rlibs[0])
    rustc_bin = rustc_path if rustc_path else "rustc"
    rustc_cmd = [
        rustc_bin,
        "--edition",
        "2021",
        "--crate-name",
        "rust_probe",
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
        f"libc={libc_rlibs[0]}",
        "-L",
        f"dependency={deps_dir}",
        os.path.join(probe_dir, "src", "lib.rs"),
        "-o",
        out_obj,
    ]
    subprocess.run(rustc_cmd, env=env, check=True)


def detect_default_rustc(repo_root):
    candidates = [
        os.path.join(repo_root, "dist", "aarch64-unknown-sylixos-toolchain", "bin", "rustc"),
        os.path.join(repo_root, "rust", "build", "host", "stage1", "bin", "rustc"),
    ]
    for path in candidates:
        if os.path.isfile(path) and os.access(path, os.X_OK):
            return path
    return ""


def main():
    parser = argparse.ArgumentParser(prog="abi-probe/run.py")
    parser.add_argument("--base", action="append", default=[])
    parser.add_argument("--base390", default="")
    parser.add_argument("--base365", default="")
    parser.add_argument("--toolchain-bin", default="")
    parser.add_argument("--cc", default="")
    parser.add_argument("--readelf", default="")
    parser.add_argument("--rustc", default="")
    parser.add_argument("--cargo", default="")
    parser.add_argument("--target", default="aarch64-unknown-sylixos")
    args = parser.parse_args()

    bases = resolve_bases(args)
    cc = resolve_cc(args.cc, args.toolchain_bin)
    cc_dir = os.path.dirname(os.path.abspath(cc))
    readelf = resolve_tool("aarch64-sylixos-elf-readelf", args.readelf, args.toolchain_bin, [cc_dir])

    here = os.path.dirname(os.path.abspath(__file__))
    repo_root = os.path.dirname(os.path.dirname(here))
    rustc_path = args.rustc or detect_default_rustc(repo_root)
    cargo_bin = resolve_cargo(args.cargo, rustc_path)
    c_probe = os.path.join(here, "c_probe.c")
    rust_probe_dir = os.path.join(here, "rust_probe")

    tmp = tempfile.mkdtemp(prefix="abi_probe_")
    try:
        r_obj = os.path.join(tmp, "rust_probe.o")
        r_build = os.path.join(tmp, "cargo_target")
        compile_rust_probe(rust_probe_dir, rustc_path, cargo_bin, args.target, r_obj, r_build)
        r_syms = parse_rodata_symbols(r_obj, readelf)

        total_checked = 0
        mismatches = []
        labels = []
        for label, base in bases:
            labels.append(label)
            c_obj = os.path.join(tmp, f"c_probe_{label}.o")
            compile_c_probe(base, c_probe, c_obj, cc)
            c_syms = parse_rodata_symbols(c_obj, readelf)

            missing_in_rust = sorted(set(c_syms) - set(r_syms))
            missing_in_c = sorted(set(r_syms) - set(c_syms))
            for k in missing_in_rust:
                mismatches.append(f"[{label}] missing in rust: {k}")
            for k in missing_in_c:
                mismatches.append(f"[{label}] missing in c: {k}")

            for k in sorted(set(c_syms) & set(r_syms)):
                total_checked += 1
                if c_syms[k] != r_syms[k]:
                    mismatches.append(f"[{label}] {k}: C={c_syms[k]} != Rust={r_syms[k]}")

        if mismatches:
            for m in mismatches:
                print("MISMATCH:", m, file=sys.stderr)
            print(f"ABI probe FAILED: {len(mismatches)} mismatches out of {total_checked} checks", file=sys.stderr)
            sys.exit(1)

        label_summary = " & ".join(labels)
        print(
            f"ABI probe PASSED: {len(r_syms)} symbols verified across {label_summary} "
            f"({total_checked} total checks, 0 mismatches)"
        )
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    main()
