#!/usr/bin/env python3
import argparse
import hashlib
import io
import ipaddress
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tokenize
import tomllib
from pathlib import Path

sys.dont_write_bytecode = True

REQUIRED_BASE_REV_KEYS = ("rust_repo", "rust_rev", "backtrace_repo", "backtrace_rev")
REQUIRED_PATCH_FILES = ("rust.patch", "backtrace.patch")
SKIP_TOP_DIRS = {".git", "dist", "rust", ".codegraph"}
FORBIDDEN_FILE_NAMES = {".cargo-ok"}
FORBIDDEN_SUFFIXES = {".pyc", ".pyo", ".orig", ".bak"}
PERSONAL_PATH_RE = re.compile(r"/(?:home|Users)/[A-Za-z0-9._-]+")
IPV4_RE = re.compile(r"(?<![A-Za-z0-9.])(\d{1,3}(?:\.\d{1,3}){3})(?![0-9.])")
FORBIDDEN_TOOL_TOKEN = "sy" + "cc"
FORBIDDEN_TOOL_RE = re.compile(FORBIDDEN_TOOL_TOKEN, re.IGNORECASE)
TOKIO_MAIN_RE = re.compile(r"#\[\s*tokio\s*::\s*main\b")
PATCH_PATH_RE = re.compile(r'path\s*=\s*"([^"]+)"')
PATCH_KEY_LINE_RE = re.compile(r'^\s*([A-Za-z0-9_-]+)\s*=\s*\{[^}]*path\s*=\s*"([^"]+)"')
HEREDOC_START_RE = re.compile(r"<<-?\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1")
MOD_DECL_RE = re.compile(r"^\s*(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;")
README_CRATE_SECTION_HEADING = "### 补丁 Crate 清单与要点"
README_SECTION_END_RE = re.compile(r"^#{2,3}\s+")
README_CRATE_COUNT_RE = re.compile(r"全部\s*(\d+)\s*个补丁\s*crate")
README_CRATE_ENTRY_RE = re.compile(
    r"`([A-Za-z0-9][A-Za-z0-9._-]*)`\s*[（(](\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?)(?:[^）)]*)[）)]"
)
README_SHORTHAND_VER_RE = re.compile(r"/\s*`\d+\.\d+(?:\.\d+)?`")
DENY_UNEXPECTED_CFGS_RE = re.compile(
    r"^\s*#!\[\s*deny\s*\([^]]*\bunexpected_cfgs\b[^]]*\)\s*\]",
    re.MULTILINE,
)
SYLIXOS_CFG_RE = re.compile(r'target_os\s*=\s*"sylixos"')
HOST_CHECK_CORE_CRATES = (
    "libc",
    "rustix",
    "cc",
    "getrandom-0.4",
    "network-interface",
)
SYLIXOS_TARGET_NAME = "aarch64-unknown-sylixos"
DIST_TOOLCHAIN_REL = Path("dist") / "sylixos-rust-toolchain"
DIST_MANIFEST_REL = DIST_TOOLCHAIN_REL / "MANIFEST.json"
DIST_SHARE_PATCH_REL = DIST_TOOLCHAIN_REL / "share" / "sylixos" / "patch-crates-io.toml"
DIST_RUST_LIB_REL = DIST_TOOLCHAIN_REL / "lib" / "rustlib" / "src" / "rust" / "library"
DIST_LIBC_REL = DIST_RUST_LIB_REL / "libc"
DIST_STD_REL = DIST_RUST_LIB_REL / "std"
SRC_STD_REL = Path("rust") / "library" / "std"
DIST_LD_REL = DIST_TOOLCHAIN_REL / "bin" / "aarch64-sylixos-rust-ld"
DIST_X86_64_LD_REL = DIST_TOOLCHAIN_REL / "bin" / "x86_64-sylixos-rust-ld"
DIST_X86_64_LIB_REL = DIST_TOOLCHAIN_REL / "lib" / "rustlib" / "x86_64-unknown-sylixos"
LD_SCRIPT_NAMES = {"aarch64-sylixos-rust-ld", "x86_64-sylixos-rust-ld"}
SOURCE_EXTS = {".rs", ".c", ".h", ".S", ".s", ".toml"}
SHA256_HEX_RE = re.compile(r"^[0-9a-f]{64}$")
RFC5737_NETS = (
    ipaddress.IPv4Network("192.0.2.0/24"),
    ipaddress.IPv4Network("198.51.100.0/24"),
    ipaddress.IPv4Network("203.0.113.0/24"),
)
FORBIDDEN_IP_NETS = (
    ipaddress.IPv4Network((0x0A000000, 8)),
    ipaddress.IPv4Network((0xAC100000, 12)),
    ipaddress.IPv4Network((0xC0A80000, 16)),
    ipaddress.IPv4Network((0x64400000, 10)),
)
OFFLINE_MISSING_TOKENS = (
    "failed to download",
    "no matching package named",
    "cannot fetch",
    "not found in cache",
)


def rel_str(root: Path, path: Path) -> str:
    try:
        return str(path.relative_to(root))
    except ValueError:
        return str(path)


def is_forbidden_private_ip(token: str) -> bool:
    try:
        addr = ipaddress.IPv4Address(token)
    except ValueError:
        return False
    if addr.is_loopback or addr.is_unspecified:
        return False
    if any(addr in net for net in RFC5737_NETS):
        return False
    return any(addr in net for net in FORBIDDEN_IP_NETS)


def is_elf_binary(path: Path) -> bool:
    if not path.is_file():
        return False
    try:
        with open(path, "rb") as f:
            return f.read(4) == b"\x7fELF"
    except OSError:
        return False


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def parse_patch_manifest_map(manifest: Path) -> dict[str, str]:
    mapping: dict[str, str] = {}
    if not manifest.is_file():
        return mapping
    for line in manifest.read_text(encoding="utf-8", errors="replace").splitlines():
        m = PATCH_KEY_LINE_RE.match(line)
        if not m:
            continue
        key, raw_path = m.group(1), m.group(2)
        if raw_path.startswith("./crates/"):
            mapping[key] = raw_path[len("./crates/"):].rstrip("/")
    return mapping


def check_patch_manifest(root: Path, errors: list[str]) -> None:
    crates_dir = root / "crates"
    manifest = crates_dir / "patch-crates-io.toml"
    if not manifest.is_file():
        errors.append("missing crates/patch-crates-io.toml; register all patched crate dirs there")
        return

    text = manifest.read_text(encoding="utf-8", errors="replace")
    registered_dirs: set[str] = set()
    for lineno, line in enumerate(text.splitlines(), 1):
        m = PATCH_PATH_RE.search(line)
        if not m:
            continue
        raw_path = m.group(1)
        if not raw_path.startswith("./crates/"):
            errors.append(
                f"crates/patch-crates-io.toml:{lineno}: unexpected patch path '{raw_path}'; "
                "use './crates/<dir>'"
            )
            continue
        name = raw_path[len("./crates/"):].rstrip("/")
        registered_dirs.add(name)
        target = root / "crates" / name
        if not target.is_dir():
            errors.append(
                f"crates/patch-crates-io.toml:{lineno}: missing directory '{raw_path}'; "
                "remove stale entry or restore the crate directory"
            )

    if crates_dir.is_dir():
        actual_dirs = {
            p.name for p in crates_dir.iterdir() if p.is_dir() and p.name != "__pycache__"
        }
        for missing in sorted(actual_dirs - registered_dirs):
            errors.append(
                f"crates/{missing}: directory not registered in crates/patch-crates-io.toml; "
                f"add an entry referencing './crates/{missing}'"
            )

    if not (root / "crates" / "libc" / "Cargo.toml").is_file():
        errors.append("missing crates/libc/Cargo.toml; keep patched libc inside crates/libc/")
    if (root / "libc").exists():
        errors.append("top-level libc/ directory is obsolete; use crates/libc/")


def read_crate_package_meta(cargo_toml: Path) -> tuple[str | None, str | None]:
    if not cargo_toml.is_file():
        return None, None
    try:
        data = tomllib.loads(cargo_toml.read_text(encoding="utf-8", errors="replace"))
    except tomllib.TOMLDecodeError:
        return None, None
    pkg = data.get("package")
    if not isinstance(pkg, dict):
        return None, None
    name = pkg.get("name")
    ver = pkg.get("version")
    return (name if isinstance(name, str) else None), (ver if isinstance(ver, str) else None)


def check_upstream_manifest(
    root: Path, strict: bool, errors: list[str], skipped: list[str]
) -> None:
    upstream_file = root / "crates" / "UPSTREAM.toml"
    if not upstream_file.is_file():
        if strict:
            errors.append("missing crates/UPSTREAM.toml; required in --strict mode")
        else:
            skipped.append("crates/UPSTREAM.toml consistency check (file not present)")
        return

    try:
        data = tomllib.loads(upstream_file.read_text(encoding="utf-8", errors="replace"))
    except tomllib.TOMLDecodeError as exc:
        errors.append(f"crates/UPSTREAM.toml: invalid TOML ({exc})")
        return

    entries = data.get("crate")
    if not isinstance(entries, list) or not entries:
        errors.append("crates/UPSTREAM.toml: missing or empty [[crate]] entries")
        return

    patch_map = parse_patch_manifest_map(root / "crates" / "patch-crates-io.toml")
    actual_dirs = set(list_crate_dirs(root))
    listed_dirs: set[str] = set()

    for idx, entry in enumerate(entries, 1):
        if not isinstance(entry, dict):
            errors.append(f"crates/UPSTREAM.toml: [[crate]] #{idx} is not a table")
            continue
        cdir = entry.get("dir")
        cname = entry.get("name")
        cver = entry.get("version")
        pkey = entry.get("patch_key")
        csha = entry.get("sha256")
        if not isinstance(cdir, str) or not cdir:
            errors.append(f"crates/UPSTREAM.toml: [[crate]] #{idx} missing 'dir'")
            continue
        if cdir in listed_dirs:
            errors.append(f"crates/UPSTREAM.toml: duplicate dir '{cdir}'")
            continue
        listed_dirs.add(cdir)
        if not isinstance(cname, str) or not cname:
            errors.append(f"crates/UPSTREAM.toml: '{cdir}' missing 'name'")
        if not isinstance(cver, str) or not cver:
            errors.append(f"crates/UPSTREAM.toml: '{cdir}' missing 'version'")
        if not isinstance(csha, str) or not SHA256_HEX_RE.match(csha):
            errors.append(f"crates/UPSTREAM.toml: '{cdir}' invalid or missing sha256")
        if not isinstance(pkey, str) or not pkey:
            errors.append(f"crates/UPSTREAM.toml: '{cdir}' missing 'patch_key'")
        elif patch_map and patch_map.get(pkey) != cdir:
            errors.append(
                f"crates/UPSTREAM.toml: '{cdir}' patch_key '{pkey}' does not match crates/patch-crates-io.toml"
            )

        cargo_toml = root / "crates" / cdir / "Cargo.toml"
        if cargo_toml.is_file():
            actual_name, actual_ver = read_crate_package_meta(cargo_toml)
            if actual_name and cname and actual_name != cname:
                errors.append(
                    f"crates/UPSTREAM.toml: '{cdir}' name '{cname}' != Cargo.toml '{actual_name}'"
                )
            if actual_ver and cver and actual_ver != cver:
                errors.append(
                    f"crates/UPSTREAM.toml: '{cdir}' version '{cver}' != Cargo.toml '{actual_ver}'"
                )

        gen_files = entry.get("generated_files") or []
        gen_shas = entry.get("generated_sha256") or {}
        if isinstance(gen_files, list):
            for rel_gen in gen_files:
                gp = root / "crates" / cdir / rel_gen
                if not gp.is_file():
                    errors.append(f"crates/UPSTREAM.toml: '{cdir}' missing generated file '{rel_gen}'")
                elif isinstance(gen_shas, dict) and rel_gen in gen_shas:
                    actual_sha = sha256_file(gp)
                    if actual_sha != gen_shas[rel_gen]:
                        errors.append(
                            f"crates/UPSTREAM.toml: '{cdir}/{rel_gen}' sha256 mismatch"
                        )

    for missing in sorted(actual_dirs - listed_dirs):
        errors.append(f"crates/UPSTREAM.toml: missing entry for crates/{missing}")
    for extra in sorted(listed_dirs - actual_dirs):
        errors.append(f"crates/UPSTREAM.toml: stale entry '{extra}' not present under crates/")


def read_base_revs(revs_file: Path) -> dict[str, str]:
    kv: dict[str, str] = {}
    if not revs_file.is_file():
        return kv
    for line in revs_file.read_text(encoding="utf-8", errors="replace").splitlines():
        s = line.strip()
        if not s or "=" not in s:
            continue
        k, v = s.split("=", 1)
        kv[k.strip()] = v.strip()
    return kv


def check_patches_metadata(root: Path, errors: list[str]) -> None:
    patches_dir = root / "patches"
    revs_file = patches_dir / "BASE_REVS.txt"
    if not revs_file.is_file():
        errors.append("missing patches/BASE_REVS.txt; record upstream commit SHAs there")
    else:
        kv = read_base_revs(revs_file)
        for key in REQUIRED_BASE_REV_KEYS:
            if not kv.get(key):
                errors.append(
                    f"patches/BASE_REVS.txt: missing required key '{key}'; "
                    f"add '{key}=<commit-sha>'"
                )

    for fname in REQUIRED_PATCH_FILES:
        p = patches_dir / fname
        if not p.is_file() or p.stat().st_size == 0:
            errors.append(
                f"patches/{fname}: missing or empty patch file; regenerate from upstream base"
            )
            continue
        raw = p.read_bytes()
        if b"diff --git " not in raw or b"\n@@ " not in raw:
            errors.append(
                f"patches/{fname}: malformed patch file (missing unified diff headers/hunks)"
            )
        if raw.startswith(b"Subproject commit ") or b"\nSubproject commit " in raw:
            errors.append(
                f"patches/{fname}: contains forbidden Subproject commit entry"
            )


def is_git_worktree(repo_dir: Path) -> bool:
    if not repo_dir.is_dir():
        return False
    try:
        res = subprocess.run(
            ["git", "-C", str(repo_dir), "rev-parse", "--is-inside-work-tree"],
            capture_output=True,
            text=True,
            timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return False
    return res.returncode == 0 and res.stdout.strip() == "true"


def parse_numstat_paths(data: bytes) -> set[str]:
    out: set[str] = set()
    parts = data.split(b"\0")
    idx = 0
    while idx < len(parts):
        rec = parts[idx]
        if not rec:
            idx += 1
            continue
        fields = rec.split(b"\t", 2)
        if len(fields) == 3 and fields[2]:
            out.add(fields[2].decode("utf-8", errors="surrogateescape"))
            idx += 1
        else:
            idx += 2
            if idx < len(parts) and parts[idx]:
                out.add(parts[idx].decode("utf-8", errors="surrogateescape"))
            idx += 1
    return out


def diff_repo_patch(
    repo_dir: Path, exclude_submodule: str, tmp_dir: Path, name: str
) -> tuple[bytes, set[str]]:
    git_dir = subprocess.run(
        ["git", "-C", str(repo_dir), "rev-parse", "--absolute-git-dir"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    tmp_index = tmp_dir / f"{name}.index"
    tmp_obj_dir = tmp_dir / f"{name}.objects"
    tmp_obj_dir.mkdir(exist_ok=True)
    env = os.environ.copy()
    env["GIT_INDEX_FILE"] = str(tmp_index)
    env["GIT_OBJECT_DIRECTORY"] = str(tmp_obj_dir)
    env["GIT_ALTERNATE_OBJECT_DIRECTORIES"] = str(Path(git_dir) / "objects")

    subprocess.run(["git", "-C", str(repo_dir), "read-tree", "HEAD"], env=env, check=True)

    excl_args = ["--", f":!{exclude_submodule}"] if exclude_submodule else []
    diff_names = subprocess.run(
        ["git", "-C", str(repo_dir), "diff", "--name-only", "-z", "HEAD", *excl_args],
        capture_output=True,
        check=True,
    ).stdout
    other_names = subprocess.run(
        ["git", "-C", str(repo_dir), "ls-files", "--others", "--exclude-standard", "-z", *excl_args],
        capture_output=True,
        check=True,
    ).stdout

    excl_bytes = exclude_submodule.encode("utf-8")
    excl_prefix = (exclude_submodule + "/").encode("utf-8")
    uniq_items: list[bytes] = []
    seen: set[bytes] = set()
    for raw in (diff_names + other_names).split(b"\0"):
        if not raw:
            continue
        if exclude_submodule and (raw == excl_bytes or raw.startswith(excl_prefix)):
            continue
        if raw not in seen:
            seen.add(raw)
            uniq_items.append(raw)

    if uniq_items:
        uniq_file = tmp_dir / f"{name}.files"
        uniq_file.write_bytes(b"\0".join(uniq_items) + b"\0")
        subprocess.run(
            [
                "git",
                "-C",
                str(repo_dir),
                "add",
                "-A",
                f"--pathspec-from-file={uniq_file}",
                "--pathspec-file-nul",
            ],
            env=env,
            check=True,
        )

    patch_bytes = subprocess.run(
        ["git", "-C", str(repo_dir), "diff", "--cached", "--binary", "HEAD", *excl_args],
        env=env,
        capture_output=True,
        check=True,
    ).stdout
    changed = {item.decode("utf-8", errors="surrogateescape") for item in uniq_items}
    return patch_bytes, changed


def check_patches_sync(
    root: Path, require_source: bool, errors: list[str], skipped: list[str]
) -> None:
    patches_dir = root / "patches"
    kv = read_base_revs(patches_dir / "BASE_REVS.txt")
    targets = (
        ("rust", root / "rust", patches_dir / "rust.patch", "rust_rev", "library/backtrace"),
        ("backtrace", root / "rust" / "library" / "backtrace", patches_dir / "backtrace.patch", "backtrace_rev", ""),
    )

    with tempfile.TemporaryDirectory(prefix="sylixos-patch-check-") as td:
        td_path = Path(td)
        for name, repo_dir, patch_file, rev_key, excl in targets:
            if not patch_file.is_file():
                continue
            if not is_git_worktree(repo_dir):
                msg = f"patches/{patch_file.name}: {rel_str(root, repo_dir)} is not a git worktree"
                if require_source:
                    errors.append(f"{msg}; run tools/setup-source.sh --fetch")
                else:
                    skipped.append(f"patch sync for {msg}")
                continue
            expected_rev = kv.get(rev_key, "")
            head_res = subprocess.run(
                ["git", "-C", str(repo_dir), "rev-parse", "HEAD"],
                capture_output=True,
                text=True,
                timeout=15,
            )
            if head_res.returncode != 0:
                errors.append(
                    f"patches/{patch_file.name}: failed to read HEAD of {rel_str(root, repo_dir)}"
                )
                continue
            actual_rev = head_res.stdout.strip()
            if expected_rev and actual_rev != expected_rev:
                errors.append(
                    f"patches/{patch_file.name}: {rel_str(root, repo_dir)} HEAD ({actual_rev}) != "
                    f"BASE_REVS {rev_key} ({expected_rev})"
                )
                continue

            try:
                actual_patch, actual_files = diff_repo_patch(repo_dir, excl, td_path, name)
            except (OSError, subprocess.SubprocessError) as exc:
                errors.append(
                    f"patches/{patch_file.name}: failed to compute working tree diff ({exc})"
                )
                continue

            if actual_patch.startswith(b"Subproject commit ") or b"\nSubproject commit " in actual_patch:
                errors.append(
                    f"patches/{patch_file.name}: working tree diff contains forbidden Subproject commit entry"
                )
                continue

            expected_patch = patch_file.read_bytes()
            if actual_patch == expected_patch:
                continue

            numstat_res = subprocess.run(
                ["git", "-C", str(repo_dir), "apply", "--numstat", "-z", str(patch_file)],
                capture_output=True,
            )
            if numstat_res.returncode == 0:
                patch_files = parse_numstat_paths(numstat_res.stdout)
                only_live = sorted(actual_files - patch_files)
                only_patch = sorted(patch_files - actual_files)
                parts: list[str] = []
                if only_live:
                    parts.append(f"only in working tree: {', '.join(only_live[:10])}")
                if only_patch:
                    parts.append(f"only in patch: {', '.join(only_patch[:10])}")
                if parts:
                    errors.append(
                        f"patches/{patch_file.name}: out of sync with {rel_str(root, repo_dir)} "
                        f"({'; '.join(parts)}); run tools/export-patches.sh"
                    )
                    continue
            errors.append(
                f"patches/{patch_file.name}: content differs from {rel_str(root, repo_dir)} "
                "working tree diff; run tools/export-patches.sh"
            )


def is_ignored_crate_build_artifact(rel_path: str) -> bool:
    parts = Path(rel_path).parts
    if len(parts) >= 3 and parts[0] == "crates" and parts[2] == "target":
        return True
    if len(parts) == 3 and parts[0] == "crates" and parts[2] == "Cargo.lock":
        return True
    if "__pycache__" in parts or rel_path.endswith((".pyc", ".pyo", ".orig", ".bak")):
        return True
    return False


def check_git_clean_tree_completeness(
    root: Path, errors: list[str], skipped: list[str]
) -> None:
    if not is_git_worktree(root):
        skipped.append("git clean-tree completeness check (not a git worktree)")
        return

    try:
        ignored_raw = subprocess.run(
            ["git", "-C", str(root), "ls-files", "--others", "--ignored", "--exclude-standard", "-z", "--", "crates/"],
            capture_output=True,
            check=True,
            timeout=15,
        ).stdout
    except (OSError, subprocess.SubprocessError) as exc:
        errors.append(f"git clean-tree check: failed to list ignored files ({exc})")
        return

    ignored_sources: list[str] = []
    for raw in ignored_raw.split(b"\0"):
        if not raw:
            continue
        rel = raw.decode("utf-8", errors="surrogateescape")
        if is_ignored_crate_build_artifact(rel):
            continue
        if Path(rel).suffix in SOURCE_EXTS:
            ignored_sources.append(rel)
    if ignored_sources:
        errors.append(
            f"crates/: {len(ignored_sources)} source file(s) ignored by .gitignore and missing from git "
            f"({', '.join(ignored_sources[:10])})"
        )

    head_ok = subprocess.run(
        ["git", "-C", str(root), "rev-parse", "--verify", "HEAD"],
        capture_output=True,
        text=True,
        timeout=15,
    )
    if head_ok.returncode != 0:
        skipped.append("git archive HEAD mod completeness check (no HEAD commit)")
        return

    tracked_raw = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-z", "--", "crates/"],
        capture_output=True,
        check=True,
        timeout=15,
    ).stdout
    tracked_set = {
        raw.decode("utf-8", errors="surrogateescape")
        for raw in tracked_raw.split(b"\0")
        if raw
    }

    with tempfile.TemporaryDirectory(prefix="sylixos-archive-check-") as td:
        tar_path = Path(td) / "crates.tar"
        arch_res = subprocess.run(
            ["git", "-C", str(root), "archive", "--format=tar", "-o", str(tar_path), "HEAD", "crates"],
            capture_output=True,
            text=True,
            timeout=30,
        )
        if arch_res.returncode != 0:
            skipped.append("git archive HEAD crates/ check (crates/ not in HEAD)")
            return
        with tarfile.open(tar_path, "r") as tf:
            archived_files = {m.name.lstrip("./") for m in tf.getmembers() if m.isfile()}

    worktree_dirty_raw = subprocess.run(
        ["git", "-C", str(root), "status", "--porcelain", "-z", "--", "crates/"],
        capture_output=True,
        check=True,
        timeout=15,
    ).stdout
    dirty_crates: set[str] = set()
    for raw in worktree_dirty_raw.split(b"\0"):
        if len(raw) < 4:
            continue
        p = raw[3:].decode("utf-8", errors="surrogateescape")
        parts = Path(p).parts
        if len(parts) >= 2 and parts[0] == "crates":
            dirty_crates.add(parts[1])

    for rel in sorted(tracked_set):
        if not rel.endswith(".rs"):
            continue
        parts = Path(rel).parts
        if len(parts) < 3 or parts[0] != "crates":
            continue
        crate_name = parts[1]
        if "tests" in parts[2:] or "benches" in parts[2:] or "examples" in parts[2:]:
            continue
        full_path = root / rel
        if not full_path.is_file():
            continue
        text = full_path.read_text(encoding="utf-8", errors="replace")
        parent_rel = Path(rel).parent
        stem = Path(rel).stem
        search_dirs = [parent_rel]
        if stem not in ("lib", "main", "mod"):
            search_dirs.append(parent_rel / stem)
        check_pool = tracked_set if crate_name in dirty_crates else archived_files
        prev_attr = ""
        for lineno, line in enumerate(text.splitlines(), 1):
            s = line.strip()
            if s.startswith("#["):
                prev_attr += " " + s
                continue
            m = MOD_DECL_RE.match(line)
            if m:
                mod_name = m.group(1)
                if "path" not in prev_attr and "cfg(test)" not in prev_attr:
                    cand_rels = []
                    for sd in search_dirs:
                        cand_rels.append((sd / f"{mod_name}.rs").as_posix())
                        cand_rels.append((sd / mod_name / "mod.rs").as_posix())
                    worktree_exists = [c for c in cand_rels if (root / c).is_file()]
                    if worktree_exists and not any(c in check_pool for c in worktree_exists):
                        errors.append(
                            f"{rel}:{lineno}: module '{mod_name}' exists on disk ({worktree_exists[0]}) "
                            "but is missing from git clean tree"
                        )
            if s and not s.startswith("//"):
                prev_attr = ""


def check_tokio_main(root: Path, errors: list[str]) -> None:
    tests_dir = root / "tests"
    if not tests_dir.is_dir():
        return
    for path in sorted(tests_dir.rglob("*.rs")):
        if "target" in path.relative_to(root).parts:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            if TOKIO_MAIN_RE.search(line):
                errors.append(
                    f"{rel_str(root, path)}:{lineno}: forbidden #[tokio::main]; "
                    "parse CLI args before starting runtime, build via tokio::runtime::Builder, "
                    "and call shutdown_timeout before exit"
                )


def scan_python_comments(text: str) -> list[tuple[int, str]]:
    found: list[tuple[int, str]] = []
    try:
        tokens = tokenize.generate_tokens(io.StringIO(text).readline)
        for tok in tokens:
            if tok.type == tokenize.COMMENT:
                if tok.start[0] == 1 and tok.string.startswith("#!"):
                    continue
                found.append((tok.start[0], tok.string.strip()))
    except tokenize.TokenError as exc:
        found.append((1, f"tokenize error: {exc}"))
    return found


def scan_shell_comments(text: str) -> list[tuple[int, str]]:
    found: list[tuple[int, str]] = []
    heredoc_delim: str | None = None
    heredoc_strip_tabs = False
    for lineno, line in enumerate(text.splitlines(), 1):
        if heredoc_delim is not None:
            check_line = line.lstrip("\t") if heredoc_strip_tabs else line
            if check_line == heredoc_delim:
                heredoc_delim = None
                heredoc_strip_tabs = False
            continue
        if lineno == 1 and line.startswith("#!"):
            continue
        stripped = line.lstrip()
        if stripped.startswith("#"):
            found.append((lineno, stripped))
            continue
        m = HEREDOC_START_RE.search(line)
        if m:
            heredoc_strip_tabs = m.group(0).startswith("<<-")
            heredoc_delim = m.group(2)
    return found


def scan_c_rust_comments(text: str, is_rust: bool) -> list[tuple[int, str]]:
    found: list[tuple[int, str]] = []
    n = len(text)
    i = 0
    lineno = 1
    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""
        if ch == "\n":
            lineno += 1
            i += 1
            continue
        if ch == '"':
            if is_rust and i > 0 and text[i - 1] == "r":
                i += 1
                while i < n:
                    if text[i] == "\n":
                        lineno += 1
                    elif text[i] == '"':
                        i += 1
                        break
                    i += 1
                continue
            i += 1
            while i < n:
                c = text[i]
                if c == "\\" and i + 1 < n:
                    if text[i + 1] == "\n":
                        lineno += 1
                    i += 2
                    continue
                if c == "\n":
                    lineno += 1
                if c == '"':
                    i += 1
                    break
                i += 1
            continue
        if is_rust and ch == "r" and nxt == "#":
            hashes = 0
            k = i + 1
            while k < n and text[k] == "#":
                hashes += 1
                k += 1
            if k < n and text[k] == '"':
                close = '"' + ("#" * hashes)
                i = k + 1
                while i < n:
                    if text.startswith(close, i):
                        i += len(close)
                        break
                    if text[i] == "\n":
                        lineno += 1
                    i += 1
                continue
        if ch == "'":
            if is_rust and i + 1 < n and text[i + 1] != "\\" and (i + 2 >= n or text[i + 2] != "'"):
                i += 1
                continue
            i += 1
            while i < n:
                c = text[i]
                if c == "\\" and i + 1 < n:
                    if text[i + 1] == "\n":
                        lineno += 1
                    i += 2
                    continue
                if c == "\n":
                    lineno += 1
                    i += 1
                    break
                if c == "'":
                    i += 1
                    break
                i += 1
            continue
        if ch == "/" and nxt == "/":
            end = text.find("\n", i)
            snippet = text[i:] if end == -1 else text[i:end]
            found.append((lineno, snippet.strip()))
            i = n if end == -1 else end
            continue
        if ch == "/" and nxt == "*":
            end = text.find("*/", i + 2)
            snippet = text[i:i + 40].replace("\n", " ")
            found.append((lineno, snippet.strip()))
            if end == -1:
                break
            lineno += text.count("\n", i, end + 2)
            i = end + 2
            continue
        i += 1
    return found


def iter_policy_files(root: Path) -> list[Path]:
    files: list[Path] = []
    tools_dir = root / "tools"
    if tools_dir.is_dir():
        for p in sorted(tools_dir.rglob("*")):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(tools_dir).parts
            if "__pycache__" in rel_parts or "target" in rel_parts:
                continue
            if p.suffix in {".py", ".sh", ".rs", ".c"} or p.name in LD_SCRIPT_NAMES:
                files.append(p)
    tests_dir = root / "tests"
    if tests_dir.is_dir():
        for p in sorted(tests_dir.rglob("*")):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(root).parts
            if "target" in rel_parts or "__pycache__" in rel_parts:
                continue
            if p.suffix in {".rs", ".c", ".toml", ".md"}:
                files.append(p)
    crates_dir = root / "crates"
    if crates_dir.is_dir():
        for p in sorted(crates_dir.rglob("*.rs")):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(crates_dir).parts
            if (len(rel_parts) >= 2 and rel_parts[1] == "target") or "__pycache__" in rel_parts:
                continue
            if p.name.startswith("sylixos") or "sylixos" in rel_parts[:-1]:
                files.append(p)
    docs_dir = root / "docs"
    if docs_dir.is_dir():
        for p in sorted(docs_dir.rglob("*.md")):
            if p.is_file():
                files.append(p)
    for extra in (
        root / "crates" / "patch-crates-io.toml",
        root / "crates" / "UPSTREAM.toml",
        root / "README.md",
    ):
        if extra.is_file():
            files.append(extra)
    return files


def is_python_script(path: Path) -> bool:
    if path.suffix == ".py":
        return True
    if path.name in LD_SCRIPT_NAMES:
        first = path.read_text(encoding="utf-8", errors="replace").splitlines()[:1]
        return bool(first and "python" in first[0])
    return False


def check_paths_policy_and_comments(root: Path, errors: list[str]) -> None:
    for path in iter_policy_files(root):
        text = path.read_text(encoding="utf-8", errors="replace")
        rel = rel_str(root, path)
        for lineno, line in enumerate(text.splitlines(), 1):
            if PERSONAL_PATH_RE.search(line):
                errors.append(
                    f"{rel}:{lineno}: hardcoded personal path; "
                    "use environment variables or CLI flags instead"
                )
            if FORBIDDEN_TOOL_RE.search(line):
                errors.append(
                    f"{rel}:{lineno}: forbidden reference to '{FORBIDDEN_TOOL_TOKEN}'; "
                    "keep toolchain standalone and decoupled"
                )
            for m_ip in IPV4_RE.finditer(line):
                ip_tok = m_ip.group(1)
                if is_forbidden_private_ip(ip_tok):
                    errors.append(
                        f"{rel}:{lineno}: forbidden private/intranet IP '{ip_tok}'; "
                        "use CLI flags, env vars, or RFC 5737 documentation IPs"
                    )

        if path.suffix in {".toml", ".md"}:
            continue
        if is_python_script(path):
            comments = scan_python_comments(text)
        elif path.suffix == ".sh":
            comments = scan_shell_comments(text)
        elif path.suffix == ".rs":
            comments = scan_c_rust_comments(text, is_rust=True)
        elif path.suffix == ".c":
            comments = scan_c_rust_comments(text, is_rust=False)
        else:
            comments = []

        for lineno, snippet in comments:
            errors.append(
                f"{rel}:{lineno}: forbidden comment '{snippet[:60]}'; "
                "remove comments (only line-1 shebang is allowed)"
            )


def list_crate_dirs(root: Path) -> list[str]:
    crates_dir = root / "crates"
    if not crates_dir.is_dir():
        return []
    return sorted(
        p.name for p in crates_dir.iterdir() if p.is_dir() and p.name != "__pycache__"
    )


def read_crate_version(cargo_toml: Path) -> str | None:
    _, ver = read_crate_package_meta(cargo_toml)
    return ver


def check_readme_crate_list(root: Path, errors: list[str]) -> None:
    readme = root / "README.md"
    if not readme.is_file():
        errors.append("missing README.md; document all patched crates there")
        return

    actual_dirs = list_crate_dirs(root)
    actual_set = set(actual_dirs)
    text = readme.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()

    count_matches = list(README_CRATE_COUNT_RE.finditer(text))
    if not count_matches:
        errors.append(
            "README.md: missing total crate count declaration matching '全部 <N> 个补丁 crate'"
        )
    else:
        for m in count_matches:
            declared = int(m.group(1))
            if declared != len(actual_dirs):
                errors.append(
                    f"README.md: declared patch crate count {declared} does not match "
                    f"crates/ directory count {len(actual_dirs)}"
                )

    section_start: int | None = None
    for idx, line in enumerate(lines):
        if line.strip() == README_CRATE_SECTION_HEADING:
            section_start = idx + 1
            break
    if section_start is None:
        errors.append(
            f"README.md: missing section heading '{README_CRATE_SECTION_HEADING}'"
        )
        return

    section_end = len(lines)
    for idx in range(section_start, len(lines)):
        if README_SECTION_END_RE.match(lines[idx]):
            section_end = idx
            break
    section_lines = lines[section_start:section_end]

    for offset, line in enumerate(section_lines):
        lineno = section_start + offset + 1
        sm = README_SHORTHAND_VER_RE.search(line)
        if sm:
            errors.append(
                f"README.md:{lineno}: shorthand crate version '{sm.group(0)}' is forbidden; "
                "expand to explicit '<crate-dir>`（<semver>）' entries"
            )

    section_text = "\n".join(section_lines)
    readme_versions: dict[str, str] = {}
    for m in README_CRATE_ENTRY_RE.finditer(section_text):
        name = m.group(1)
        ver = m.group(2)
        if name in readme_versions:
            errors.append(
                f"README.md: duplicate patch crate entry '{name}' in '{README_CRATE_SECTION_HEADING}'"
            )
            continue
        readme_versions[name] = ver

    readme_set = set(readme_versions)
    for missing in sorted(actual_set - readme_set):
        errors.append(
            f"README.md: crate '{missing}' exists under crates/ but is missing from "
            f"'{README_CRATE_SECTION_HEADING}'"
        )
    for extra in sorted(readme_set - actual_set):
        errors.append(
            f"README.md: crate '{extra}' is listed in '{README_CRATE_SECTION_HEADING}' "
            "but does not exist under crates/"
        )

    for name in sorted(actual_set & readme_set):
        cargo_toml = root / "crates" / name / "Cargo.toml"
        actual_ver = read_crate_version(cargo_toml)
        if actual_ver is None:
            errors.append(
                f"crates/{name}/Cargo.toml: unable to read [package] version for README comparison"
            )
            continue
        listed_ver = readme_versions[name]
        if listed_ver != actual_ver:
            errors.append(
                f"README.md: crate '{name}' version '{listed_ver}' does not match "
                f"crates/{name}/Cargo.toml version '{actual_ver}'"
            )


def rustc_has_sylixos_target(rustc_bin: str) -> bool | None:
    try:
        res = subprocess.run(
            [rustc_bin, "--print", "target-list"],
            capture_output=True,
            text=True,
            timeout=15,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    if res.returncode != 0:
        return None
    return SYLIXOS_TARGET_NAME in res.stdout.splitlines()


def resolve_host_toolchain() -> tuple[str, str] | None:
    base_env = os.environ.copy()
    base_env.pop("RUSTUP_TOOLCHAIN", None)
    base_env.pop("CARGO_BUILD_TARGET", None)

    rustup = shutil.which("rustup")
    if rustup:
        candidates: list[tuple[str, str]] = []
        try:
            r_res = subprocess.run(
                [rustup, "which", "rustc"],
                env=base_env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            c_res = subprocess.run(
                [rustup, "which", "cargo"],
                env=base_env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            if r_res.returncode == 0 and c_res.returncode == 0:
                candidates.append((r_res.stdout.strip(), c_res.stdout.strip()))
        except (OSError, subprocess.SubprocessError):
            pass

        try:
            tl = subprocess.run(
                [rustup, "toolchain", "list"],
                env=base_env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            if tl.returncode == 0:
                tc_names: list[str] = []
                for line in tl.stdout.splitlines():
                    parts = line.split()
                    if not parts:
                        continue
                    tc = parts[0]
                    if "sylixos" in tc.lower():
                        continue
                    if "(default)" in line:
                        tc_names.insert(0, tc)
                    else:
                        tc_names.append(tc)
                for tc in tc_names:
                    r_res = subprocess.run(
                        [rustup, "which", "--toolchain", tc, "rustc"],
                        env=base_env,
                        capture_output=True,
                        text=True,
                        timeout=15,
                    )
                    c_res = subprocess.run(
                        [rustup, "which", "--toolchain", tc, "cargo"],
                        env=base_env,
                        capture_output=True,
                        text=True,
                        timeout=15,
                    )
                    if r_res.returncode == 0 and c_res.returncode == 0:
                        candidates.append((r_res.stdout.strip(), c_res.stdout.strip()))
        except (OSError, subprocess.SubprocessError):
            pass

        seen: set[tuple[str, str]] = set()
        for rustc_bin, cargo_bin in candidates:
            if not rustc_bin or not cargo_bin or (rustc_bin, cargo_bin) in seen:
                continue
            seen.add((rustc_bin, cargo_bin))
            if not (os.access(rustc_bin, os.X_OK) and os.access(cargo_bin, os.X_OK)):
                continue
            has_sylixos = rustc_has_sylixos_target(rustc_bin)
            if has_sylixos is False:
                return rustc_bin, cargo_bin

    rustc_bin = shutil.which("rustc")
    cargo_bin = shutil.which("cargo")
    if rustc_bin and cargo_bin:
        has_sylixos = rustc_has_sylixos_target(rustc_bin)
        if has_sylixos is False:
            return rustc_bin, cargo_bin
    return None


def crate_denies_unexpected_cfgs(crate_dir: Path) -> bool:
    cargo_toml = crate_dir / "Cargo.toml"
    if cargo_toml.is_file():
        try:
            data = tomllib.loads(cargo_toml.read_text(encoding="utf-8", errors="replace"))
        except tomllib.TOMLDecodeError:
            data = {}
        lints = data.get("lints")
        if isinstance(lints, dict):
            rust_lints = lints.get("rust")
            if isinstance(rust_lints, dict):
                uc = rust_lints.get("unexpected_cfgs")
                if uc == "deny":
                    return True
                if isinstance(uc, dict) and uc.get("level") == "deny":
                    return True

    for entry in (crate_dir / "src" / "lib.rs", crate_dir / "src" / "main.rs"):
        if not entry.is_file():
            continue
        text = entry.read_text(encoding="utf-8", errors="replace")
        if DENY_UNEXPECTED_CFGS_RE.search(text):
            return True
    return False


def crate_uses_sylixos_cfg(crate_dir: Path) -> bool:
    for dirpath, dirnames, filenames in os.walk(crate_dir):
        cur = Path(dirpath)
        rel = cur.relative_to(crate_dir)
        if not rel.parts:
            dirnames[:] = [d for d in dirnames if d not in {"target", ".git", "__pycache__"}]
        else:
            dirnames[:] = [d for d in dirnames if d not in {".git", "__pycache__"}]
        for fname in filenames:
            if not fname.endswith(".rs"):
                continue
            text = (cur / fname).read_text(encoding="utf-8", errors="replace")
            if SYLIXOS_CFG_RE.search(text):
                return True
    return False


def discover_host_check_crates(root: Path) -> list[str]:
    crates_dir = root / "crates"
    selected: set[str] = set()
    for name in list_crate_dirs(root):
        crate_dir = crates_dir / name
        if name == "aws-lc-sys" and not crate_uses_sylixos_cfg(crate_dir):
            continue
        if crate_denies_unexpected_cfgs(crate_dir) or crate_uses_sylixos_cfg(crate_dir):
            selected.add(name)
    for name in HOST_CHECK_CORE_CRATES:
        if (crates_dir / name).is_dir():
            selected.add(name)
    return sorted(selected)


def make_crate_copy_ignore(crate_root: Path):
    def _ignore(dirpath: str, names: list[str]) -> list[str]:
        dp = Path(dirpath)
        ignored: list[str] = []
        for name in names:
            if name in {".git", "__pycache__", ".cargo-ok"} or name.endswith((".pyc", ".pyo")):
                ignored.append(name)
            elif name == "target" and dp == crate_root:
                ignored.append(name)
        return ignored

    return _ignore


def copy_crate_for_host_check(root: Path, name: str, dest: Path, use_git_archive: bool) -> None:
    if use_git_archive:
        with tempfile.TemporaryDirectory(prefix="sylixos-crate-arch-") as tmp:
            tar_path = Path(tmp) / f"{name}.tar"
            res = subprocess.run(
                ["git", "-C", str(root), "archive", "--format=tar", "-o", str(tar_path), "HEAD", f"crates/{name}"],
                capture_output=True,
                text=True,
                timeout=30,
            )
            if res.returncode == 0:
                extract_root = Path(tmp) / "out"
                extract_root.mkdir()
                with tarfile.open(tar_path, "r") as tf:
                    if hasattr(tarfile, "data_filter"):
                        tf.extractall(extract_root, filter="data")
                    else:
                        tf.extractall(extract_root)
                extracted = extract_root / "crates" / name
                if extracted.is_dir():
                    shutil.copytree(extracted, dest)
                    return
    src_crate = root / "crates" / name
    shutil.copytree(src_crate, dest, ignore=make_crate_copy_ignore(src_crate))


def check_host_unexpected_cfgs(root: Path, errors: list[str]) -> None:
    targets = discover_host_check_crates(root)
    if not targets:
        return

    toolchain = resolve_host_toolchain()
    if toolchain is None:
        errors.append(
            "host check: unable to locate a host default rustc/cargo without "
            f"'{SYLIXOS_TARGET_NAME}' in target-list; pass --skip-host-check to bypass"
        )
        return

    host_rustc, host_cargo = toolchain
    libc_dir = root / "crates" / "libc"

    git_repo = is_git_worktree(root)
    dirty_crates: set[str] = set()
    has_head = False
    if git_repo:
        head_res = subprocess.run(
            ["git", "-C", str(root), "rev-parse", "--verify", "HEAD"],
            capture_output=True,
            text=True,
            timeout=15,
        )
        has_head = head_res.returncode == 0
        if has_head:
            st_raw = subprocess.run(
                ["git", "-C", str(root), "status", "--porcelain", "-z", "--", "crates/"],
                capture_output=True,
                check=True,
                timeout=15,
            ).stdout
            for raw in st_raw.split(b"\0"):
                if len(raw) < 4:
                    continue
                p = raw[3:].decode("utf-8", errors="surrogateescape")
                parts = Path(p).parts
                if len(parts) >= 2 and parts[0] == "crates":
                    dirty_crates.add(parts[1])

    with tempfile.TemporaryDirectory(prefix="sylixos-host-check-") as td:
        td_path = Path(td)
        env = os.environ.copy()
        env.pop("RUSTUP_TOOLCHAIN", None)
        env.pop("CARGO_BUILD_TARGET", None)
        env.pop("RUSTFLAGS", None)
        env.pop("CARGO_ENCODED_RUSTFLAGS", None)
        env["RUSTC"] = host_rustc
        env["CARGO_TARGET_DIR"] = str(td_path / "target")

        for name in targets:
            ws = td_path / f"ws_{name}"
            use_archive = git_repo and has_head and name not in dirty_crates
            copy_crate_for_host_check(root, name, ws, use_git_archive=use_archive)
            lock_file = ws / "Cargo.lock"
            if lock_file.exists():
                lock_file.unlink()
            try:
                manifest = tomllib.loads((ws / "Cargo.toml").read_text(encoding="utf-8", errors="replace"))
            except tomllib.TOMLDecodeError:
                manifest = {}
            if "workspace" not in manifest and name != "libc" and libc_dir.is_dir():
                cargo_cfg_dir = ws / ".cargo"
                cargo_cfg_dir.mkdir(exist_ok=True)
                (cargo_cfg_dir / "config.toml").write_text(
                    f'[patch.crates-io]\nlibc = {{ path = "{libc_dir.as_posix()}" }}\n',
                    encoding="utf-8",
                )

            base_cmd = [host_cargo, "check", "--lib", "--manifest-path", str(ws / "Cargo.toml")]
            res = subprocess.run(
                base_cmd[:3] + ["--offline"] + base_cmd[3:],
                cwd=ws,
                env=env,
                capture_output=True,
                text=True,
            )
            if res.returncode != 0:
                lower_err = res.stderr.lower()
                if any(tok in lower_err for tok in OFFLINE_MISSING_TOKENS):
                    res = subprocess.run(
                        base_cmd,
                        cwd=ws,
                        env=env,
                        capture_output=True,
                        text=True,
                    )

            unexp_errors = [
                ln.strip()
                for ln in res.stderr.splitlines()
                if ("unexpected_cfgs" in ln or "unexpected `cfg`" in ln)
                and ln.lstrip().startswith(("error", "warning"))
            ]
            if res.returncode != 0 or unexp_errors:
                detail_lines = unexp_errors[:3]
                if not detail_lines:
                    detail_lines = [
                        ln.strip()
                        for ln in res.stderr.splitlines()
                        if ln.lstrip().startswith("error")
                    ][:3]
                detail = " | ".join(detail_lines) if detail_lines else f"exit code {res.returncode}"
                errors.append(
                    f"crates/{name}: host rustc check failed ({detail})"
                )


def collect_libc_tree(root: Path) -> dict[str, bytes]:
    items: dict[str, bytes] = {}
    for dirpath, dirnames, filenames in os.walk(root):
        cur = Path(dirpath)
        rel = cur.relative_to(root)
        if not rel.parts:
            dirnames[:] = sorted(d for d in dirnames if d not in {"target", ".git", "__pycache__"})
        else:
            dirnames[:] = sorted(d for d in dirnames if d not in {".git", "__pycache__"})
        for name in sorted(filenames):
            if name == ".cargo-ok" or name.endswith((".pyc", ".pyo")):
                continue
            p = cur / name
            key = (rel / name).as_posix()
            if p.is_symlink():
                items[key] = b"SYMLINK:" + os.readlink(p).encode("utf-8", errors="surrogateescape")
            else:
                items[key] = p.read_bytes()
    return items


def compare_trees(
    src_dir: Path,
    dst_dir: Path,
    src_label: str,
    dst_label: str,
    errors: list[str],
) -> None:
    src_files = collect_libc_tree(src_dir)
    dst_files = collect_libc_tree(dst_dir)
    only_src = sorted(set(src_files) - set(dst_files))
    only_dst = sorted(set(dst_files) - set(src_files))
    diff_files = sorted(
        k for k in set(src_files) & set(dst_files) if src_files[k] != dst_files[k]
    )

    if only_src:
        errors.append(
            f"{dst_label}: missing {len(only_src)} file(s) from {src_label} "
            f"({', '.join(only_src[:20])})"
        )
    if only_dst:
        errors.append(
            f"{dst_label}: has {len(only_dst)} extra file(s) not in {src_label} "
            f"({', '.join(only_dst[:20])})"
        )
    if diff_files:
        errors.append(
            f"{dst_label}: {len(diff_files)} file(s) differ from {src_label} "
            f"({', '.join(diff_files[:20])})"
        )


def check_dist_sync(
    root: Path, require_dist: bool, errors: list[str], skipped: list[str]
) -> None:
    dist_tc = root / DIST_TOOLCHAIN_REL
    dist_lib = root / DIST_RUST_LIB_REL
    dist_libc = root / DIST_LIBC_REL
    src_libc = root / "crates" / "libc"

    if not dist_tc.is_dir():
        msg = f"missing {DIST_TOOLCHAIN_REL.as_posix()}"
        if require_dist:
            errors.append(f"{msg}; build toolchain first")
        else:
            skipped.append(f"dist sync ({msg}; pass --require-dist to enforce)")
        return

    manifest_path = root / DIST_MANIFEST_REL
    if not manifest_path.is_file():
        errors.append(f"missing {DIST_MANIFEST_REL.as_posix()}; rebuild toolchain to generate MANIFEST.json")
    else:
        raw_manifest = manifest_path.read_text(encoding="utf-8", errors="replace")
        if PERSONAL_PATH_RE.search(raw_manifest):
            errors.append(f"{DIST_MANIFEST_REL.as_posix()}: contains hardcoded personal host path")
        try:
            mdata = json.loads(raw_manifest)
        except json.JSONDecodeError as exc:
            errors.append(f"{DIST_MANIFEST_REL.as_posix()}: invalid JSON ({exc})")
        else:
            for req_key in ("schema_version", "dist_name", "targets", "base_revs", "artifacts_sha256"):
                if req_key not in mdata:
                    errors.append(f"{DIST_MANIFEST_REL.as_posix()}: missing required key '{req_key}'")

    dist_ld = root / DIST_LD_REL
    if not dist_ld.is_file():
        errors.append(f"missing {DIST_LD_REL.as_posix()}")
    elif not os.access(dist_ld, os.X_OK) or not is_elf_binary(dist_ld):
        errors.append(f"{DIST_LD_REL.as_posix()}: must be an executable native ELF binary (not a script)")

    dist_x86_lib = root / DIST_X86_64_LIB_REL
    dist_x86_ld = root / DIST_X86_64_LD_REL
    if dist_x86_lib.is_dir():
        if not dist_x86_ld.is_file():
            errors.append(f"missing {DIST_X86_64_LD_REL.as_posix()} for packaged x86_64 target")
        elif not os.access(dist_x86_ld, os.X_OK) or not is_elf_binary(dist_x86_ld):
            errors.append(f"{DIST_X86_64_LD_REL.as_posix()}: must be an executable native ELF binary")
    elif dist_x86_ld.is_file() and (not os.access(dist_x86_ld, os.X_OK) or not is_elf_binary(dist_x86_ld)):
        errors.append(f"{DIST_X86_64_LD_REL.as_posix()}: must be an executable native ELF binary")

    src_patch_toml = root / "crates" / "patch-crates-io.toml"
    dist_patch_toml = root / DIST_SHARE_PATCH_REL
    if src_patch_toml.is_file():
        if not dist_patch_toml.is_file():
            errors.append(f"missing {DIST_SHARE_PATCH_REL.as_posix()}")
        elif src_patch_toml.read_bytes() != dist_patch_toml.read_bytes():
            errors.append(
                f"{DIST_SHARE_PATCH_REL.as_posix()}: differs from crates/patch-crates-io.toml"
            )

    if not dist_lib.is_dir():
        if require_dist:
            errors.append(
                f"missing {DIST_RUST_LIB_REL.as_posix()}; refresh rust-src"
            )
        else:
            skipped.append(f"dist rust-src sync (missing {DIST_RUST_LIB_REL.as_posix()})")
        return
    if not dist_libc.is_dir():
        errors.append(
            f"missing {DIST_LIBC_REL.as_posix()}; refresh rust-src via tools/build-toolchain.sh --rust-src-only"
        )
    elif src_libc.is_dir():
        compare_trees(src_libc, dist_libc, "crates/libc", DIST_LIBC_REL.as_posix(), errors)

    src_std = root / SRC_STD_REL
    dist_std = root / DIST_STD_REL
    if src_std.is_dir():
        if not dist_std.is_dir():
            errors.append(
                f"missing {DIST_STD_REL.as_posix()}; refresh rust-src via tools/build-toolchain.sh --rust-src-only"
            )
        else:
            compare_trees(src_std, dist_std, SRC_STD_REL.as_posix(), DIST_STD_REL.as_posix(), errors)
    else:
        skipped.append(f"dist std sync ({SRC_STD_REL.as_posix()} not present)")


def check_leftovers(root: Path, errors: list[str], skipped: list[str]) -> None:
    tracked_crate_locks: set[str] | None = None
    if is_git_worktree(root):
        try:
            res = subprocess.run(
                ["git", "-C", str(root), "ls-files", "-z", "--", "crates/*/Cargo.lock"],
                capture_output=True,
                check=True,
                timeout=15,
            )
            tracked_crate_locks = {
                raw.decode("utf-8", errors="surrogateescape")
                for raw in res.stdout.split(b"\0")
                if raw
            }
        except (OSError, subprocess.SubprocessError):
            tracked_crate_locks = None
    if tracked_crate_locks is None:
        skipped.append("untracked crate Cargo.lock check (not a git worktree)")

    for dirpath, dirnames, filenames in os.walk(root):
        cur = Path(dirpath)
        rel = cur.relative_to(root)
        parts = rel.parts
        if not parts:
            dirnames[:] = [d for d in dirnames if d not in SKIP_TOP_DIRS]

        for d in list(dirnames):
            if d == "__pycache__":
                errors.append(
                    f"{rel_str(root, cur / d)}: forbidden '__pycache__' directory; "
                    "remove it and run Python with PYTHONDONTWRITEBYTECODE=1"
                )
                dirnames.remove(d)
                continue
            if d == "target":
                is_forbidden_target = False
                if not parts:
                    is_forbidden_target = True
                elif parts[0] == "tests" and parts[-1] != "src":
                    is_forbidden_target = True
                elif len(parts) == 2 and parts[0] in ("tools", "crates"):
                    is_forbidden_target = True
                if is_forbidden_target:
                    errors.append(
                        f"{rel_str(root, cur / d)}: forbidden leftover 'target' build directory; "
                        "use external CARGO_TARGET_DIR and remove it"
                    )
                    dirnames.remove(d)

        for fname in filenames:
            fpath = cur / fname
            if fname in FORBIDDEN_FILE_NAMES or fpath.suffix in FORBIDDEN_SUFFIXES:
                errors.append(
                    f"{rel_str(root, fpath)}: forbidden leftover artifact; remove it"
                )
            elif fname == "Cargo.lock" and len(parts) == 2 and parts[0] == "crates":
                if tracked_crate_locks is not None:
                    rel_posix = (rel / fname).as_posix()
                    if rel_posix not in tracked_crate_locks:
                        errors.append(
                            f"{rel_str(root, fpath)}: forbidden leftover untracked crate Cargo.lock; remove it"
                        )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify SylixOS Rust toolchain repository invariants."
    )
    parser.add_argument(
        "--root",
        default=str(Path(__file__).resolve().parent.parent),
        help="Repository root directory to inspect (default: script parent dir)",
    )
    parser.add_argument(
        "--skip-host-check",
        action="store_true",
        help="Skip host default rustc unexpected_cfgs check on patched crates",
    )
    parser.add_argument(
        "--require-dist",
        action="store_true",
        help="Fail if dist toolchain directory or rust-src is not present",
    )
    parser.add_argument(
        "--require-source",
        action="store_true",
        help="Fail if rust/ or rust/library/backtrace git worktrees are not present",
    )
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Enforce strict CI invariants (forbid --skip-host-check, require UPSTREAM.toml, report all skips)",
    )
    args = parser.parse_args()
    root = Path(args.root).resolve()
    if not root.is_dir():
        sys.stderr.write(f"error: root directory does not exist: {root}\n")
        return 1

    errors: list[str] = []
    skipped: list[str] = []
    if args.strict and args.skip_host_check:
        errors.append("--strict cannot be combined with --skip-host-check")

    check_patch_manifest(root, errors)
    check_upstream_manifest(root, args.strict, errors, skipped)
    check_readme_crate_list(root, errors)
    check_patches_metadata(root, errors)
    check_patches_sync(root, args.require_source, errors, skipped)
    check_git_clean_tree_completeness(root, errors, skipped)
    check_tokio_main(root, errors)
    check_paths_policy_and_comments(root, errors)
    check_dist_sync(root, args.require_dist, errors, skipped)
    if args.skip_host_check:
        skipped.append("host default rustc unexpected_cfgs check (--skip-host-check)")
    else:
        check_host_unexpected_cfgs(root, errors)
    check_leftovers(root, errors, skipped)

    for s in skipped:
        print(f"SKIPPED: {s}")

    if errors:
        for err in errors:
            sys.stderr.write(f"FAIL: {err}\n")
        sys.stderr.write(f"repo check FAILED ({len(errors)} issue(s))\n")
        return 1

    print(f"repo check PASSED: {root} (skipped={len(skipped)})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
