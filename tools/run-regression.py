#!/usr/bin/env python3
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True

DEFAULT_TARGET = "aarch64-unknown-sylixos"
DEFAULT_PORT = 23987
DEFAULT_SUITE_ARGS = {
    "realworld-app": ["--self-test"],
}
DEFAULT_SUITE_BUILD_ARGS = {
    "m0-smoke": ["-Z", "build-std=core,alloc"],
    "m0-smoke/cdylib-smoke": ["-Z", "build-std=core,alloc"],
}


def discover_suites(tests_dir: Path) -> list[str]:
    if not tests_dir.is_dir():
        return []
    suites = []
    for entry in sorted(tests_dir.iterdir()):
        if entry.is_dir() and (entry / "Cargo.toml").is_file():
            suites.append(entry.name)
    return suites


def resolve_cargo_prefix() -> list[str]:
    if shutil.which("rustup"):
        res = subprocess.run(
            ["rustup", "which", "--toolchain", "sylixos", "cargo"],
            capture_output=True,
            text=True,
        )
        if res.returncode == 0:
            return ["cargo", "+sylixos"]
    cargo = shutil.which("cargo")
    if cargo:
        return [cargo]
    raise RuntimeError("cargo not found in PATH")


def collect_base_args(args: argparse.Namespace) -> tuple[list[str], str]:
    elf_args: list[str] = []
    build_base = ""
    if args.base365:
        elf_args.extend(["--base365", args.base365])
        build_base = args.base365
    if args.base390:
        elf_args.extend(["--base390", args.base390])
        if not build_base:
            build_base = args.base390
    for b in args.base:
        elf_args.extend(["--base", b])
        if not build_base:
            build_base = b
    if not build_base:
        for key in ("SYLIXOS_BASE", "SYLIXOS_BASE365", "SYLIXOS_BASE390"):
            val = os.environ.get(key, "").strip()
            if val:
                build_base = val
                break
    return elf_args, build_base


def build_suite(
    cargo_prefix: list[str],
    repo_root: Path,
    suite: str,
    target: str,
    release: bool,
    target_dir: Path,
    build_base: str,
) -> list[Path]:
    manifest = repo_root / "tests" / suite / "Cargo.toml"
    if not manifest.is_file():
        raise RuntimeError(f"missing manifest: {manifest}")

    cmd = [
        *cargo_prefix,
        "build",
        "--manifest-path",
        str(manifest),
        "--target",
        target,
        "--message-format=json-render-diagnostics",
        *DEFAULT_SUITE_BUILD_ARGS.get(suite, ()),
    ]
    if release:
        cmd.append("--release")

    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["RUSTC_BOOTSTRAP"] = "1"
    if build_base:
        env["SYLIXOS_BASE"] = build_base

    print(f"[BUILD] {suite} ({'release' if release else 'debug'}, target={target})")
    proc = subprocess.run(cmd, env=env, stdout=subprocess.PIPE, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f"build failed for suite '{suite}' (exit {proc.returncode})")

    target_root = (target_dir / target).resolve()
    artifacts: list[Path] = []
    seen: set[Path] = set()
    for line in proc.stdout.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") != "compiler-artifact":
            continue
        kinds = msg.get("target", {}).get("kind") or []
        if "proc-macro" in kinds:
            continue
        exe = msg.get("executable")
        if exe:
            p = Path(exe).resolve()
            if p.is_file() and target_root in p.parents and p not in seen:
                seen.add(p)
                artifacts.append(p)
        if "cdylib" in kinds:
            for fname in msg.get("filenames") or []:
                p = Path(fname).resolve()
                if p.suffix == ".so" and p.is_file() and target_root in p.parents and p not in seen:
                    seen.add(p)
                    artifacts.append(p)
    if not artifacts:
        raise RuntimeError(f"no ELF artifacts produced for suite '{suite}'")
    return artifacts


def check_elfs(
    repo_root: Path,
    elfs: list[Path],
    base_args: list[str],
) -> None:
    script = repo_root / "tools" / "check-elf.py"
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    cmd = [sys.executable, str(script), *base_args, *[str(p) for p in elfs]]
    print(f"[CHECK-ELF] {', '.join(p.name for p in elfs)}")
    res = subprocess.run(cmd, env=env)
    if res.returncode != 0:
        raise RuntimeError(f"check-elf.py failed (exit {res.returncode})")


def resolve_sydb(explicit: str) -> Path | None:
    if explicit:
        p = Path(explicit).expanduser()
        if p.is_dir():
            cand = p / "sydb.py"
            if cand.is_file():
                return cand.resolve()
        elif p.is_file():
            return p.resolve()
        raise RuntimeError(f"invalid --sydb path: {explicit}")
    env_sydb = os.environ.get("SYLIXOS_SYDB", "").strip()
    if env_sydb:
        p = Path(env_sydb).expanduser()
        if p.is_dir() and (p / "sydb.py").is_file():
            return (p / "sydb.py").resolve()
        if p.is_file():
            return p.resolve()
    for name in ("sydb.py", "sydb"):
        found = shutil.which(name)
        if found:
            return Path(found).resolve()
    return None


def verify_tmp_clean(sydb_path: Path | None, board: str, port: int, token: str, arch: str, prefix: str) -> None:
    if sydb_path is None:
        sys.stderr.write(f"warning: skipping /tmp residue check for prefix '{prefix}' (sydb not found)\n")
        return
    base_dir = sydb_path.parent
    if str(base_dir) not in sys.path:
        sys.path.insert(0, str(base_dir))
    try:
        from sydb_lib.client import BoardClient
    except Exception as exc:
        sys.stderr.write(f"warning: skipping /tmp residue check for prefix '{prefix}' (BoardClient unavailable: {exc})\n")
        return
    cli = BoardClient(board, port=port, token=token, timeout=15.0, arch=arch)
    try:
        cli.connect()
        res = cli.list_dir("/tmp", max_depth=1)
        if not isinstance(res, dict) or not isinstance(res.get("entries"), list):
            raise RuntimeError(f"unexpected list_dir('/tmp') response: {type(res).__name__}")
        leftovers = []
        for item in res["entries"]:
            raw_path = item.get("path", "") if isinstance(item, dict) else str(item)
            name = os.path.basename(raw_path.rstrip("/"))
            if name.startswith(prefix):
                leftovers.append(raw_path or name)
        if leftovers:
            raise RuntimeError(f"remote /tmp leftovers detected: {leftovers}")
        if res.get("truncated"):
            sys.stderr.write(f"warning: /tmp listing truncated during residue check for prefix '{prefix}'\n")
        else:
            print(f"[CLEANUP] /tmp zero residue for prefix '{prefix}'")
    finally:
        try:
            cli.close()
        except Exception:
            pass


def run_on_board(
    repo_root: Path,
    elf: Path,
    extra_args: list[str],
    args: argparse.Namespace,
    sydb_path: Path | None,
) -> None:
    runner = repo_root / "tools" / "sylixos-test-runner.py"
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["SYLIXOS_BOARD"] = args.board
    env["SYLIXOS_PORT"] = str(args.port)
    env["SYLIXOS_ARCH"] = args.arch
    env["SYLIXOS_TEST_MODE"] = "raw"
    if args.token:
        env["SYLIXOS_TOKEN"] = args.token
    if sydb_path is not None:
        env["SYLIXOS_SYDB"] = str(sydb_path)
    if args.keep_remote:
        env["SYLIXOS_TEST_KEEP_REMOTE"] = "1"
    cmd = [sys.executable, str(runner), str(elf), *extra_args]
    label = f"{elf.name} {' '.join(extra_args)}".strip()
    print(f"[RUN] {label} on {args.board}")
    res = subprocess.run(cmd, env=env)
    if res.returncode != 0:
        raise RuntimeError(f"board run failed for '{label}' (exit {res.returncode})")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="run-regression.py")
    parser.add_argument("--suite", default="all")
    parser.add_argument("--target", default=DEFAULT_TARGET)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--release", action="store_true", default=True)
    mode.add_argument("--debug", action="store_false", dest="release")
    parser.add_argument("--base", action="append", default=[])
    parser.add_argument("--base365", default="")
    parser.add_argument("--base390", default="")
    parser.add_argument("--target-dir", default="")
    parser.add_argument("--skip-elf-check", action="store_true")
    parser.add_argument("--board", default="")
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument("--token", default="")
    parser.add_argument("--arch", default="arm64")
    parser.add_argument("--sydb", default="")
    parser.add_argument("--exec-test", action="store_true")
    parser.add_argument("--keep-remote", action="store_true")
    return parser.parse_args()


def run_all(args: argparse.Namespace, repo_root: Path, target_dir: Path) -> int:
    available = discover_suites(repo_root / "tests")
    if args.suite == "all":
        suites = available
    else:
        if args.suite not in available:
            sys.stderr.write(f"error: unknown suite '{args.suite}'; available: {', '.join(available)}\n")
            return 1
        suites = [args.suite]

    if not suites:
        sys.stderr.write("error: no test suites found under tests/\n")
        return 1

    cargo_prefix = resolve_cargo_prefix()
    elf_base_args, build_base = collect_base_args(args)
    sydb_path = resolve_sydb(args.sydb) if args.board else None

    for suite in suites:
        artifacts = build_suite(
            cargo_prefix=cargo_prefix,
            repo_root=repo_root,
            suite=suite,
            target=args.target,
            release=args.release,
            target_dir=target_dir,
            build_base=build_base,
        )
        if not args.skip_elf_check:
            check_elfs(repo_root, artifacts, elf_base_args)
        if args.board:
            apps = [p for p in artifacts if p.suffix != ".so"]
            for app in apps:
                run_on_board(repo_root, app, list(DEFAULT_SUITE_ARGS.get(suite, ())), args, sydb_path)
                if args.exec_test and suite == "regression-suite":
                    run_on_board(repo_root, app, ["--exec-test"], args, sydb_path)
            if not args.keep_remote:
                verify_tmp_clean(sydb_path, args.board, args.port, args.token, args.arch, "reg_")

    print(f"[PASS] suites={','.join(suites)}")
    return 0


def main() -> int:
    args = parse_args()
    repo_root = Path(__file__).resolve().parent.parent
    explicit_td = args.target_dir or os.environ.get("CARGO_TARGET_DIR", "").strip()
    try:
        if explicit_td:
            td = Path(explicit_td).resolve()
            td.mkdir(parents=True, exist_ok=True)
            return run_all(args, repo_root, td)
        with tempfile.TemporaryDirectory(prefix="sylixos-reg-") as tmp:
            return run_all(args, repo_root, Path(tmp))
    except RuntimeError as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 1


if __name__ == "__main__":
    sys.exit(main())
