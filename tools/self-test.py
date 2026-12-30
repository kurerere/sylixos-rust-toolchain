#!/usr/bin/env python3
import argparse
import hashlib
import importlib.util
import json
import os
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True

REPO_ROOT = Path(__file__).resolve().parent.parent
CHECK_REPO = REPO_ROOT / "tools" / "check-repo.py"
CHECK_ELF = REPO_ROOT / "tools" / "check-elf.py"
ABI_PROBE = REPO_ROOT / "tools" / "abi-probe" / "run.py"


def fail(msg: str) -> None:
    raise AssertionError(msg)


def make_min_elf64(e_machine: int, payload: bytes = b"") -> bytes:
    hdr = bytearray(64)
    hdr[0:4] = b"\x7fELF"
    hdr[4] = 2
    hdr[5] = 1
    hdr[6] = 1
    struct.pack_into("<HHI", hdr, 16, 3, e_machine, 1)
    return bytes(hdr) + payload


def run_py(script: Path, args: list[str], env_extra: dict[str, str] | None = None) -> subprocess.CompletedProcess:
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    if env_extra:
        env.update(env_extra)
    return subprocess.run(
        [sys.executable, str(script), *args],
        env=env,
        capture_output=True,
        text=True,
    )


def create_fixture_repo(base_dir: Path) -> Path:
    repo = base_dir / "repo"
    (repo / "crates" / "libc" / "src").mkdir(parents=True)
    (repo / "crates" / "foo" / "src").mkdir(parents=True)
    (repo / "patches").mkdir(parents=True)
    (repo / "tests" / "sample" / "src").mkdir(parents=True)
    (repo / "tools").mkdir(parents=True)

    (repo / ".gitignore").write_text("/target/\ntests/**/target/\ncrates/*/target/\n", encoding="utf-8")
    (repo / "crates" / "libc" / "Cargo.toml").write_text(
        '[package]\nname = "libc"\nversion = "0.2.192"\nedition = "2021"\n',
        encoding="utf-8",
    )
    (repo / "crates" / "libc" / "src" / "lib.rs").write_text("pub fn noop() {}\n", encoding="utf-8")
    (repo / "crates" / "foo" / "Cargo.toml").write_text(
        '[package]\nname = "foo"\nversion = "0.1.0"\nedition = "2021"\n',
        encoding="utf-8",
    )
    (repo / "crates" / "foo" / "src" / "lib.rs").write_text("pub fn ok() -> u32 { 1 }\n", encoding="utf-8")
    (repo / "crates" / "patch-crates-io.toml").write_text(
        '[patch.crates-io]\nlibc = { path = "./crates/libc" }\nfoo = { path = "./crates/foo" }\n',
        encoding="utf-8",
    )
    zero_sha = "0" * 64
    (repo / "crates" / "UPSTREAM.toml").write_text(
        "schema_version = 1\n\n"
        "[[crate]]\n"
        'dir = "libc"\nname = "libc"\nversion = "0.2.192"\npatch_key = "libc"\n'
        f'sha256 = "{zero_sha}"\n\n'
        "[[crate]]\n"
        'dir = "foo"\nname = "foo"\nversion = "0.1.0"\npatch_key = "foo"\n'
        f'sha256 = "{zero_sha}"\n',
        encoding="utf-8",
    )
    (repo / "patches" / "BASE_REVS.txt").write_text(
        "rust_repo=https://example.invalid/rust.git\n"
        "rust_rev=1111111111111111111111111111111111111111\n"
        "backtrace_repo=https://example.invalid/bt.git\n"
        "backtrace_rev=2222222222222222222222222222222222222222\n",
        encoding="utf-8",
    )
    valid_patch = (
        "diff --git a/a.txt b/a.txt\n"
        "--- a/a.txt\n"
        "+++ b/a.txt\n"
        "@@ -1 +1 @@\n"
        "-old\n"
        "+new\n"
    )
    (repo / "patches" / "rust.patch").write_text(valid_patch, encoding="utf-8")
    (repo / "patches" / "backtrace.patch").write_text(valid_patch, encoding="utf-8")
    (repo / "README.md").write_text(
        "# Fixture\n\n"
        "包含 `libc` 在内的全部 2 个补丁 crate。\n\n"
        "### 补丁 Crate 清单与要点\n\n"
        "- `libc`（0.2.192）、`foo`（0.1.0）。\n",
        encoding="utf-8",
    )
    (repo / "tests" / "sample" / "src" / "main.rs").write_text("fn main() {}\n", encoding="utf-8")

    subprocess.run(["git", "-C", str(repo), "init", "-q"], check=True)
    subprocess.run(["git", "-C", str(repo), "config", "user.name", "Test"], check=True)
    subprocess.run(["git", "-C", str(repo), "config", "user.email", "test@example.invalid"], check=True)
    subprocess.run(["git", "-C", str(repo), "add", "-A"], check=True)
    subprocess.run(["git", "-C", str(repo), "commit", "-q", "-m", "init"], check=True)
    return repo


def test_check_repo() -> None:
    with tempfile.TemporaryDirectory(prefix="st_repo_") as td:
        repo = create_fixture_repo(Path(td))

        r = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r.returncode != 0 or "SKIPPED:" not in r.stdout:
            fail(f"clean fixture repo should PASS with SKIPPED output: rc={r.returncode} out={r.stdout} err={r.stderr}")

        r_src = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check", "--require-source"])
        if r_src.returncode == 0 or "not a git worktree" not in r_src.stderr:
            fail(f"--require-source should fail without rust/: rc={r_src.returncode} err={r_src.stderr}")

        r_dist = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check", "--require-dist"])
        if r_dist.returncode == 0 or "dist/sylixos-rust-toolchain" not in r_dist.stderr:
            fail(f"--require-dist should fail without dist/: rc={r_dist.returncode} err={r_dist.stderr}")

        r_strict_skip = run_py(CHECK_REPO, ["--root", str(repo), "--strict", "--skip-host-check"])
        if r_strict_skip.returncode == 0:
            fail("--strict + --skip-host-check must fail")

        (repo / "patches" / "rust.patch").write_text("garbage patch content\n", encoding="utf-8")
        r_bad_patch = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r_bad_patch.returncode == 0 or "malformed patch file" not in r_bad_patch.stderr:
            fail(f"malformed patch must fail: rc={r_bad_patch.returncode} err={r_bad_patch.stderr}")
        subprocess.run(["git", "-C", str(repo), "checkout", "--", "patches/rust.patch"], check=True)

        (repo / "tests" / "sample" / "target").mkdir(parents=True)
        (repo / "tests" / "sample" / "target" / "a.bin").write_bytes(b"1")
        r_target = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r_target.returncode == 0 or "forbidden leftover 'target'" not in r_target.stderr:
            fail(f"tests/**/target leftover must fail: rc={r_target.returncode} err={r_target.stderr}")
        shutil.rmtree(repo / "tests" / "sample" / "target")

        (repo / "crates" / "foo" / "Cargo.lock").write_text("version = 3\n", encoding="utf-8")
        r_lock = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r_lock.returncode == 0 or "Cargo.lock" not in r_lock.stderr:
            fail(f"crates/*/Cargo.lock leftover must fail: rc={r_lock.returncode} err={r_lock.stderr}")
        (repo / "crates" / "foo" / "Cargo.lock").unlink()

        bad_ip = "192." + "168.5.99"
        bad_home = "/ho" + "me/alice/work"
        (repo / "tests" / "sample" / "src" / "main.rs").write_text(
            f'fn main() {{ let _ = "{bad_ip}"; let _ = "{bad_home}"; }}\n',
            encoding="utf-8",
        )
        r_priv = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if (
            r_priv.returncode == 0
            or "forbidden private/intranet IP" not in r_priv.stderr
            or "hardcoded personal path" not in r_priv.stderr
        ):
            fail(f"private IP and personal path must fail: rc={r_priv.returncode} err={r_priv.stderr}")
        (repo / "tests" / "sample" / "src" / "main.rs").write_text(
            'fn main() { let _ = "127.0.0.1"; let _ = "0.0.0.0"; let _ = "192.0.2.10"; }\n',
            encoding="utf-8",
        )
        r_ok_ip = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r_ok_ip.returncode != 0:
            fail(f"loopback and RFC 5737 IPs must be allowed: err={r_ok_ip.stderr}")
        subprocess.run(["git", "-C", str(repo), "checkout", "--", "tests/sample/src/main.rs"], check=True)

        (repo / ".gitignore").write_text("**/target/\n", encoding="utf-8")
        (repo / "crates" / "foo" / "src" / "target").mkdir(parents=True)
        (repo / "crates" / "foo" / "src" / "target" / "mod.rs").write_text("pub fn x() {}\n", encoding="utf-8")
        (repo / "crates" / "foo" / "src" / "lib.rs").write_text("mod target;\npub fn ok() -> u32 { 1 }\n", encoding="utf-8")
        r_ign = run_py(CHECK_REPO, ["--root", str(repo), "--skip-host-check"])
        if r_ign.returncode == 0 or "ignored by .gitignore" not in r_ign.stderr:
            fail(f"ignored source file under crates/*/src/target must fail: rc={r_ign.returncode} err={r_ign.stderr}")

    print("[PASS] self-test: check-repo.py")


FAKE_READELF_SRC = r"""#!/usr/bin/env python3
import json, os, sys
spec = json.loads(open(os.environ["FAKE_ELF_SPEC"], "r", encoding="utf-8").read())
target = sys.argv[-1]
item = spec.get(os.path.abspath(target)) or spec.get(os.path.basename(target))
if item is None:
    sys.stderr.write(f"unknown fake elf: {target}\n")
    sys.exit(1)
flags = set(sys.argv[1:-1])
if "-h" in flags:
    print("ELF Header:")
    print("  Class:                             ELF64")
    print("  Data:                              2's complement, little endian")
    print(f"  Type:                              {item.get('type', 'DYN (Shared object file)')}")
    print(f"  Machine:                           {item.get('machine', 'AArch64')}")
elif "-lW" in flags:
    print("Program Headers:")
    for line in item.get("phdrs", []):
        print("  " + line)
elif "-SW" in flags:
    print("Section Headers:")
    for idx, name in enumerate(item.get("sections", [".text", ".rodata"])):
        print(f"  [{idx:2d}] {name:<18} PROGBITS 0000000000000000 000000 000010 00 AX 0 0 8")
elif "-dW" in flags:
    print("Dynamic section:")
    for tag, val in item.get("dynamic", []):
        print(f"  0x0000000000000001 ({tag}) {val}")
elif "--dyn-syms" in flags:
    print("Symbol table '.dynsym' contains entries:")
    for i, sym in enumerate(item.get("dynsym", [])):
        print(f"  {i}: 0000000000000000 0 {sym['type']} {sym['bind']} {sym['vis']} {sym['ndx']} {sym['name']}")
    if "-Ws" in flags or "-s" in flags:
        print("Symbol table '.symtab' contains entries:")
        for i, sym in enumerate(item.get("symtab", [])):
            print(f"  {i}: 0000000000000000 0 {sym['type']} {sym['bind']} {sym['vis']} {sym['ndx']} {sym['name']}")
"""

FAKE_OBJDUMP_SRC = r"""#!/usr/bin/env python3
import json, os, sys
spec = json.loads(open(os.environ["FAKE_ELF_SPEC"], "r", encoding="utf-8").read())
target = sys.argv[-1]
item = spec.get(os.path.abspath(target)) or spec.get(os.path.basename(target))
if item is None:
    sys.stderr.write(f"unknown fake elf: {target}\n")
    sys.exit(1)
for line in item.get("disasm", []):
    print(line)
"""


def write_exec(path: Path, text: str) -> None:
    path.write_text(text, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def test_check_elf() -> None:
    with tempfile.TemporaryDirectory(prefix="st_elf_") as td:
        root = Path(td)
        base = root / "base"
        syl_rel = base / "libsylixos" / "Release"
        ext_rel = base / "libcextern" / "Release"
        syl_rel.mkdir(parents=True)
        ext_rel.mkdir(parents=True)

        (syl_rel / "symbol.c").write_text(
            "SYMBOL_ITEM_FUNC(puts)\nSYMBOL_ITEM_FUNC(malloc)\nSYMBOL_ITEM_OBJ(errno_obj)\n",
            encoding="utf-8",
        )
        vp_so = syl_rel / "libvpmpdm.so"
        ext_so = ext_rel / "libcextern.so"
        vp_so.write_bytes(make_min_elf64(183))
        ext_so.write_bytes(make_min_elf64(183))

        sysroot = root / "sysroot"
        sys_lib = sysroot / "lib" / "rustlib" / "aarch64-unknown-sylixos" / "lib"
        sys_lib.mkdir(parents=True)
        std_so = sys_lib / "libstd-deadbeef.so"
        std_so.write_bytes(make_min_elf64(183))

        fake_readelf = root / "fake-readelf"
        fake_objdump = root / "fake-objdump"
        write_exec(fake_readelf, FAKE_READELF_SRC)
        write_exec(fake_objdump, FAKE_OBJDUMP_SRC)

        base_phdrs = [
            "LOAD 0x000000 0x0 0x0 0x100 0x100 R E 0x10000",
            "LOAD 0x010000 0x10000 0x10000 0x100 0x100 RW 0x10000",
            "GNU_STACK 0x0 0x0 0x0 0x0 0x0 RW 0x10",
        ]
        base_dyn_app = [
            ("NEEDED", "Shared library: [libvpmpdm.so]"),
            ("NEEDED", "Shared library: [libcextern.so]"),
            ("HASH", "0x100"),
        ]
        base_dyn_cdylib = [
            ("NEEDED", "Shared library: [libcextern.so]"),
            ("HASH", "0x100"),
        ]
        ok_disasm = [
            "  1000: d503201f nop",
            "  1004: d5380600 mrs x0, id_aa64isar0_el1",
        ]

        specs = {
            str(vp_so.resolve()): {
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "strtod"},
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "HIDDEN", "ndx": "10", "name": "hidden_vpm_sym"},
                ],
                "symtab": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "symtab_only_secret"},
                ],
            },
            str(ext_so.resolve()): {
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "cextern_fn"},
                ],
            },
            str(std_so.resolve()): {
                "dynamic": [("SONAME", "Library soname: [libstd-deadbeef.so]")],
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "_RNvstd_entry"},
                ],
            },
        }

        cases_dir = root / "cases"
        cases_dir.mkdir()

        def add_case(name: str, data: dict, payload: bytes = b"") -> Path:
            p = cases_dir / name
            p.write_bytes(make_min_elf64(183, payload))
            specs[str(p.resolve())] = data
            return p

        p_ok_app = add_case(
            "ok_app",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app,
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "main"},
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "puts"},
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "strtod"},
                ],
                "disasm": ok_disasm,
            },
        )
        p_ok_cdylib = add_case(
            "ok_cdylib.so",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_cdylib,
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "cextern_fn"},
                ],
                "disasm": ok_disasm,
            },
        )
        p_pref_dyn = add_case(
            "prefer_dyn_app",
            {
                "phdrs": base_phdrs,
                "dynamic": [
                    ("NEEDED", "Shared library: [libstd-deadbeef.so]"),
                    ("NEEDED", "Shared library: [libvpmpdm.so]"),
                    ("HASH", "0x100"),
                ],
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "10", "name": "main"},
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "_RNvstd_entry"},
                ],
                "disasm": ok_disasm,
            },
        )
        p_rpath = add_case(
            "bad_rpath",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app + [("RPATH", "Library rpath: [/tmp/x]")],
                "dynsym": [],
                "disasm": ok_disasm,
            },
        )
        p_rogue = add_case(
            "bad_needed",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app + [("NEEDED", "Shared library: [librogue.so]")],
                "dynsym": [],
                "disasm": ok_disasm,
            },
        )
        p_execstack = add_case(
            "bad_execstack",
            {
                "phdrs": base_phdrs[:-1] + ["GNU_STACK 0x0 0x0 0x0 0x0 0x0 RWE 0x10"],
                "dynamic": base_dyn_app,
                "dynsym": [],
                "disasm": ok_disasm,
            },
        )
        p_tls = add_case(
            "bad_tls",
            {
                "phdrs": base_phdrs + ["TLS 0x0 0x0 0x0 0x10 0x10 R 0x8"],
                "dynamic": base_dyn_app,
                "dynsym": [],
                "disasm": ok_disasm,
            },
        )
        p_interp = add_case(
            "bad_interp",
            {
                "phdrs": base_phdrs + ["INTERP 0x0 0x0 0x0 0x10 0x10 R 0x1"],
                "dynamic": base_dyn_app,
                "dynsym": [],
                "disasm": ok_disasm,
            },
        )
        p_lse = add_case(
            "bad_lse",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app,
                "dynsym": [],
                "disasm": ["  2000: f8e80128 ldaddal x8, x8, [x9]"],
            },
        )
        p_cdylib_vpm = add_case(
            "bad_cdylib_vpm.so",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_cdylib,
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "strtod"},
                ],
                "disasm": ok_disasm,
            },
        )
        p_hidden_ref = add_case(
            "bad_hidden_sym",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app,
                "dynsym": [
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "hidden_vpm_sym"},
                    {"type": "FUNC", "bind": "GLOBAL", "vis": "DEFAULT", "ndx": "UND", "name": "symtab_only_secret"},
                ],
                "disasm": ok_disasm,
            },
        )
        host_payload = ("/ho" + "me/builder/src/lib.rs\x00").encode("utf-8")
        p_hostpath = add_case(
            "bad_hostpath",
            {
                "phdrs": base_phdrs,
                "dynamic": base_dyn_app,
                "dynsym": [],
                "disasm": ok_disasm,
            },
            payload=host_payload,
        )

        spec_file = root / "spec.json"
        spec_file.write_text(json.dumps(specs), encoding="utf-8")
        env = {"FAKE_ELF_SPEC": str(spec_file)}
        common = [
            "--base", str(base),
            "--readelf", str(fake_readelf),
            "--objdump", str(fake_objdump),
        ]

        if run_py(CHECK_ELF, [*common, str(p_ok_app)], env).returncode != 0:
            fail("ok_app should pass check-elf.py")
        if run_py(CHECK_ELF, [*common, str(p_ok_cdylib)], env).returncode != 0:
            fail("ok_cdylib should pass check-elf.py")

        r_dyn_no_sys = run_py(CHECK_ELF, [*common, str(p_pref_dyn)], env)
        if r_dyn_no_sys.returncode == 0:
            fail("prefer-dynamic without --sysroot should fail whitelist check")
        r_dyn_sys = run_py(CHECK_ELF, [*common, "--sysroot", str(sysroot), str(p_pref_dyn)], env)
        if r_dyn_sys.returncode != 0:
            fail(f"prefer-dynamic with --sysroot must pass: {r_dyn_sys.stderr}")
        r_dyn_extra = run_py(CHECK_ELF, [*common, "--extra-lib", str(std_so), str(p_pref_dyn)], env)
        if r_dyn_extra.returncode != 0:
            fail(f"prefer-dynamic with --extra-lib must pass: {r_dyn_extra.stderr}")

        neg_checks = [
            (p_rpath, "DT_RPATH"),
            (p_rogue, "non-whitelist DT_NEEDED"),
            (p_execstack, "executable PT_GNU_STACK"),
            (p_tls, "PT_TLS"),
            (p_interp, "PT_INTERP"),
            (p_lse, "inline ARMv8.1 LSE"),
            (p_cdylib_vpm, "only by libvpmpdm.so"),
            (p_hidden_ref, "hidden_vpm_sym"),
        ]
        for path, expected in neg_checks:
            res = run_py(CHECK_ELF, [*common, str(path)], env)
            if res.returncode == 0 or expected not in res.stderr:
                fail(f"negative check {path.name} failed: rc={res.returncode} expected={expected!r} stderr={res.stderr}")

        r_hidden_both = run_py(CHECK_ELF, [*common, str(p_hidden_ref)], env)
        if "symtab_only_secret" not in r_hidden_both.stderr:
            fail("symtab-only symbol must not leak into dynsym baseline")

        r_lse_ok = run_py(CHECK_ELF, [*common, "--allow-lse", str(p_lse)], env)
        if r_lse_ok.returncode != 0:
            fail(f"--allow-lse should allow LSE fixture: {r_lse_ok.stderr}")

        if run_py(CHECK_ELF, [*common, str(p_hostpath)], env).returncode != 0:
            fail("host path fixture should pass without --strict-release")
        r_strict_rel = run_py(CHECK_ELF, [*common, "--strict-release", str(p_hostpath)], env)
        if r_strict_rel.returncode == 0 or "forbidden host path string" not in r_strict_rel.stderr:
            fail(f"--strict-release must reject host path string: {r_strict_rel.stderr}")

    print("[PASS] self-test: check-elf.py")


def load_abi_probe_module():
    spec = importlib.util.spec_from_file_location("abi_probe_run", str(ABI_PROBE))
    mod = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(mod)
    return mod


def test_abi_probe() -> None:
    ap = load_abi_probe_module()
    cc = shutil.which("gcc") or shutil.which("cc")
    if not cc:
        fail("host C compiler (gcc/cc) required for abi-probe self-test")

    orig_arch = ap.ACTIVE_ARCH
    orig_flags = list(ap.ARCH_CONFIGS[orig_arch]["c_flags"])
    try:
        ap.ARCH_CONFIGS[orig_arch]["c_flags"] = []
        with tempfile.TemporaryDirectory(prefix="st_abi_") as td:
            root = Path(td)
            inc = root / "libsylixos" / "SylixOS" / "include"
            inc.mkdir(parents=True)
            (inc / "SylixOS.h").write_text("int good_fn(int x);\n", encoding="utf-8")

            api_typedef_bad = {
                "structs": {},
                "unions": {},
                "type_aliases": {},
                "constants": {},
                "extern_fns": {
                    "bad_typedef_fn": {
                        "name": "bad_typedef_fn",
                        "link_name": "good_fn",
                        "inputs": [("x", {"resolved_path": {"path": "NonExistentCType", "id": 999}})],
                        "output": {"primitive": "i32"},
                        "is_variadic": False,
                    }
                },
                "shim_fns": {},
                "statics": {},
                "rust_fns": {},
                "other_types": {},
                "id_to_name": {},
            }
            res1 = ap.check_c_signatures(cc, str(root), api_typedef_bad, {}, str(root), "test1")
            if res1["returncode"] == 0 or ("fn", "bad_typedef_fn") not in res1["errors"]:
                fail(f"typedef line error must fail and map to item: rc={res1['returncode']} errors={res1['errors']}")

            (inc / "SylixOS.h").write_text("#error broken_header_sentinel\n", encoding="utf-8")
            api_hdr_bad = {
                **api_typedef_bad,
                "extern_fns": {
                    "good_fn": {
                        "name": "good_fn",
                        "link_name": "good_fn",
                        "inputs": [("x", {"primitive": "i32"})],
                        "output": {"primitive": "i32"},
                        "is_variadic": False,
                    }
                },
            }
            res2 = ap.check_c_signatures(cc, str(root), api_hdr_bad, {}, str(root), "test2")
            if res2["returncode"] == 0:
                fail("header compile failure must return non-zero returncode")

        c_syms = {
            "__abi_csgn_B115200": 1,
            "__abi_cneg_B115200": 0,
            "__abi_cval_B115200": 115200,
            "__abi_csgn_BAD_SIGN": 0,
            "__abi_cneg_BAD_SIGN": 0,
            "__abi_cval_BAD_SIGN": 7,
            "__abi_csgn_SA_ONESHOT": 0,
            "__abi_cneg_SA_ONESHOT": 0,
            "__abi_cval_SA_ONESHOT": 0x80000000,
        }
        r_syms = {
            "__abi_csgn_B115200": 0,
            "__abi_cneg_B115200": 0,
            "__abi_cval_B115200": 115200,
            "__abi_csgn_BAD_SIGN": 1,
            "__abi_cneg_BAD_SIGN": 0,
            "__abi_cval_BAD_SIGN": 7,
            "__abi_csgn_SA_ONESHOT": 1,
            "__abi_cneg_SA_ONESHOT": 1,
            "__abi_cval_SA_ONESHOT": 0xFFFFFFFF80000000,
        }
        mismatches, benign = ap.compare_rodata_symbols(c_syms, r_syms, bit31_consts={"SA_ONESHOT"})
        if len(benign) != 1 or benign[0]["sym"] != "__abi_csgn_B115200":
            fail(f"expected exactly 1 benign csgn diff, got {benign}")
        if len(mismatches) != 1 or mismatches[0]["sym"] != "__abi_csgn_BAD_SIGN":
            fail(f"unsafe csgn diff must fail, got {mismatches}")

        r_syms_bad_bit31 = dict(r_syms)
        r_syms_bad_bit31["__abi_cval_SA_ONESHOT"] = 0x40000000
        mm2, _ = ap.compare_rodata_symbols(c_syms, r_syms_bad_bit31, bit31_consts={"SA_ONESHOT"})
        if not any(m["sym"] == "__abi_cval_SA_ONESHOT" for m in mm2):
            fail(f"corrupted SA_ONESHOT bit31 value must fail, got {mm2}")

        fake_api = {
            "structs": {},
            "unions": {},
            "type_aliases": {},
            "constants": {"FOO": {}},
            "extern_fns": {"fn_is_obj": {"link_name": "fn_is_obj"}},
            "shim_fns": {},
            "statics": {"obj_is_fn": {"link_name": "obj_is_fn"}},
            "rust_fns": {},
            "other_types": {},
        }
        fake_base_syms = {
            "all": {"fn_is_obj", "obj_is_fn"},
            "sym_types": {"fn_is_obj": {"OBJECT"}, "obj_is_fn": {"FUNC"}},
            "providers": {"fn_is_obj": ["symbol.c"], "obj_is_fn": ["libvpmpdm.so"]},
            "source_path": "/fake",
        }
        dyn = ap.check_dyn_symbols(fake_api, {}, fake_base_syms, "ecs390")
        if len(dyn["type_mismatches"]) != 2:
            fail(f"FUNC/OBJ mismatches must both fail, got {dyn['type_mismatches']}")

        bad_ex = {
            "constants": {
                "FOO": {"category": "test", "reason": "no bases"},
            }
        }
        _, audit_errs = ap.audit_coverage_and_exemptions(
            fake_api,
            bad_ex,
            ["ecs390"],
            {"ecs390": {"ecs390"}},
            {
                "ecs390": {
                    "types": set(),
                    "structs": set(),
                    "struct_fields": set(),
                    "constants": {"FOO"},
                    "extern_fns": {"fn_is_obj"},
                    "shim_fns": set(),
                    "statics": {"obj_is_fn"},
                    "rust_fns": set(),
                }
            },
        )
        if not any("unscoped exemption" in e for e in audit_errs):
            fail(f"unscoped exemption without 'bases' must fail audit: {audit_errs}")

        wild_ex = {
            "constants": {
                "FOO": {"category": "test", "bases": ["*"], "reason": "wild"},
            }
        }
        _, audit_errs2 = ap.audit_coverage_and_exemptions(
            fake_api,
            wild_ex,
            ["ecs390"],
            {"ecs390": {"ecs390"}},
            {
                "ecs390": {
                    "types": set(),
                    "structs": set(),
                    "struct_fields": set(),
                    "constants": {"FOO"},
                    "extern_fns": {"fn_is_obj"},
                    "shim_fns": set(),
                    "statics": {"obj_is_fn"},
                    "rust_fns": set(),
                }
            },
        )
        if not any("wildcard exemption" in e for e in audit_errs2):
            fail(f"wildcard exemption must fail audit: {audit_errs2}")
    finally:
        ap.ARCH_CONFIGS[orig_arch]["c_flags"] = orig_flags

    print("[PASS] self-test: abi-probe/run.py")


def main() -> int:
    parser = argparse.ArgumentParser(prog="self-test.py")
    parser.parse_args()
    try:
        test_check_repo()
        test_check_elf()
        test_abi_probe()
    except AssertionError as exc:
        sys.stderr.write(f"SELF-TEST FAILED: {exc}\n")
        return 1
    print("ALL VERIFICATION SELF-TESTS PASSED")
    return 0


if __name__ == "__main__":
    sys.exit(main())
