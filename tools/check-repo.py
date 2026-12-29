#!/usr/bin/env python3
import argparse
import io
import os
import re
import sys
import tokenize
from pathlib import Path

REQUIRED_BASE_REV_KEYS = ("rust_repo", "rust_rev", "backtrace_repo", "backtrace_rev")
REQUIRED_PATCH_FILES = ("rust.patch", "backtrace.patch")
SKIP_TOP_DIRS = {".git", "dist", "rust"}
FORBIDDEN_FILE_NAMES = {".cargo-ok"}
FORBIDDEN_SUFFIXES = {".pyc", ".pyo", ".orig", ".bak"}
PERSONAL_PATH_RE = re.compile(r"/(?:home|Users)/[A-Za-z0-9._-]+")
FORBIDDEN_TOOL_TOKEN = "sy" + "cc"
FORBIDDEN_TOOL_RE = re.compile(FORBIDDEN_TOOL_TOKEN, re.IGNORECASE)
TOKIO_MAIN_RE = re.compile(r"#\[\s*tokio\s*::\s*main\b")
PATCH_PATH_RE = re.compile(r'path\s*=\s*"([^"]+)"')
HEREDOC_START_RE = re.compile(r"<<-?\s*(['\"]?)([A-Za-z_][A-Za-z0-9_]*)\1")


def rel_str(root: Path, path: Path) -> str:
    try:
        return str(path.relative_to(root))
    except ValueError:
        return str(path)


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


def check_patches_metadata(root: Path, errors: list[str]) -> None:
    patches_dir = root / "patches"
    revs_file = patches_dir / "BASE_REVS.txt"
    if not revs_file.is_file():
        errors.append("missing patches/BASE_REVS.txt; record upstream commit SHAs there")
    else:
        kv: dict[str, str] = {}
        for line in revs_file.read_text(encoding="utf-8", errors="replace").splitlines():
            s = line.strip()
            if not s or "=" not in s:
                continue
            k, v = s.split("=", 1)
            kv[k.strip()] = v.strip()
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
                j = i
                i += 1
                while i < n:
                    if text[i] == "\n":
                        lineno += 1
                    elif text[i] == '"':
                        i += 1
                        break
                    i += 1
                _ = j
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
            if not p.is_file() or "__pycache__" in p.parts:
                continue
            if p.suffix in {".py", ".sh", ".rs", ".c"} or p.name == "aarch64-sylixos-rust-ld":
                files.append(p)
    tests_dir = root / "tests"
    if tests_dir.is_dir():
        for p in sorted(tests_dir.rglob("*")):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(root).parts
            if "target" in rel_parts or "__pycache__" in rel_parts:
                continue
            if p.suffix in {".rs", ".c", ".toml"}:
                files.append(p)
    crates_dir = root / "crates"
    if crates_dir.is_dir():
        for p in sorted(crates_dir.rglob("*.rs")):
            if not p.is_file():
                continue
            rel_parts = p.relative_to(crates_dir).parts
            if "target" in rel_parts or "__pycache__" in rel_parts:
                continue
            if p.name == "sylixos.rs" or "sylixos" in rel_parts[:-1]:
                files.append(p)
    for extra in (root / "crates" / "patch-crates-io.toml", root / "README.md"):
        if extra.is_file():
            files.append(extra)
    return files


def is_python_script(path: Path) -> bool:
    if path.suffix == ".py":
        return True
    if path.name == "aarch64-sylixos-rust-ld":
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


def check_leftovers(root: Path, errors: list[str]) -> None:
    for dirpath, dirnames, filenames in os.walk(root):
        cur = Path(dirpath)
        rel = cur.relative_to(root)
        if not rel.parts:
            dirnames[:] = [d for d in dirnames if d not in SKIP_TOP_DIRS]
        else:
            dirnames[:] = [d for d in dirnames if d != "target"]

        for d in list(dirnames):
            if d == "__pycache__":
                errors.append(
                    f"{rel_str(root, cur / d)}: forbidden '__pycache__' directory; "
                    "remove it and run Python with PYTHONDONTWRITEBYTECODE=1"
                )
                dirnames.remove(d)

        for fname in filenames:
            fpath = cur / fname
            if fname in FORBIDDEN_FILE_NAMES or fpath.suffix in FORBIDDEN_SUFFIXES:
                errors.append(
                    f"{rel_str(root, fpath)}: forbidden leftover artifact; remove it"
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
    args = parser.parse_args()
    root = Path(args.root).resolve()
    if not root.is_dir():
        sys.stderr.write(f"error: root directory does not exist: {root}\n")
        return 1

    errors: list[str] = []
    check_patch_manifest(root, errors)
    check_patches_metadata(root, errors)
    check_tokio_main(root, errors)
    check_paths_policy_and_comments(root, errors)
    check_leftovers(root, errors)

    if errors:
        for err in errors:
            sys.stderr.write(f"FAIL: {err}\n")
        sys.stderr.write(f"repo check FAILED ({len(errors)} issue(s))\n")
        return 1

    print(f"repo check PASSED: {root}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
