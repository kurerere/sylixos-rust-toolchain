#!/usr/bin/env python3
import argparse
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import urllib.error
import urllib.request
from pathlib import Path

DEFAULT_REPO_URL = "https://github.com/kurerere/sylixos-rust-toolchain"
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
PATCH_ENTRY_RE = re.compile(
    r'^\s*([A-Za-z0-9_-]+)\s*=\s*\{([^}]*)\}\s*$'
)
FIELD_STR_RE = re.compile(r'([A-Za-z0-9_-]+)\s*=\s*"([^"]*)"')
TOP_IGNORED_FILES = {"Cargo.lock", "Cargo.toml.orig", ".cargo_vcs_info.json"}
ANY_IGNORED_FILES = {".cargo-ok"}
ANY_IGNORED_SUFFIXES = {".pyc", ".pyo"}
OPTIONAL_UPSTREAM_DOCS = {"CHANGELOG.md"}
ALLOWED_TIERS = {
    "tier1-prerequisite",
    "tier2-core",
    "tier3-posix-heavy",
    "local-only",
}


def default_repo_root() -> Path:
    return Path(__file__).resolve().parent.parent


def default_cache_dir() -> Path:
    return Path.home() / ".cache" / "sylixos-rust-tests" / "crates-upstream"


def cargo_registry_cache_dirs() -> list[Path]:
    cargo_home = Path(os.environ.get("CARGO_HOME", str(Path.home() / ".cargo")))
    reg_cache = cargo_home / "registry" / "cache"
    if not reg_cache.is_dir():
        return []
    return sorted(p for p in reg_cache.iterdir() if p.is_dir())


def file_sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def load_upstream_manifest(root: Path) -> list[dict]:
    manifest_path = root / "crates" / "UPSTREAM.toml"
    if not manifest_path.is_file():
        raise RuntimeError(f"missing {manifest_path}")
    data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    crates = data.get("crate")
    if not isinstance(crates, list):
        raise RuntimeError("crates/UPSTREAM.toml: missing [[crate]] entries")
    return crates


def parse_patch_crates_io(root: Path) -> dict[str, dict[str, str]]:
    manifest = root / "crates" / "patch-crates-io.toml"
    if not manifest.is_file():
        raise RuntimeError(f"missing {manifest}")
    entries: dict[str, dict[str, str]] = {}
    for line in manifest.read_text(encoding="utf-8", errors="replace").splitlines():
        m = PATCH_ENTRY_RE.match(line)
        if not m:
            continue
        key = m.group(1)
        kv = dict(FIELD_STR_RE.findall(m.group(2)))
        entries[key] = kv
    return entries


def read_cargo_pkg_meta(cargo_toml: Path) -> tuple[str | None, str | None]:
    if not cargo_toml.is_file():
        return None, None
    data = tomllib.loads(cargo_toml.read_text(encoding="utf-8", errors="replace"))
    pkg = data.get("package")
    if not isinstance(pkg, dict):
        return None, None
    name = pkg.get("name")
    ver = pkg.get("version")
    return (name if isinstance(name, str) else None, ver if isinstance(ver, str) else None)


def locate_or_fetch_crate(
    name: str,
    version: str,
    expected_sha256: str | None,
    cache_dir: Path,
    offline: bool,
) -> Path | None:
    fname = f"{name}-{version}.crate"
    cached = cache_dir / fname
    if cached.is_file():
        actual = file_sha256(cached)
        if expected_sha256 and actual != expected_sha256:
            raise RuntimeError(
                f"cached {cached} sha256 mismatch: expected {expected_sha256}, got {actual}"
            )
        return cached

    for reg_dir in cargo_registry_cache_dirs():
        candidate = reg_dir / fname
        if candidate.is_file():
            actual = file_sha256(candidate)
            if expected_sha256 and actual != expected_sha256:
                continue
            return candidate

    if offline:
        return None

    cache_dir.mkdir(parents=True, exist_ok=True)
    url = f"https://static.crates.io/crates/{name}/{fname}"
    tmp_path = cache_dir / f".{fname}.tmp.{os.getpid()}"
    try:
        req = urllib.request.Request(url, headers={"User-Agent": "sylixos-crates-sync/1"})
        with urllib.request.urlopen(req, timeout=60) as resp, tmp_path.open("wb") as out:
            shutil.copyfileobj(resp, out)
        actual = file_sha256(tmp_path)
        if expected_sha256 and actual != expected_sha256:
            raise RuntimeError(
                f"downloaded {url} sha256 mismatch: expected {expected_sha256}, got {actual}"
            )
        os.replace(tmp_path, cached)
        return cached
    except (urllib.error.URLError, OSError):
        if tmp_path.exists():
            tmp_path.unlink()
        raise


def extract_crate_tarball(crate_path: Path, dest_dir: Path, name: str, version: str) -> Path:
    with tarfile.open(crate_path, "r:gz") as tf:
        members = tf.getmembers()
        for m in members:
            norm = Path(m.name)
            if norm.is_absolute() or ".." in norm.parts:
                raise RuntimeError(f"unsafe tar entry {m.name} in {crate_path}")
        if sys.version_info >= (3, 12):
            tf.extractall(dest_dir, filter="data")
        else:
            tf.extractall(dest_dir)
    inner = dest_dir / f"{name}-{version}"
    if inner.is_dir():
        return inner
    subdirs = [p for p in dest_dir.iterdir() if p.is_dir()]
    if len(subdirs) == 1:
        return subdirs[0]
    raise RuntimeError(f"unexpected archive layout in {crate_path}")


def copy_filtered_tree(
    src_root: Path,
    dst_root: Path,
    generated_files: set[str],
    drop_top_files: set[str] | None = None,
) -> None:
    dst_root.mkdir(parents=True, exist_ok=True)
    extra_drop = drop_top_files or set()
    for dirpath, dirnames, filenames in os.walk(src_root):
        cur = Path(dirpath)
        rel = cur.relative_to(src_root)
        if not rel.parts:
            dirnames[:] = sorted(
                d for d in dirnames if d not in {".git", "__pycache__", "target"}
            )
        else:
            dirnames[:] = sorted(
                d for d in dirnames if d not in {".git", "__pycache__"}
            )
        for fname in sorted(filenames):
            if fname in ANY_IGNORED_FILES or Path(fname).suffix in ANY_IGNORED_SUFFIXES:
                continue
            if not rel.parts and (fname in TOP_IGNORED_FILES or fname in extra_drop):
                continue
            rel_posix = (rel / fname).as_posix()
            if rel_posix in generated_files:
                continue
            src_f = cur / fname
            dst_f = dst_root / rel / fname
            dst_f.parent.mkdir(parents=True, exist_ok=True)
            if src_f.is_symlink():
                os.symlink(os.readlink(src_f), dst_f)
            else:
                shutil.copy2(src_f, dst_f)


def compute_crate_patch(
    upstream_root: Path,
    local_root: Path,
    generated_files: set[str],
    tmp_root: Path,
) -> bytes:
    drop_upstream = {
        f for f in OPTIONAL_UPSTREAM_DOCS if (upstream_root / f).is_file() and not (local_root / f).exists()
    }
    a_dir = tmp_root / "a"
    b_dir = tmp_root / "b"
    copy_filtered_tree(upstream_root, a_dir, generated_files, drop_top_files=drop_upstream)
    copy_filtered_tree(local_root, b_dir, generated_files)

    res = subprocess.run(
        ["git", "diff", "--no-index", "--no-ext-diff", "--no-prefix", "--binary", "--", "a", "b"],
        cwd=tmp_root,
        capture_output=True,
    )
    if res.returncode not in (0, 1):
        raise RuntimeError(f"git diff failed (rc={res.returncode}): {res.stderr.decode(errors='replace')}")
    return res.stdout


def verify_patch_applies(
    upstream_root: Path,
    local_root: Path,
    generated_files: set[str],
    patch_bytes: bytes,
    tmp_root: Path,
) -> None:
    if not patch_bytes:
        return
    drop_upstream = {
        f for f in OPTIONAL_UPSTREAM_DOCS if (upstream_root / f).is_file() and not (local_root / f).exists()
    }
    verify_dir = tmp_root / "verify"
    copy_filtered_tree(upstream_root, verify_dir, generated_files, drop_top_files=drop_upstream)
    patch_file = tmp_root / "check.patch"
    patch_file.write_bytes(patch_bytes)
    res = subprocess.run(
        ["git", "apply", "--check", str(patch_file)],
        cwd=verify_dir,
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        raise RuntimeError(f"git apply --check failed: {res.stderr.strip()}")


def patch_stats(patch_bytes: bytes) -> tuple[int, int, int, list[str]]:
    text = patch_bytes.decode("utf-8", errors="replace")
    files: list[str] = []
    ins = 0
    dels = 0
    for line in text.splitlines():
        if line.startswith("diff --git "):
            parts = line.split()
            if len(parts) >= 4 and parts[3].startswith("b/"):
                files.append(parts[3][2:])
        elif line.startswith("+") and not line.startswith("+++"):
            ins += 1
        elif line.startswith("-") and not line.startswith("---"):
            dels += 1
    return len(files), ins, dels, files


def atomic_write_bytes(target: Path, data: bytes) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.parent / f".{target.name}.tmp.{os.getpid()}"
    try:
        tmp.write_bytes(data)
        os.replace(tmp, target)
    except Exception:
        if tmp.exists():
            tmp.unlink()
        raise


def select_crates(crates: list[dict], only: list[str] | None) -> list[dict]:
    if not only:
        return crates
    by_dir = {c["dir"]: c for c in crates}
    selected = []
    for d in only:
        if d not in by_dir:
            raise RuntimeError(f"unknown crate dir in UPSTREAM.toml: {d}")
        selected.append(by_dir[d])
    return selected


def cmd_export_patches(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    cache_dir = Path(args.cache_dir).resolve()
    patches_dir = Path(args.patches_dir).resolve()
    crates = select_crates(load_upstream_manifest(root), args.crate)

    staged: list[tuple[Path, bytes, str, int, int, int]] = []
    with tempfile.TemporaryDirectory(prefix="sylixos-export-crates-") as td:
        td_path = Path(td)
        for entry in crates:
            d = entry["dir"]
            name = entry["name"]
            ver = entry["version"]
            sha = entry["sha256"]
            gen_files = set(entry.get("generated_files", []))
            local_dir = root / "crates" / d
            if not local_dir.is_dir():
                sys.stderr.write(f"error: missing local crate directory crates/{d}\n")
                return 1
            crate_tb = locate_or_fetch_crate(name, ver, sha, cache_dir, args.offline)
            if crate_tb is None:
                sys.stderr.write(
                    f"error: upstream tarball {name}-{ver}.crate not in cache and --offline set\n"
                )
                return 1
            work = td_path / d
            work.mkdir(parents=True)
            up_dir = extract_crate_tarball(crate_tb, work / "up", name, ver)
            patch_bytes = compute_crate_patch(up_dir, local_dir, gen_files, work / "diff")
            verify_patch_applies(up_dir, local_dir, gen_files, patch_bytes, work / "apply")
            fcount, ins, dels, _ = patch_stats(patch_bytes)
            staged.append((patches_dir / f"{d}.patch", patch_bytes, d, fcount, ins, dels))

    for out_path, data, d, fcount, ins, dels in staged:
        atomic_write_bytes(out_path, data)
        print(f"exported {out_path.relative_to(root) if out_path.is_relative_to(root) else out_path}: {fcount} files, +{ins}/-{dels}")

    print(f"export-patches OK ({len(staged)} crate(s))")
    return 0


def extract_sylixos_lines(path: Path) -> list[str]:
    if not path.is_file():
        return []
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    out: list[str] = []
    for idx, line in enumerate(lines):
        if "sylixos" in line.lower():
            start = max(0, idx - 1)
            end = min(len(lines), idx + 2)
            out.append("\n".join(lines[start:end]))
    return out


def check_template_groups(
    root: Path,
    crates: list[dict],
    per_crate_files: dict[str, set[str]],
    errors: list[str],
) -> None:
    groups: dict[str, list[dict]] = {}
    for c in crates:
        grp = c.get("template_group", "")
        if grp:
            groups.setdefault(grp, []).append(c)

    if "getrandom" in groups:
        g_list = sorted(groups["getrandom"], key=lambda x: x["dir"])
        required_tokens = ("libc::getrandom", "libc::getentropy", "ENOSYS", "ENOTSUP", "EINTR")
        for g in g_list:
            gdir = root / "crates" / g["dir"]
            backend = gdir / "src" / "backends" / "sylixos.rs"
            if not backend.is_file():
                backend = gdir / "src" / "sylixos.rs"
            if not backend.is_file():
                errors.append(f"template_group getrandom: missing sylixos backend in crates/{g['dir']}")
                continue
            btxt = backend.read_text(encoding="utf-8", errors="replace")
            for tok in required_tokens:
                if tok not in btxt:
                    errors.append(f"template_group getrandom: crates/{g['dir']} backend missing '{tok}'")
            cargo_txt = (gdir / "Cargo.toml").read_text(encoding="utf-8", errors="replace")
            if 'values("sylixos")' not in cargo_txt:
                errors.append(f"template_group getrandom: crates/{g['dir']}/Cargo.toml missing sylixos check-cfg")

    if "nix" in groups:
        nix_list = sorted(groups["nix"], key=lambda x: x["dir"])
        check_cfg_re = re.compile(r'values\(\\?"sylixos\\?"\)')
        for item in nix_list:
            b_rs = root / "crates" / item["dir"] / "build.rs"
            if not b_rs.is_file() or not check_cfg_re.search(b_rs.read_text(encoding="utf-8", errors="replace")):
                errors.append(f"template_group nix: crates/{item['dir']}/build.rs missing sylixos check-cfg")
        if len(nix_list) >= 2:
            ref = nix_list[0]
            ref_dir = root / "crates" / ref["dir"]
            ref_wait = extract_sylixos_lines(ref_dir / "src" / "sys" / "wait.rs")
            ref_errno = extract_sylixos_lines(ref_dir / "src" / "errno.rs")
            for other in nix_list[1:]:
                odir = root / "crates" / other["dir"]
                if extract_sylixos_lines(odir / "src" / "sys" / "wait.rs") != ref_wait:
                    errors.append(
                        f"template_group nix: crates/{other['dir']}/src/sys/wait.rs sylixos handling diverged from {ref['dir']}"
                    )
                if len(extract_sylixos_lines(odir / "src" / "errno.rs")) != len(ref_errno):
                    errors.append(
                        f"template_group nix: crates/{other['dir']}/src/errno.rs sylixos block count diverged from {ref['dir']}"
                    )
            if all(c["dir"] in per_crate_files for c in nix_list):
                ref_files = per_crate_files[ref["dir"]]
                for other in nix_list[1:]:
                    ofiles = per_crate_files[other["dir"]]
                    if ofiles != ref_files:
                        only_r = sorted(ref_files - ofiles)
                        only_o = sorted(ofiles - ref_files)
                        errors.append(
                            f"template_group nix: modified file set mismatch between {ref['dir']} and {other['dir']} "
                            f"(only {ref['dir']}: {only_r[:5]}; only {other['dir']}: {only_o[:5]})"
                        )


def cmd_check(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    cache_dir = Path(args.cache_dir).resolve()
    patches_dir = Path(args.patches_dir).resolve()
    errors: list[str] = []
    skipped: list[str] = []

    try:
        crates = load_upstream_manifest(root)
        patch_io = parse_patch_crates_io(root)
    except RuntimeError as exc:
        sys.stderr.write(f"FAIL: {exc}\n")
        return 1

    seen_dirs: set[str] = set()
    seen_keys: set[str] = set()
    for idx, entry in enumerate(crates):
        for req in ("dir", "name", "version", "patch_key", "sha256", "introduced_by", "template_group", "upstream_tier", "generated_files"):
            if req not in entry:
                errors.append(f"UPSTREAM.toml entry #{idx}: missing required field '{req}'")
        d = entry.get("dir", "")
        pk = entry.get("patch_key", "")
        sha = entry.get("sha256", "")
        tier = entry.get("upstream_tier", "")
        if d in seen_dirs:
            errors.append(f"UPSTREAM.toml: duplicate dir '{d}'")
        seen_dirs.add(d)
        if pk in seen_keys:
            errors.append(f"UPSTREAM.toml: duplicate patch_key '{pk}'")
        seen_keys.add(pk)
        if not SHA256_RE.match(sha):
            errors.append(f"UPSTREAM.toml ({d}): invalid sha256 '{sha}'")
        if tier not in ALLOWED_TIERS:
            errors.append(f"UPSTREAM.toml ({d}): invalid upstream_tier '{tier}'")

    crates_dir = root / "crates"
    actual_dirs = {p.name for p in crates_dir.iterdir() if p.is_dir() and p.name != "__pycache__"}
    for missing in sorted(actual_dirs - seen_dirs):
        errors.append(f"crates/{missing}: directory missing from crates/UPSTREAM.toml")
    for extra in sorted(seen_dirs - actual_dirs):
        errors.append(f"crates/UPSTREAM.toml: dir '{extra}' does not exist under crates/")

    patch_io_keys = set(patch_io.keys())
    for missing in sorted(seen_keys - patch_io_keys):
        errors.append(f"crates/patch-crates-io.toml: missing patch_key '{missing}' declared in UPSTREAM.toml")
    for extra in sorted(patch_io_keys - seen_keys):
        errors.append(f"crates/UPSTREAM.toml: missing patch_key '{extra}' declared in patch-crates-io.toml")

    per_crate_files: dict[str, set[str]] = {}
    missing_cache_dirs: list[str] = []
    missing_patch_dirs: list[str] = []
    verified_patches = 0

    with tempfile.TemporaryDirectory(prefix="sylixos-check-crates-") as td:
        td_path = Path(td)
        for entry in crates:
            d = entry["dir"]
            name = entry["name"]
            ver = entry["version"]
            pk = entry["patch_key"]
            sha = entry["sha256"]
            gen_files = list(entry.get("generated_files", []))
            gen_shas = entry.get("generated_sha256", {}) or {}
            local_dir = crates_dir / d
            if not local_dir.is_dir():
                continue

            if pk in patch_io:
                p_entry = patch_io[pk]
                expected_path = f"./crates/{d}"
                if p_entry.get("path") != expected_path:
                    errors.append(
                        f"patch-crates-io.toml ({pk}): path '{p_entry.get('path')}' != '{expected_path}'"
                    )
                expected_pkg = name if pk != name else None
                actual_pkg = p_entry.get("package")
                if expected_pkg and actual_pkg != expected_pkg:
                    errors.append(
                        f"patch-crates-io.toml ({pk}): package '{actual_pkg}' != '{expected_pkg}'"
                    )

            c_name, c_ver = read_cargo_pkg_meta(local_dir / "Cargo.toml")
            if c_name != name:
                errors.append(f"crates/{d}/Cargo.toml: name '{c_name}' != UPSTREAM.toml '{name}'")
            if c_ver != ver:
                errors.append(f"crates/{d}/Cargo.toml: version '{c_ver}' != UPSTREAM.toml '{ver}'")

            for gf in gen_files:
                gf_path = local_dir / gf
                if not gf_path.is_file():
                    errors.append(f"crates/{d}: missing declared generated file '{gf}'")
                elif gf in gen_shas:
                    actual_gsha = file_sha256(gf_path)
                    if actual_gsha != gen_shas[gf]:
                        errors.append(
                            f"crates/{d}/{gf}: generated_sha256 mismatch "
                            f"(expected {gen_shas[gf]}, got {actual_gsha})"
                        )

            patch_file = patches_dir / f"{d}.patch"
            has_patch = patch_file.is_file()
            if not has_patch:
                missing_patch_dirs.append(d)

            try:
                crate_tb = locate_or_fetch_crate(name, ver, sha, cache_dir, args.offline)
            except RuntimeError as exc:
                errors.append(f"crates/{d}: {exc}")
                continue

            if crate_tb is None:
                missing_cache_dirs.append(d)
                continue

            work = td_path / d
            work.mkdir(parents=True)
            try:
                up_dir = extract_crate_tarball(crate_tb, work / "up", name, ver)
                actual_patch = compute_crate_patch(up_dir, local_dir, set(gen_files), work / "diff")
            except RuntimeError as exc:
                errors.append(f"crates/{d}: {exc}")
                continue

            _, _, _, mod_files = patch_stats(actual_patch)
            per_crate_files[d] = set(mod_files)

            if has_patch:
                expected_patch = patch_file.read_bytes()
                if actual_patch != expected_patch:
                    errors.append(
                        f"patches/crates/{d}.patch: drifted from crates/{d}; run tools/crates-sync.py export-patches"
                    )
                else:
                    verified_patches += 1

    check_template_groups(root, crates, per_crate_files, errors)

    if missing_patch_dirs:
        if args.require_patches:
            for d in missing_patch_dirs:
                errors.append(f"missing patches/crates/{d}.patch (required by --require-patches)")
        else:
            skipped.append(
                f"patch drift check for {len(missing_patch_dirs)} crate(s) without patches/crates/<dir>.patch"
            )

    if missing_cache_dirs:
        skipped.append(
            f"upstream tarball diff for {len(missing_cache_dirs)} crate(s) unavailable offline in cache"
        )

    for msg in skipped:
        print(f"SKIPPED: {msg}")

    if errors:
        for e in errors:
            sys.stderr.write(f"FAIL: {e}\n")
        sys.stderr.write(f"crates-sync check FAILED ({len(errors)} issue(s))\n")
        return 1

    print(
        f"crates-sync check PASSED ({len(crates)} crates, "
        f"{len(per_crate_files)} upstream-diffed, {verified_patches} patch-verified)"
    )
    return 0


def git_run(cmd: list[str], cwd: Path, check: bool = True) -> subprocess.CompletedProcess:
    env = os.environ.copy()
    env.setdefault("GIT_AUTHOR_NAME", "crates-sync")
    env.setdefault("GIT_AUTHOR_EMAIL", "crates-sync@local")
    env.setdefault("GIT_COMMITTER_NAME", "crates-sync")
    env.setdefault("GIT_COMMITTER_EMAIL", "crates-sync@local")
    return subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, check=check)


def cmd_rebase(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    cache_dir = Path(args.cache_dir).resolve()
    crates = load_upstream_manifest(root)
    entry = next((c for c in crates if c["dir"] == args.dir), None)
    if entry is None:
        sys.stderr.write(f"error: crate dir '{args.dir}' not found in crates/UPSTREAM.toml\n")
        return 1

    name = entry["name"]
    old_ver = entry["version"]
    old_sha = entry["sha256"]
    new_ver = args.new_ver
    gen_files = set(entry.get("generated_files", []))
    local_dir = root / "crates" / args.dir

    old_tb = locate_or_fetch_crate(name, old_ver, old_sha, cache_dir, args.offline)
    if old_tb is None:
        sys.stderr.write(f"error: old upstream tarball {name}-{old_ver}.crate unavailable offline\n")
        return 1
    new_tb = locate_or_fetch_crate(name, new_ver, args.new_sha256 or None, cache_dir, args.offline)
    if new_tb is None:
        sys.stderr.write(f"error: new upstream tarball {name}-{new_ver}.crate unavailable offline\n")
        return 1
    new_sha = file_sha256(new_tb)

    if args.in_place and args.out_dir:
        sys.stderr.write("error: --in-place and --out-dir are mutually exclusive\n")
        return 1
    out_dir = local_dir if args.in_place else (
        Path(args.out_dir).resolve() if args.out_dir else (cache_dir / f"rebase-{args.dir}-{new_ver}")
    )

    with tempfile.TemporaryDirectory(prefix="sylixos-rebase-") as td:
        td_path = Path(td)
        old_up = extract_crate_tarball(old_tb, td_path / "old_up", name, old_ver)
        new_up = extract_crate_tarball(new_tb, td_path / "new_up", name, new_ver)
        drop_old = {
            f for f in OPTIONAL_UPSTREAM_DOCS if (old_up / f).is_file() and not (local_dir / f).exists()
        }
        drop_new = {
            f for f in OPTIONAL_UPSTREAM_DOCS if (new_up / f).is_file() and not (local_dir / f).exists()
        }

        repo = td_path / "merge-repo"
        repo.mkdir()
        git_run(["git", "init", "-q", "-b", "upstream-old"], repo)
        copy_filtered_tree(old_up, repo, gen_files, drop_top_files=drop_old)
        git_run(["git", "add", "-A"], repo)
        git_run(["git", "commit", "-q", "-m", f"upstream {name} {old_ver}"], repo)

        git_run(["git", "checkout", "-q", "-b", "local"], repo)
        for p in list(repo.iterdir()):
            if p.name == ".git":
                continue
            if p.is_dir():
                shutil.rmtree(p)
            else:
                p.unlink()
        copy_filtered_tree(local_dir, repo, gen_files)
        git_run(["git", "add", "-A"], repo)
        status = git_run(["git", "status", "--porcelain"], repo).stdout.strip()
        if status:
            git_run(["git", "commit", "-q", "-m", f"sylixos local changes on {old_ver}"], repo)

        git_run(["git", "checkout", "-q", "-b", "upstream-new", "upstream-old"], repo)
        for p in list(repo.iterdir()):
            if p.name == ".git":
                continue
            if p.is_dir():
                shutil.rmtree(p)
            else:
                p.unlink()
        copy_filtered_tree(new_up, repo, gen_files, drop_top_files=drop_new)
        git_run(["git", "add", "-A"], repo)
        git_run(["git", "commit", "-q", "-m", f"upstream {name} {new_ver}"], repo)

        merge_res = git_run(["git", "merge", "--no-commit", "--no-ff", "local"], repo, check=False)
        conflicts = [
            line.strip()
            for line in git_run(["git", "diff", "--name-only", "--diff-filter=U"], repo).stdout.splitlines()
            if line.strip()
        ]

        if out_dir.exists():
            if args.in_place:
                for p in list(out_dir.iterdir()):
                    rel_p = p.relative_to(out_dir).as_posix()
                    if rel_p in gen_files:
                        continue
                    if p.is_dir():
                        shutil.rmtree(p)
                    else:
                        p.unlink()
            else:
                shutil.rmtree(out_dir)
        out_dir.mkdir(parents=True, exist_ok=True)
        for p in repo.iterdir():
            if p.name == ".git":
                continue
            dst = out_dir / p.name
            if p.is_dir():
                shutil.copytree(p, dst, symlinks=True, dirs_exist_ok=True)
            elif p.is_symlink():
                os.symlink(os.readlink(p), dst)
            else:
                shutil.copy2(p, dst)

        for gf in sorted(gen_files):
            src_gf = local_dir / gf
            dst_gf = out_dir / gf
            if src_gf.is_file() and not dst_gf.exists():
                dst_gf.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src_gf, dst_gf)

        print(f"rebase output: {out_dir}")
        print(f"new version: {name} {new_ver}")
        print(f"new sha256:  {new_sha}")
        if gen_files:
            print(f"generated_files preserved (regenerate if ABI changed): {', '.join(sorted(gen_files))}")
        if conflicts:
            print(f"CONFLICTS ({len(conflicts)}):")
            for c in conflicts:
                print(f"  - {c}")
            return 2
        if merge_res.returncode != 0:
            sys.stderr.write(f"merge warning (rc={merge_res.returncode}): {merge_res.stderr.strip()}\n")
            return 2

    print("rebase completed cleanly (0 conflicts)")
    return 0


def cmd_materialize(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    cache_dir = Path(args.cache_dir).resolve()
    patches_dir = Path(args.patches_dir).resolve()
    crates = select_crates(load_upstream_manifest(root), args.crate)

    if not args.dest and not args.in_place:
        sys.stderr.write("error: specify --dest <dir> or --in-place\n")
        return 1
    if args.dest and args.in_place:
        sys.stderr.write("error: --dest and --in-place are mutually exclusive\n")
        return 1

    dest_root = (root / "crates") if args.in_place else Path(args.dest).resolve()
    gen_src_root = Path(args.generated_src).resolve() if args.generated_src else (root / "crates")

    with tempfile.TemporaryDirectory(prefix="sylixos-materialize-") as td:
        td_path = Path(td)
        for entry in crates:
            d = entry["dir"]
            name = entry["name"]
            ver = entry["version"]
            sha = entry["sha256"]
            gen_files = list(entry.get("generated_files", []))
            gen_shas = entry.get("generated_sha256", {}) or {}
            patch_file = patches_dir / f"{d}.patch"
            if not patch_file.is_file():
                sys.stderr.write(f"error: missing patch file {patch_file}\n")
                return 1
            crate_tb = locate_or_fetch_crate(name, ver, sha, cache_dir, args.offline)
            if crate_tb is None:
                sys.stderr.write(
                    f"error: upstream tarball {name}-{ver}.crate unavailable offline\n"
                )
                return 1

            work = td_path / d
            work.mkdir(parents=True)
            up_dir = extract_crate_tarball(crate_tb, work / "up", name, ver)
            staged = work / "staged"
            copy_filtered_tree(up_dir, staged, set(gen_files))
            patch_bytes = patch_file.read_bytes()
            if patch_bytes:
                res = subprocess.run(
                    ["git", "apply", str(patch_file)],
                    cwd=staged,
                    capture_output=True,
                    text=True,
                )
                if res.returncode != 0:
                    sys.stderr.write(f"error: failed to apply {patch_file}: {res.stderr.strip()}\n")
                    return 1

            for gf in gen_files:
                src_gf = gen_src_root / d / gf
                if not src_gf.is_file():
                    sys.stderr.write(f"error: missing generated file {src_gf} for {d}\n")
                    return 1
                if gf in gen_shas and file_sha256(src_gf) != gen_shas[gf]:
                    sys.stderr.write(f"error: generated file sha256 mismatch for {src_gf}\n")
                    return 1
                dst_gf = staged / gf
                dst_gf.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src_gf, dst_gf)

            target_dir = dest_root / d
            if target_dir.exists():
                shutil.rmtree(target_dir)
            target_dir.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(staged, target_dir, symlinks=True)
            print(f"materialized {d} -> {target_dir}")

    print(f"materialize OK ({len(crates)} crate(s))")
    return 0


def cmd_gen_config(args: argparse.Namespace) -> int:
    root = Path(args.root).resolve()
    crates = load_upstream_manifest(root)
    lines = ["[patch.crates-io]"]
    for entry in crates:
        d = entry["dir"]
        name = entry["name"]
        pk = entry["patch_key"]
        parts: list[str] = []
        if pk != name:
            parts.append(f'package = "{name}"')
        if args.mode == "path":
            prefix = args.prefix.rstrip("/")
            parts.append(f'path = "{prefix}/{d}"')
        else:
            parts.append(f'git = "{args.repo_url}"')
            if args.tag:
                parts.append(f'tag = "{args.tag}"')
            elif args.rev:
                parts.append(f'rev = "{args.rev}"')
            else:
                parts.append(f'branch = "{args.branch}"')
        lines.append(f"{pk} = {{ {', '.join(parts)} }}")

    rendered = "\n".join(lines) + "\n"
    if args.output:
        out_path = Path(args.output)
        atomic_write_bytes(out_path, rendered.encode("utf-8"))
        print(f"wrote {out_path} ({len(crates)} entries)")
    else:
        sys.stdout.write(rendered)
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(
        prog="crates-sync.py",
        description="Manage SylixOS patched crates against locked upstream crates.io baselines.",
    )
    p.add_argument("--root", default=str(default_repo_root()), help="Repository root directory")
    p.add_argument("--cache-dir", default=str(default_cache_dir()), help="Upstream .crate cache directory")
    p.add_argument("--patches-dir", default="", help="Patch output/input directory (default: <root>/patches/crates)")

    sub = p.add_subparsers(dest="command", required=True)

    p_exp = sub.add_parser("export-patches", help="Export minimal unified patches against upstream .crate tarballs")
    p_exp.add_argument("--crate", action="append", default=[], help="Restrict to specific crate dir (repeatable)")
    p_exp.add_argument("--offline", action="store_true", help="Do not download missing upstream tarballs")
    p_exp.set_defaults(func=cmd_export_patches)

    p_chk = sub.add_parser("check", help="Validate UPSTREAM.toml, patch-crates-io.toml, template groups, and patch drift")
    p_chk.add_argument("--offline", action="store_true", help="Skip downloading missing upstream tarballs")
    p_chk.add_argument("--require-patches", action="store_true", help="Fail if any patches/crates/<dir>.patch is absent")
    p_chk.set_defaults(func=cmd_check)

    p_reb = sub.add_parser("rebase", help="3-way merge local crate changes onto a new upstream version")
    p_reb.add_argument("dir", help="Crate directory name under crates/")
    p_reb.add_argument("new_ver", help="Target upstream version to rebase onto")
    p_reb.add_argument("--new-sha256", default="", help="Expected SHA-256 of the new upstream .crate")
    p_reb.add_argument("--out-dir", default="", help="Output directory for merged tree")
    p_reb.add_argument("--in-place", action="store_true", help="Write merged tree directly back to crates/<dir>")
    p_reb.add_argument("--offline", action="store_true", help="Do not download missing upstream tarballs")
    p_reb.set_defaults(func=cmd_rebase)

    p_mat = sub.add_parser("materialize", help="Reconstruct patched crates from cached upstream tarballs and patches")
    p_mat.add_argument("--crate", action="append", default=[], help="Restrict to specific crate dir (repeatable)")
    p_mat.add_argument("--dest", default="", help="Destination root directory")
    p_mat.add_argument("--in-place", action="store_true", help="Materialize directly into <root>/crates")
    p_mat.add_argument("--generated-src", default="", help="Source root for declared generated_files")
    p_mat.add_argument("--offline", action="store_true", help="Do not download missing upstream tarballs")
    p_mat.set_defaults(func=cmd_materialize)

    p_gen = sub.add_parser("gen-config", help="Generate consumer .cargo/config.toml [patch.crates-io] block")
    p_gen.add_argument("--mode", choices=["path", "git"], default="git", help="Patch source mode")
    p_gen.add_argument("--repo-url", default=DEFAULT_REPO_URL, help="Git repository URL for --mode git")
    p_gen.add_argument("--tag", default="", help="Git tag for --mode git")
    p_gen.add_argument("--branch", default="master", help="Git branch for --mode git")
    p_gen.add_argument("--rev", default="", help="Git commit rev for --mode git")
    p_gen.add_argument("--prefix", default="./crates", help="Path prefix for --mode path")
    p_gen.add_argument("--output", default="", help="Write generated TOML to file instead of stdout")
    p_gen.set_defaults(func=cmd_gen_config)

    return p


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    if not args.patches_dir:
        args.patches_dir = str(Path(args.root).resolve() / "patches" / "crates")
    try:
        return args.func(args)
    except Exception as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 1


if __name__ == "__main__":
    sys.exit(main())
