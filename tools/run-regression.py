#!/usr/bin/env python3
import argparse
import datetime
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.dont_write_bytecode = True

DEFAULT_TARGET = "aarch64-unknown-sylixos"
DEFAULT_PORT = 23987
DEFAULT_SUITE_ARGS = {
    "realworld-app": ["--self-test"],
    "microbench": ["--json"],
}
DEFAULT_SUITE_BUILD_ARGS = {
    "m0-smoke": ["-Z", "build-std=core,alloc"],
    "m0-smoke/cdylib-smoke": ["-Z", "build-std=core,alloc"],
}
TRANSIENT_PROC_NAMES = {"ps", "sh", "tshell", "boardd", "sydb"}


def discover_suites(tests_dir: Path) -> list[str]:
    if not tests_dir.is_dir():
        return []
    suites = []
    for entry in sorted(tests_dir.iterdir()):
        if entry.is_dir() and (entry / "Cargo.toml").is_file():
            suites.append(entry.name)
    return suites


def target_to_arch(target: str) -> str:
    if target.startswith("x86_64"):
        return "x86_64"
    return "aarch64"


def resolve_cargo_env(repo_root: Path) -> tuple[list[str], dict[str, str], str]:
    dist_bin = repo_root / "dist" / "sylixos-rust-toolchain" / "bin"
    dist_cargo = dist_bin / "cargo"
    dist_rustc = dist_bin / "rustc"
    if dist_cargo.is_file() and os.access(dist_cargo, os.X_OK) and dist_rustc.is_file() and os.access(dist_rustc, os.X_OK):
        extra_env = {
            "RUSTC": str(dist_rustc),
            "PATH": f"{dist_bin}:{os.environ.get('PATH', '')}",
        }
        return [str(dist_cargo)], extra_env, str(dist_bin)
    if shutil.which("rustup"):
        res = subprocess.run(
            ["rustup", "which", "--toolchain", "sylixos", "cargo"],
            capture_output=True,
            text=True,
        )
        if res.returncode == 0:
            return ["cargo", "+sylixos"], {}, "rustup:+sylixos"
    cargo = shutil.which("cargo")
    if cargo:
        return [cargo], {}, cargo
    raise RuntimeError("cargo not found in dist/sylixos-rust-toolchain/bin or PATH")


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
        keys = ("SYLIXOS_X86_64_BASE", "SYLIXOS_BASE") if args.target.startswith("x86_64") else ("SYLIXOS_BASE", "SYLIXOS_BASE365", "SYLIXOS_BASE390")
        for key in keys:
            val = os.environ.get(key, "").strip()
            if val:
                build_base = val
                break
    return elf_args, build_base


def write_log_file(log_dir: Path | None, rel_path: str, content: str) -> str | None:
    if log_dir is None:
        return None
    dst = log_dir / rel_path
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(content, encoding="utf-8", errors="replace")
    return rel_path


def get_git_info(repo_root: Path) -> tuple[str, bool]:
    rev = ""
    dirty = False
    try:
        r1 = subprocess.run(["git", "-C", str(repo_root), "rev-parse", "HEAD"], capture_output=True, text=True, timeout=10)
        if r1.returncode == 0:
            rev = r1.stdout.strip()
        r2 = subprocess.run(["git", "-C", str(repo_root), "status", "--porcelain"], capture_output=True, text=True, timeout=10)
        if r2.returncode == 0:
            dirty = bool(r2.stdout.strip())
    except (OSError, subprocess.SubprocessError):
        pass
    return rev, dirty


def build_suite(
    cargo_prefix: list[str],
    cargo_extra_env: dict[str, str],
    repo_root: Path,
    suite: str,
    target: str,
    release: bool,
    target_dir: Path,
    build_base: str,
    log_dir: Path | None,
) -> tuple[list[Path], dict]:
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
    env.update(cargo_extra_env)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["RUSTC_BOOTSTRAP"] = "1"
    if build_base:
        if target.startswith("x86_64"):
            env["SYLIXOS_X86_64_BASE"] = build_base
        else:
            env["SYLIXOS_BASE"] = build_base

    print(f"[BUILD] {suite} ({'release' if release else 'debug'}, target={target})")
    t0 = time.monotonic()
    proc = subprocess.run(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    elapsed_s = round(time.monotonic() - t0, 3)
    if proc.stderr:
        sys.stderr.write(proc.stderr)
        sys.stderr.flush()
    stdout_log = write_log_file(log_dir, f"{suite}/build.stdout.log", proc.stdout or "")
    stderr_log = write_log_file(log_dir, f"{suite}/build.stderr.log", proc.stderr or "")
    build_meta = {
        "returncode": proc.returncode,
        "elapsed_s": elapsed_s,
        "stdout_log": stdout_log,
        "stderr_log": stderr_log,
    }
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
    build_meta["artifacts"] = [p.name for p in artifacts]
    return artifacts, build_meta


def check_elfs(
    repo_root: Path,
    suite: str,
    elfs: list[Path],
    base_args: list[str],
    target: str,
    log_dir: Path | None,
) -> dict:
    script = repo_root / "tools" / "check-elf.py"
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    arch = target_to_arch(target)
    cmd = [sys.executable, str(script), "--arch", arch, *base_args, *[str(p) for p in elfs]]
    print(f"[CHECK-ELF] {', '.join(p.name for p in elfs)}")
    t0 = time.monotonic()
    res = subprocess.run(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    elapsed_s = round(time.monotonic() - t0, 3)
    if res.stdout:
        sys.stdout.write(res.stdout)
        sys.stdout.flush()
    if res.stderr:
        sys.stderr.write(res.stderr)
        sys.stderr.flush()
    log_rel = write_log_file(log_dir, f"{suite}/check-elf.log", (res.stdout or "") + (res.stderr or ""))
    meta = {
        "returncode": res.returncode,
        "elapsed_s": elapsed_s,
        "log": log_rel,
    }
    if res.returncode != 0:
        raise RuntimeError(f"check-elf.py failed (exit {res.returncode})")
    return meta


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


def parse_ps_output(text: str) -> dict[int, str]:
    procs: dict[int, str] = {}
    for line in text.splitlines():
        s = line.strip()
        if not s or s.startswith(("PID", "NAME", "---", "===", "total")):
            continue
        parts = s.split()
        if len(parts) < 2:
            continue
        pid = None
        name = ""
        if parts[0].isdigit():
            pid = int(parts[0])
            name = parts[-1] if not parts[1].isdigit() else parts[1]
            for tok in parts[1:]:
                if not tok.isdigit() and not re.fullmatch(r"0x[0-9a-fA-F]+", tok) and tok not in ("RDY", "SLP", "SEM", "BLK", "RUN", "YES", "NO"):
                    name = tok
                    break
        elif parts[1].isdigit():
            pid = int(parts[1])
            name = parts[0]
        if pid is not None and pid > 0:
            procs[pid] = name
    return procs


def capture_board_snapshot(
    sydb_path: Path | None, board: str, port: int, token: str, arch: str
) -> dict:
    if sydb_path is None:
        raise RuntimeError("sydb.py not found; cannot capture /tmp and ps board snapshot (fail-closed)")
    base_dir = sydb_path.parent
    if str(base_dir) not in sys.path:
        sys.path.insert(0, str(base_dir))
    try:
        from sydb_lib.client import BoardClient
    except Exception as exc:
        raise RuntimeError(f"BoardClient unavailable alongside {sydb_path}: {exc}") from exc

    cli = BoardClient(board, port=port, token=token, timeout=15.0, arch=arch)
    try:
        cli.connect()
        tmp_res = cli.list_dir("/tmp", max_depth=1)
        if not isinstance(tmp_res, dict) or not isinstance(tmp_res.get("entries"), list):
            raise RuntimeError(f"unexpected list_dir('/tmp') response: {type(tmp_res).__name__}")
        if tmp_res.get("truncated"):
            raise RuntimeError("/tmp directory listing truncated; cannot guarantee zero residue")
        tmp_entries = sorted(
            {
                (item.get("path", "") if isinstance(item, dict) else str(item)).rstrip("/")
                for item in tmp_res["entries"]
                if (item.get("path", "") if isinstance(item, dict) else str(item))
            }
        )

        ws_entries = []
        if hasattr(cli, "ws_list"):
            ws_raw = cli.ws_list()
            if isinstance(ws_raw, list):
                for item in ws_raw:
                    if isinstance(item, dict) and item.get("exists", True):
                        ws_entries.append(item.get("id") or item.get("path") or "")
        ws_entries = sorted(w for w in set(ws_entries) if w)

        ps_res = cli.shell_cmd("ps", timeout_ms=10000)
        if not isinstance(ps_res, dict) or ps_res.get("timed_out") or ps_res.get("exit_code", 0) != 0:
            raise RuntimeError(f"board 'ps' snapshot failed: {ps_res}")
        if ps_res.get("stdout_truncated"):
            raise RuntimeError("board 'ps' output truncated; cannot verify zero orphan processes")
        ps_procs = parse_ps_output(ps_res.get("stdout", ""))

        managed_alive: dict[int, str] = {}
        if hasattr(cli, "proc_status"):
            pstat = cli.proc_status()
            if isinstance(pstat, list):
                for item in pstat:
                    if isinstance(item, dict) and item.get("alive"):
                        pid = int(item.get("pid", 0))
                        if pid > 0:
                            managed_alive[pid] = str(item.get("cmd", ""))

        return {
            "tmp_entries": tmp_entries,
            "workspaces": ws_entries,
            "ps_procs": {str(k): v for k, v in sorted(ps_procs.items())},
            "managed_alive": {str(k): v for k, v in sorted(managed_alive.items())},
        }
    finally:
        try:
            cli.close()
        except Exception:
            pass


def verify_board_clean(before: dict, after: dict) -> dict:
    new_tmp = sorted(set(after["tmp_entries"]) - set(before["tmp_entries"]))
    new_ws = sorted(set(after["workspaces"]) - set(before["workspaces"]))

    before_pids = set(before["ps_procs"].keys())
    new_ps = {}
    for pid_str, name in after["ps_procs"].items():
        if pid_str not in before_pids:
            base = os.path.basename(name).lower()
            if base not in TRANSIENT_PROC_NAMES:
                new_ps[pid_str] = name

    before_managed = set(before["managed_alive"].keys())
    new_managed = {
        pid_str: cmd
        for pid_str, cmd in after["managed_alive"].items()
        if pid_str not in before_managed
    }

    diff = {
        "new_tmp": new_tmp,
        "new_workspaces": new_ws,
        "new_ps_procs": new_ps,
        "new_managed_alive": new_managed,
    }
    problems = []
    if new_tmp:
        problems.append(f"new /tmp entries: {new_tmp}")
    if new_ws:
        problems.append(f"new sydb workspaces: {new_ws}")
    if new_ps:
        problems.append(f"new board processes: {new_ps}")
    if new_managed:
        problems.append(f"new alive managed processes: {new_managed}")
    if problems:
        raise RuntimeError("board state residue detected: " + "; ".join(problems))
    print("[CLEANUP] /tmp, workspaces, and ps zero new residue")
    return diff


def run_on_board(
    repo_root: Path,
    suite: str,
    elf: Path,
    extra_args: list[str],
    args: argparse.Namespace,
    sydb_path: Path | None,
    log_dir: Path | None,
    tag: str,
) -> dict:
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
    t0 = time.monotonic()
    res = subprocess.run(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    elapsed_s = round(time.monotonic() - t0, 3)
    if res.stdout:
        sys.stdout.write(res.stdout)
        sys.stdout.flush()
    if res.stderr:
        sys.stderr.write(res.stderr)
        sys.stderr.flush()
    stdout_log = write_log_file(log_dir, f"{suite}/run-{tag}.stdout.log", res.stdout or "")
    stderr_log = write_log_file(log_dir, f"{suite}/run-{tag}.stderr.log", res.stderr or "")
    meta = {
        "binary": elf.name,
        "args": extra_args,
        "returncode": res.returncode,
        "elapsed_s": elapsed_s,
        "stdout_log": stdout_log,
        "stderr_log": stderr_log,
    }
    if res.returncode != 0:
        raise RuntimeError(f"board run failed for '{label}' (exit {res.returncode})")
    return meta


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
    parser.add_argument("--log-dir", default="")
    parser.add_argument("--skip-elf-check", action="store_true")
    parser.add_argument("--board", default="")
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument("--token", default="")
    parser.add_argument("--arch", default="arm64")
    parser.add_argument("--sydb", default="")
    parser.add_argument("--exec-test", action="store_true")
    parser.add_argument("--keep-remote", action="store_true")
    return parser.parse_args()


def write_manifest(log_dir: Path | None, manifest: dict) -> None:
    if log_dir is None:
        return
    log_dir.mkdir(parents=True, exist_ok=True)
    (log_dir / "manifest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )


def run_all(args: argparse.Namespace, repo_root: Path, target_dir: Path, log_dir: Path | None) -> int:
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

    cargo_prefix, cargo_extra_env, toolchain_desc = resolve_cargo_env(repo_root)
    elf_base_args, build_base = collect_base_args(args)
    sydb_path = resolve_sydb(args.sydb) if args.board else None
    repo_rev, repo_dirty = get_git_info(repo_root)

    manifest = {
        "schema_version": 1,
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "repo_rev": repo_rev,
        "repo_dirty": repo_dirty,
        "target": args.target,
        "arch": target_to_arch(args.target),
        "profile": "release" if args.release else "debug",
        "toolchain": toolchain_desc,
        "board": args.board,
        "port": args.port if args.board else None,
        "suites": {},
        "status": "running",
        "error": "",
    }

    try:
        for suite in suites:
            suite_rec: dict = {"status": "running", "board_runs": []}
            manifest["suites"][suite] = suite_rec
            artifacts, build_meta = build_suite(
                cargo_prefix=cargo_prefix,
                cargo_extra_env=cargo_extra_env,
                repo_root=repo_root,
                suite=suite,
                target=args.target,
                release=args.release,
                target_dir=target_dir,
                build_base=build_base,
                log_dir=log_dir,
            )
            suite_rec["build"] = build_meta
            if not args.skip_elf_check:
                suite_rec["check_elf"] = check_elfs(
                    repo_root, suite, artifacts, elf_base_args, args.target, log_dir
                )
            if args.board:
                before_snap = None
                if not args.keep_remote:
                    before_snap = capture_board_snapshot(
                        sydb_path, args.board, args.port, args.token, args.arch
                    )
                apps = [p for p in artifacts if p.suffix != ".so"]
                for app in apps:
                    run_meta = run_on_board(
                        repo_root,
                        suite,
                        app,
                        list(DEFAULT_SUITE_ARGS.get(suite, ())),
                        args,
                        sydb_path,
                        log_dir,
                        app.name,
                    )
                    suite_rec["board_runs"].append(run_meta)
                    if args.exec_test and suite == "regression-suite":
                        exec_meta = run_on_board(
                            repo_root,
                            suite,
                            app,
                            ["--exec-test"],
                            args,
                            sydb_path,
                            log_dir,
                            f"{app.name}-exec",
                        )
                        suite_rec["board_runs"].append(exec_meta)
                if not args.keep_remote and before_snap is not None:
                    after_snap = capture_board_snapshot(
                        sydb_path, args.board, args.port, args.token, args.arch
                    )
                    suite_rec["cleanup_diff"] = verify_board_clean(before_snap, after_snap)
            suite_rec["status"] = "passed"

        manifest["status"] = "passed"
        print(f"[PASS] suites={','.join(suites)}")
        return 0
    except RuntimeError as exc:
        manifest["status"] = "failed"
        manifest["error"] = str(exc)
        raise
    finally:
        write_manifest(log_dir, manifest)


def main() -> int:
    args = parse_args()
    repo_root = Path(__file__).resolve().parent.parent
    explicit_td = args.target_dir or os.environ.get("CARGO_TARGET_DIR", "").strip()
    log_dir = Path(args.log_dir).resolve() if args.log_dir else None
    try:
        if explicit_td:
            td = Path(explicit_td).resolve()
            td.mkdir(parents=True, exist_ok=True)
            return run_all(args, repo_root, td, log_dir)
        with tempfile.TemporaryDirectory(prefix="sylixos-reg-") as tmp:
            return run_all(args, repo_root, Path(tmp), log_dir)
    except RuntimeError as exc:
        sys.stderr.write(f"error: {exc}\n")
        return 1


if __name__ == "__main__":
    sys.exit(main())
