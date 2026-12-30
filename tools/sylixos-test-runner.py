#!/usr/bin/env python3
import sys

sys.dont_write_bytecode = True

import json
import os
import re
import secrets
import shutil
import signal
import struct
import subprocess
import time
from pathlib import Path

DEFAULT_PORT = 23987
DEFAULT_STACK_SIZE = "4M"
DEFAULT_TIMEOUT_MS = 30000
DEFAULT_MAX_BYTES = 4194304
DEFAULT_MAX_BATCH = 64
LOG_READ_CHUNK = 262144
TR_OK = 50
ZABORT_PROBE_SENTINEL = "__SYLIXOS_RUNNER_ZABORT_PROBE__"

RESULT_SUMMARY_RE = re.compile(
    r"test result:\s+(?:ok|FAILED)\.\s+"
    r"(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;\s+"
    r"(\d+)\s+measured;\s+(\d+)\s+filtered out"
)

VALUE_OPTS = frozenset({
    "--logfile",
    "--test-threads",
    "--skip",
    "--color",
    "--format",
    "-Z",
    "--shuffle-seed",
})


def env_flag(name: str, default: bool = False) -> bool:
    raw = os.environ.get(name, "").strip().lower()
    if not raw:
        return default
    return raw in {"1", "true", "yes", "on"}


def env_int(name: str, default: int, minimum: int = 1) -> int:
    raw = os.environ.get(name, "").strip()
    if not raw:
        return default
    try:
        val = int(raw, 0)
        return val if val >= minimum else default
    except ValueError:
        return default


def print_usage() -> None:
    msg = (
        "Usage: sylixos-test-runner.py <elf> [test-args...]\n"
        "Environment variables:\n"
        "  SYLIXOS_BOARD            Target SylixOS board IP (required)\n"
        "  SYLIXOS_PORT             boardd TCP port (default: 23987)\n"
        "  SYLIXOS_TOKEN            Optional boardd auth token\n"
        "  SYLIXOS_ARCH             Target arch for sydb (default: arm64)\n"
        "  SYLIXOS_SYDB             Path to sydb.py or its directory (default: search PATH)\n"
        "  SYLIXOS_TEST_TRANSPORT   auto|client|cli (default: auto)\n"
        "  SYLIXOS_TEST_MODE        auto|hybrid|bisect|native|raw (default: auto)\n"
        "  SYLIXOS_TEST_SHOULD_PANIC auto|skip|abort_only (default: auto)\n"
        "  SYLIXOS_TEST_STACK_SIZE  Remote main thread stack size (default: 4M)\n"
        "  SYLIXOS_TEST_TIMEOUT_MS  Per-command timeout in ms (default: 30000)\n"
        "  SYLIXOS_TEST_MAX_BYTES   sydb exec stream cap in bytes (default: 4194304)\n"
        "  SYLIXOS_TEST_LOG_STREAM  1 to always stream via proc spawn --log (default: 0)\n"
        "  SYLIXOS_TEST_CHECK_ELF   1 to run tools/check-elf.py before upload (default: 0)\n"
        "  SYLIXOS_TEST_WORKSPACE   Custom remote workspace id (default: auto per run)\n"
        "  SYLIXOS_TEST_KEEP_REMOTE 1 to keep remote workspace after exit (default: 0)\n"
        "  SYLIXOS_TEST_DIRECT      1 to pass --direct in CLI transport (default: 0)\n"
        "  SYLIXOS_TEST_MAX_BATCH   Max exact test names per bisect batch (default: 64)\n"
        "  SYLIXOS_TEST_VERBOSE     1 to print runner diagnostics to stderr (default: 0)\n"
    )
    sys.stdout.write(msg)


def resolve_sydb_path() -> Path:
    explicit = os.environ.get("SYLIXOS_SYDB", "").strip()
    if explicit:
        p = Path(explicit).expanduser()
        if p.is_dir():
            cand = p / "sydb.py"
            if cand.is_file():
                return cand.resolve()
        elif p.is_file():
            return p.resolve()
        raise RuntimeError(f"SYLIXOS_SYDB does not point to sydb.py or its directory: {explicit}")
    for name in ("sydb.py", "sydb"):
        found = shutil.which(name)
        if found:
            return Path(found).resolve()
    raise RuntimeError(
        "sydb.py not found; set SYLIXOS_SYDB=/path/to/sydb.py (or directory) or add sydb.py to PATH"
    )


def load_board_client_class(sydb_path: Path):
    base_dir = sydb_path.parent
    client_py = base_dir / "sydb_lib" / "client.py"
    if not client_py.is_file():
        return None
    if str(base_dir) not in sys.path:
        sys.path.insert(0, str(base_dir))
    try:
        from sydb_lib.client import BoardClient
        return BoardClient
    except Exception:
        return None


def looks_like_libtest_elf(elf_path: Path) -> bool:
    try:
        data = elf_path.read_bytes()
    except OSError:
        return False
    return b"--exclude-should-panic" in data or b"exclude-should-panic" in data


def has_elf_section(data: bytes, target_name: bytes) -> bool:
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        return False
    e_shoff = struct.unpack_from("<Q", data, 40)[0]
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 58)
    if e_shoff == 0 or e_shnum == 0 or e_shentsize < 64 or e_shstrndx >= e_shnum:
        return False
    shstr_hdr_off = e_shoff + e_shstrndx * e_shentsize
    if shstr_hdr_off + 64 > len(data):
        return False
    shstr_off, shstr_size = struct.unpack_from("<QQ", data, shstr_hdr_off + 24)
    if shstr_off + shstr_size > len(data):
        return False
    shstr = data[shstr_off : shstr_off + shstr_size]
    for i in range(e_shnum):
        hdr_off = e_shoff + i * e_shentsize
        if hdr_off + 4 > len(data):
            return False
        name_off = struct.unpack_from("<I", data, hdr_off)[0]
        if name_off >= len(shstr):
            continue
        end = shstr.find(b"\x00", name_off)
        if end < 0:
            end = len(shstr)
        if shstr[name_off:end] == target_name:
            return True
    return False


def has_defined_elf_symbol(data: bytes, target_name: bytes) -> bool:
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2 or data[5] != 1:
        return False
    e_shoff = struct.unpack_from("<Q", data, 40)[0]
    e_shentsize, e_shnum = struct.unpack_from("<HH", data, 58)
    if e_shoff == 0 or e_shnum == 0 or e_shentsize < 64:
        return False
    for i in range(e_shnum):
        hdr_off = e_shoff + i * e_shentsize
        if hdr_off + 64 > len(data):
            return False
        sh_type = struct.unpack_from("<I", data, hdr_off + 4)[0]
        if sh_type not in (2, 11):
            continue
        sh_offset, sh_size = struct.unpack_from("<QQ", data, hdr_off + 24)
        sh_link = struct.unpack_from("<I", data, hdr_off + 40)[0]
        sh_entsize = struct.unpack_from("<Q", data, hdr_off + 56)[0]
        if sh_entsize < 24 or sh_link >= e_shnum or sh_offset + sh_size > len(data):
            continue
        str_hdr_off = e_shoff + sh_link * e_shentsize
        if str_hdr_off + 64 > len(data):
            continue
        str_off, str_size = struct.unpack_from("<QQ", data, str_hdr_off + 24)
        if str_off + str_size > len(data):
            continue
        strtab = data[str_off : str_off + str_size]
        count = sh_size // sh_entsize
        for j in range(count):
            sym_off = sh_offset + j * sh_entsize
            st_name = struct.unpack_from("<I", data, sym_off)[0]
            st_shndx = struct.unpack_from("<H", data, sym_off + 6)[0]
            if st_shndx == 0 or st_name >= len(strtab):
                continue
            end = strtab.find(b"\x00", st_name)
            if end < 0:
                end = len(strtab)
            if strtab[st_name:end] == target_name:
                return True
    return False


def looks_like_unwind_elf(elf_path: Path) -> bool:
    try:
        data = elf_path.read_bytes()
    except OSError:
        return False
    if not has_elf_section(data, b".gcc_except_table"):
        return False
    return has_defined_elf_symbol(data, b"rust_eh_personality")


class TransportError(RuntimeError):
    pass


class BoardClientTransport:
    def __init__(self, board_client_cls, board: str, port: int, token: str, arch: str, timeout_s: float):
        self._cls = board_client_cls
        self.board = board
        self.port = port
        self.token = token
        self.arch = arch
        self.timeout_s = timeout_s
        self.cli = None
        self.name = "client"

    def connect(self) -> None:
        self.cli = self._cls(
            self.board,
            port=self.port,
            token=self.token,
            timeout=self.timeout_s,
            arch=self.arch,
        )
        self.cli.connect()

    def reconnect(self) -> None:
        self.close()
        self.connect()

    def close(self) -> None:
        if self.cli is not None:
            try:
                self.cli.close()
            except Exception:
                pass
            self.cli = None

    def abort_inflight(self) -> None:
        self.close()

    def ws_create(self, ws_id: str) -> dict:
        return self.cli.ws_create(ws_id=ws_id)

    def ws_rm(self, ws_id: str) -> dict:
        if self.cli is None:
            self.connect()
        return self.cli.ws_rm(ws_id=ws_id, remove_all=False)

    def put_file(self, local_path: Path, remote_path: str, mode: int = 0o755) -> dict:
        return self.cli.put_file(str(local_path), remote_path, mode=mode, want_sha256=False, timeout=180.0)

    def exec_cmd(
        self,
        argv: list[str],
        cwd: str,
        env: list[str] | None,
        timeout_ms: int,
        max_bytes: int,
        stack_size: str,
    ) -> dict:
        return self.cli.exec_cmd(
            argv=argv,
            cwd=cwd,
            env=env or [],
            stdin_data=b"",
            timeout_ms=timeout_ms,
            max_bytes=max_bytes,
            stack_size=stack_size,
        )

    def proc_spawn(
        self,
        argv: list[str],
        cwd: str,
        env: list[str] | None,
        log_path: str,
        stack_size: str,
    ) -> int:
        res = self.cli.proc_spawn(
            argv=argv,
            cwd=cwd,
            env=env or [],
            log_path=log_path,
            stack_size=stack_size,
        )
        return int(res["pid"])

    def proc_status(self, pid: int) -> dict | None:
        entries = self.cli.proc_status(pid=pid)
        return entries[0] if entries else None

    def proc_kill(self, pid: int, sig: int = 9, pgroup: bool = True) -> dict:
        if self.cli is None:
            self.connect()
        return self.cli.proc_kill(pid=pid, sig=sig, pgroup=pgroup)

    def read_chunk(self, remote_path: str, offset: int, length: int) -> bytes:
        res = self.cli.read_file(path=remote_path, offset=offset, length=length, max_bytes=length)
        data = res.get("data", b"")
        return data if isinstance(data, (bytes, bytearray)) else str(data).encode("utf-8", errors="replace")

    def rm_files(self, paths: list[str]) -> None:
        if self.cli is None:
            self.connect()
        self.cli.rm(paths=paths, recursive=False)


class CliTransport:
    def __init__(self, sydb_path: Path, board: str, port: int, token: str, arch: str, direct: bool):
        self.sydb_path = sydb_path
        self.board = board
        self.port = port
        self.token = token
        self.arch = arch
        self.direct = direct
        self.active_proc = None
        self.name = "cli"

    def connect(self) -> None:
        pass

    def reconnect(self) -> None:
        pass

    def close(self) -> None:
        pass

    def abort_inflight(self) -> None:
        proc = self.active_proc
        if proc is not None and proc.poll() is None:
            try:
                proc.send_signal(signal.SIGINT)
                proc.wait(timeout=3.0)
            except Exception:
                try:
                    proc.kill()
                    proc.wait(timeout=2.0)
                except Exception:
                    pass

    def _base_cmd(self, as_json: bool = True) -> list[str]:
        cmd = [sys.executable, str(self.sydb_path), "--board", self.board, "--port", str(self.port)]
        if self.token:
            cmd.extend(["--token", self.token])
        if self.arch:
            cmd.extend(["--arch", self.arch])
        if self.direct:
            cmd.append("--direct")
        if as_json:
            cmd.append("--json")
        return cmd

    def _run_json(self, args: list[str], allow_nonzero_json: bool = False) -> object:
        cmd = self._base_cmd(as_json=True) + args
        env = {**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
        self.active_proc = proc
        try:
            out, err = proc.communicate()
        finally:
            self.active_proc = None
        if out.strip():
            try:
                data = json.loads(out)
                if proc.returncode == 0 or allow_nonzero_json:
                    return data
            except json.JSONDecodeError:
                pass
        raise TransportError(f"sydb CLI failed (rc={proc.returncode}): {err.strip() or out.strip()}")

    def ws_create(self, ws_id: str) -> dict:
        return self._run_json(["tmp", "create", ws_id])

    def ws_rm(self, ws_id: str) -> dict:
        return self._run_json(["tmp", "rm", ws_id])

    def put_file(self, local_path: Path, remote_path: str, mode: int = 0o755) -> dict:
        return self._run_json(["put", str(local_path), remote_path, "--mode", f"{mode:04o}"])

    def exec_cmd(
        self,
        argv: list[str],
        cwd: str,
        env: list[str] | None,
        timeout_ms: int,
        max_bytes: int,
        stack_size: str,
    ) -> dict:
        args = [
            "exec",
            "--cwd",
            cwd,
            "--timeout",
            str(timeout_ms),
            "--max-bytes",
            str(max_bytes),
            "--stack-size",
            stack_size,
        ]
        for item in env or []:
            args.extend(["--env", item])
        args.append("--")
        args.extend(argv)
        return self._run_json(args, allow_nonzero_json=True)

    def proc_spawn(
        self,
        argv: list[str],
        cwd: str,
        env: list[str] | None,
        log_path: str,
        stack_size: str,
    ) -> int:
        args = [
            "proc",
            "spawn",
            "--cwd",
            cwd,
            "--log",
            log_path,
            "--stack-size",
            stack_size,
        ]
        for item in env or []:
            args.extend(["--env", item])
        args.append("--")
        args.extend(argv)
        res = self._run_json(args)
        return int(res["pid"])

    def proc_status(self, pid: int) -> dict | None:
        entries = self._run_json(["proc", "status", "--pid", str(pid)])
        if isinstance(entries, list) and entries:
            return entries[0]
        return None

    def proc_kill(self, pid: int, sig: int = 9, pgroup: bool = True) -> dict:
        args = ["kill", str(pid), "--signal", str(sig)]
        if pgroup:
            args.append("--pgroup")
        return self._run_json(args)

    def read_chunk(self, remote_path: str, offset: int, length: int) -> bytes:
        cmd = self._base_cmd(as_json=False) + [
            "read",
            remote_path,
            "--offset",
            str(offset),
            "--len",
            str(length),
            "--max-bytes",
            str(length),
        ]
        env = {**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}
        p = subprocess.run(cmd, capture_output=True, env=env)
        if p.returncode != 0:
            raise TransportError(f"sydb read failed: {p.stderr.decode('utf-8', 'replace').strip()}")
        return p.stdout

    def rm_files(self, paths: list[str]) -> None:
        if paths:
            self._run_json(["rm"] + paths)


def parse_user_args(argv: list[str]) -> dict:
    info = {
        "passthrough": False,
        "filters": [],
        "exact": False,
        "skips": [],
        "run_ignored": "no",
        "nocapture": False,
        "exclude_sp": False,
        "force_in_process": False,
        "has_z_unstable": False,
        "has_test_threads": False,
        "run_opts": [],
        "raw_args": list(argv),
    }
    i = 0
    n = len(argv)
    while i < n:
        tok = argv[i]
        if tok == "--":
            info["filters"].extend(argv[i + 1:])
            break
        if tok in ("-h", "--help", "--list", "--bench"):
            info["passthrough"] = True
            i += 1
            continue
        if tok == "--exact":
            info["exact"] = True
            i += 1
            continue
        if tok in ("--nocapture", "--no-capture"):
            info["nocapture"] = True
            i += 1
            continue
        if tok == "--ignored":
            info["run_ignored"] = "only"
            i += 1
            continue
        if tok == "--include-ignored":
            info["run_ignored"] = "yes"
            i += 1
            continue
        if tok == "--exclude-should-panic":
            info["exclude_sp"] = True
            i += 1
            continue
        if tok == "--force-run-in-process":
            info["force_in_process"] = True
            i += 1
            continue
        if tok == "--skip":
            if i + 1 < n:
                info["skips"].append(argv[i + 1])
                i += 2
                continue
        if tok.startswith("--skip="):
            info["skips"].append(tok.split("=", 1)[1])
            i += 1
            continue
        if tok == "-Z":
            if i + 1 < n and argv[i + 1] == "unstable-options":
                info["has_z_unstable"] = True
                i += 2
                continue
        if tok == "-Zunstable-options":
            info["has_z_unstable"] = True
            i += 1
            continue
        if tok in VALUE_OPTS:
            if tok == "--test-threads":
                info["has_test_threads"] = True
            info["run_opts"].append(tok)
            if i + 1 < n:
                info["run_opts"].append(argv[i + 1])
                i += 2
            else:
                i += 1
            continue
        eq = tok.split("=", 1)[0] if "=" in tok else ""
        if eq in VALUE_OPTS:
            if eq == "--test-threads":
                info["has_test_threads"] = True
            info["run_opts"].append(tok)
            i += 1
            continue
        if tok.startswith("-"):
            info["run_opts"].append(tok)
            i += 1
            continue
        info["filters"].append(tok)
        i += 1
    return info


def parse_summary(stdout: str) -> dict | None:
    m = None
    for match in RESULT_SUMMARY_RE.finditer(stdout):
        m = match
    if m:
        return {
            "passed": int(m.group(1)),
            "failed": int(m.group(2)),
            "ignored": int(m.group(3)),
            "measured": int(m.group(4)),
            "filtered_out": int(m.group(5)),
        }
    last_suite = None
    for line in stdout.splitlines():
        s = line.strip()
        if s.startswith("{") and '"type"' in s and '"suite"' in s:
            try:
                ev = json.loads(s)
            except ValueError:
                continue
            if ev.get("type") == "suite" and ev.get("event") in ("ok", "failed"):
                last_suite = ev
    if last_suite and last_suite.get("event") == "ok":
        return {
            "passed": int(last_suite.get("passed", 0)),
            "failed": int(last_suite.get("failed", 0)),
            "ignored": int(last_suite.get("ignored", 0)),
            "measured": int(last_suite.get("measured", 0)),
            "filtered_out": int(last_suite.get("filtered_out", 0)),
        }
    return None


def parse_terse_list(stdout: str) -> list[str]:
    names = []
    for line in stdout.splitlines():
        if line.endswith(": test"):
            names.append(line[:-6])
    return names


def build_list_args(parsed: dict, extra_flags: list[str]) -> list[str]:
    args = ["--list", "--format", "terse"]
    if parsed["exact"]:
        args.append("--exact")
    if parsed["run_ignored"] == "only":
        args.append("--ignored")
    elif parsed["run_ignored"] == "yes":
        args.append("--include-ignored")
    for s in parsed["skips"]:
        args.extend(["--skip", s])
    args.extend(extra_flags)
    args.extend(parsed["filters"])
    return args


def build_fast_args(parsed: dict, include_force_in_process: bool) -> list[str]:
    args = list(parsed["run_opts"])
    if parsed["exact"]:
        args.append("--exact")
    if parsed["nocapture"]:
        args.append("--no-capture")
    if parsed["run_ignored"] == "only":
        args.append("--ignored")
    elif parsed["run_ignored"] == "yes":
        args.append("--include-ignored")
    for s in parsed["skips"]:
        args.extend(["--skip", s])
    args.extend(["-Z", "unstable-options", "--exclude-should-panic"])
    if include_force_in_process:
        args.append("--force-run-in-process")
    args.extend(parsed["filters"])
    return args


def build_slice_args(
    parsed: dict,
    batch: list[str],
    force_nocapture: bool,
    include_force_in_process: bool,
    force_single_thread: bool = False,
) -> list[str]:
    args = list(parsed["run_opts"])
    if force_single_thread and not parsed["has_test_threads"]:
        args.append("--test-threads=1")
    args.append("--exact")
    if force_nocapture or parsed["nocapture"]:
        args.append("--no-capture")
    if parsed["run_ignored"] != "no":
        args.append("--include-ignored")
    if include_force_in_process:
        args.extend(["-Z", "unstable-options", "--force-run-in-process"])
    elif parsed["has_z_unstable"]:
        args.extend(["-Z", "unstable-options"])
    args.extend(batch)
    return args


def check_elf_before_upload(elf_path: Path) -> None:
    check_script = Path(__file__).resolve().parent / "check-elf.py"
    if not check_script.is_file():
        raise RuntimeError(f"SYLIXOS_TEST_CHECK_ELF=1 but check-elf.py not found at {check_script}")
    env = {**os.environ, "PYTHONDONTWRITEBYTECODE": "1"}
    p = subprocess.run([sys.executable, str(check_script), str(elf_path)], env=env)
    if p.returncode != 0:
        raise RuntimeError(f"check-elf.py failed for {elf_path} (exit {p.returncode})")


class RunnerSession:
    def __init__(self, transport, ws_id: str, remote_dir: str, remote_bin: str, cfg: dict):
        self.tr = transport
        self.ws_id = ws_id
        self.remote_dir = remote_dir
        self.remote_bin = remote_bin
        self.cfg = cfg
        self.active_spawn_pid: int | None = None
        self.interrupted_sig: int | None = None
        self.had_timeout_or_kill: bool = False
        self.log_seq = 0
        self.exec_count = 0
        self.stream_fallbacks = 0

    def log_diag(self, msg: str) -> None:
        if self.cfg["verbose"]:
            sys.stderr.write(f"[sylixos-runner] {msg}\n")
            sys.stderr.flush()

    def handle_signal(self, signum: int, _frame) -> None:
        self.interrupted_sig = signum
        self.tr.abort_inflight()
        raise KeyboardInterrupt()

    def run_via_spawn_log(self, argv: list[str], env: list[str] | None, timeout_ms: int) -> dict:
        self.log_seq += 1
        log_path = f"{self.remote_dir}/run_{self.log_seq}.log"
        t0 = time.monotonic()
        pid = self.tr.proc_spawn(
            argv=argv,
            cwd=self.remote_dir,
            env=env,
            log_path=log_path,
            stack_size=self.cfg["stack_size"],
        )
        self.active_spawn_pid = pid
        timed_out = False
        st = None
        deadline = t0 + (timeout_ms / 1000.0)
        sleep_s = 0.02
        try:
            while True:
                st = self.tr.proc_status(pid)
                if st is not None and not st.get("alive", True):
                    self.active_spawn_pid = None
                    break
                if time.monotonic() >= deadline:
                    timed_out = True
                    self.had_timeout_or_kill = True
                    try:
                        self.tr.proc_kill(pid, sig=9, pgroup=True)
                    except Exception:
                        pass
                    time.sleep(0.05)
                    st = self.tr.proc_status(pid)
                    self.active_spawn_pid = None
                    break
                time.sleep(sleep_s)
                if sleep_s < 0.1:
                    sleep_s = min(0.1, sleep_s * 1.5)
        except KeyboardInterrupt:
            raise
        except Exception:
            self.active_spawn_pid = None
            raise

        chunks = []
        offset = 0
        try:
            while True:
                part = self.tr.read_chunk(log_path, offset=offset, length=LOG_READ_CHUNK)
                if not part:
                    break
                chunks.append(part)
                offset += len(part)
                if len(part) < LOG_READ_CHUNK:
                    break
        finally:
            try:
                self.tr.rm_files([log_path])
            except Exception:
                pass

        text = b"".join(chunks).decode("utf-8", errors="replace")
        exit_code = int(st.get("exit_code", -1)) if st else -1
        sig_num = int(st.get("signal", 0)) if st else 0
        if timed_out and exit_code < 0:
            exit_code = 137
            sig_num = 9
        res = {
            "pid": pid,
            "exit_code": exit_code,
            "signal": sig_num,
            "raw_status": st.get("raw_status") if st else None,
            "exit_status_recovered": bool(st.get("exit_status_recovered", False)) if st else False,
            "timed_out": timed_out,
            "stdout_truncated": False,
            "stderr_truncated": False,
            "stdout": text,
            "stderr": "",
            "elapsed_us": int((time.monotonic() - t0) * 1000000.0),
            "streamed": True,
        }
        if res.get("timed_out") or res.get("signal") == 9:
            self.had_timeout_or_kill = True
        return res

    def run_cmd(self, args: list[str], env: list[str] | None = None, allow_stream_retry: bool = True) -> dict:
        argv = [self.remote_bin] + args
        self.exec_count += 1
        if self.cfg["log_stream"]:
            return self.run_via_spawn_log(argv, env, self.cfg["timeout_ms"])
        res = self.tr.exec_cmd(
            argv=argv,
            cwd=self.remote_dir,
            env=env,
            timeout_ms=self.cfg["timeout_ms"],
            max_bytes=self.cfg["max_bytes"],
            stack_size=self.cfg["stack_size"],
        )
        if res.get("timed_out") or res.get("signal") == 9:
            self.had_timeout_or_kill = True
        if allow_stream_retry and not res.get("timed_out") and (
            res.get("stdout_truncated") or res.get("stderr_truncated")
        ):
            self.stream_fallbacks += 1
            self.log_diag("output truncated in sydb exec; retrying via proc spawn --log")
            return self.run_via_spawn_log(argv, env, self.cfg["timeout_ms"])
        return res

    def query_list(self, parsed: dict, extra_flags: list[str]) -> list[str]:
        res = self.run_cmd(build_list_args(parsed, extra_flags), allow_stream_retry=True)
        if res.get("exit_code") != 0 or res.get("timed_out"):
            raise RuntimeError(
                f"test --list failed (exit={res.get('exit_code')}, timed_out={res.get('timed_out')}): "
                f"{res.get('stderr', '').strip() or res.get('stdout', '').strip()}"
            )
        return parse_terse_list(res.get("stdout", ""))

    def probe_is_zabort(self) -> bool:
        res = self.run_cmd(
            ["--list", "--format", "terse"],
            env=[f"__RUST_TEST_INVOKE={ZABORT_PROBE_SENTINEL}"],
            allow_stream_retry=False,
        )
        if res.get("signal") == 6 and ZABORT_PROBE_SENTINEL in (res.get("stderr", "") + res.get("stdout", "")):
            return True
        return False

    def run_should_panic_zabort(self, sp_tests: list[str]) -> tuple[list[str], dict[str, dict]]:
        passed = []
        failed = {}
        for name in sp_tests:
            res = self.run_cmd([], env=[f"__RUST_TEST_INVOKE={name}"], allow_stream_retry=True)
            if not res.get("timed_out") and res.get("exit_code") == TR_OK:
                passed.append(name)
            else:
                failed[name] = {
                    "exit_code": res.get("exit_code"),
                    "signal": res.get("signal"),
                    "timed_out": res.get("timed_out"),
                    "stdout": res.get("stdout", ""),
                    "stderr": res.get("stderr", ""),
                }
        return passed, failed

    def run_should_panic_abort_only(self, parsed: dict, sp_tests: list[str]) -> tuple[list[str], dict[str, dict]]:
        passed = []
        failed = {}
        for name in sp_tests:
            args = build_slice_args(
                parsed,
                [name],
                force_nocapture=True,
                include_force_in_process=False,
                force_single_thread=True,
            )
            res = self.run_cmd(args, allow_stream_retry=True)
            if not res.get("timed_out") and res.get("signal") == 6:
                passed.append(name)
            else:
                failed[name] = {
                    "exit_code": res.get("exit_code"),
                    "signal": res.get("signal"),
                    "timed_out": res.get("timed_out"),
                    "stdout": res.get("stdout", ""),
                    "stderr": res.get("stderr", ""),
                }
        return passed, failed

    def bisect_non_sp(
        self,
        parsed: dict,
        tests: list[str],
        include_force_in_process: bool,
    ) -> tuple[list[str], dict[str, dict]]:
        passed: list[str] = []
        failed: dict[str, dict] = {}
        max_batch = self.cfg["max_batch"]

        def run_slice(batch: list[str]) -> None:
            if not batch:
                return
            if len(batch) > max_batch:
                for start in range(0, len(batch), max_batch):
                    run_slice(batch[start:start + max_batch])
                return
            args = build_slice_args(
                parsed,
                batch,
                force_nocapture=(len(batch) == 1),
                include_force_in_process=include_force_in_process,
                force_single_thread=True,
            )
            res = self.run_cmd(args, allow_stream_retry=True)
            if res.get("exit_code") == 0 and not res.get("timed_out"):
                passed.extend(batch)
                return
            if len(batch) == 1:
                failed[batch[0]] = {
                    "exit_code": res.get("exit_code"),
                    "signal": res.get("signal"),
                    "timed_out": res.get("timed_out"),
                    "stdout": res.get("stdout", ""),
                    "stderr": res.get("stderr", ""),
                }
                return
            mid = len(batch) // 2
            run_slice(batch[:mid])
            run_slice(batch[mid:])

        run_slice(tests)
        return passed, failed


def emit_raw_result(res: dict) -> int:
    if res.get("stdout"):
        sys.stdout.write(res["stdout"])
        sys.stdout.flush()
    if res.get("stderr"):
        sys.stderr.write(res["stderr"])
        sys.stderr.flush()
    if res.get("timed_out"):
        sys.stderr.write(f"[sylixos-runner] remote process timed out (exit={res.get('exit_code')})\n")
        return 124
    ec = int(res.get("exit_code", 1))
    return ec if 0 <= ec < 256 else 1


def format_failure_block(name: str, info: dict) -> str:
    lines = [f"---- {name} ----"]
    if info.get("timed_out"):
        lines.append("timed out on target board (process group killed)")
    else:
        lines.append(f"exit_code={info.get('exit_code')} signal={info.get('signal')}")
    if info.get("stdout"):
        lines.append(info["stdout"].rstrip("\n"))
    if info.get("stderr"):
        lines.append(info["stderr"].rstrip("\n"))
    return "\n".join(lines) + "\n"


def emit_combined_report(
    passed_non_sp: list[str],
    passed_sp: list[str],
    failed: dict[str, dict],
    ignored_names: list[str],
    skipped_sp: list[str],
    filtered_out: int,
    elapsed_s: float,
    abort_only_sp: bool,
) -> int:
    total_run = len(passed_non_sp) + len(passed_sp) + len(failed) + len(ignored_names)
    sys.stdout.write(f"\nrunning {total_run} test{'s' if total_run != 1 else ''}\n")
    for name in sorted(passed_non_sp):
        sys.stdout.write(f"test {name} ... ok\n")
    sp_tag = " - should panic (abort-only)" if abort_only_sp else " - should panic"
    for name in sorted(passed_sp):
        sys.stdout.write(f"test {name}{sp_tag} ... ok\n")
    for name in sorted(ignored_names):
        sys.stdout.write(f"test {name} ... ignored\n")
    for name in sorted(failed):
        sys.stdout.write(f"test {name} ... FAILED\n")
    if failed:
        sys.stdout.write("\nfailures:\n\n")
        for name in sorted(failed):
            sys.stdout.write(format_failure_block(name, failed[name]))
            sys.stdout.write("\n")
        sys.stdout.write("failures:\n")
        for name in sorted(failed):
            sys.stdout.write(f"    {name}\n")
    if skipped_sp:
        sys.stderr.write(
            f"[sylixos-runner] skipped {len(skipped_sp)} #[should_panic] test(s) "
            f"(rebuild with RUSTFLAGS=\"-Zpanic_abort_tests\" for exact should_panic verification): "
            f"{', '.join(sorted(skipped_sp))}\n"
        )
    status = "FAILED" if failed else "ok"
    total_passed = len(passed_non_sp) + len(passed_sp)
    total_failed = len(failed)
    total_ignored = len(ignored_names)
    sys.stdout.write(
        f"\ntest result: {status}. {total_passed} passed; {total_failed} failed; "
        f"{total_ignored} ignored; 0 measured; {filtered_out} filtered out; finished in {elapsed_s:.2f}s\n\n"
    )
    sys.stdout.flush()
    return 101 if failed else 0


def run_session(elf_path: Path, user_argv: list[str]) -> int:
    board = os.environ.get("SYLIXOS_BOARD", "").strip()
    if not board:
        sys.stderr.write("error: SYLIXOS_BOARD environment variable is required\n")
        return 2
    if not elf_path.is_file():
        sys.stderr.write(f"error: ELF file not found: {elf_path}\n")
        return 2

    if env_flag("SYLIXOS_TEST_CHECK_ELF", False):
        check_elf_before_upload(elf_path)

    port = env_int("SYLIXOS_PORT", DEFAULT_PORT, minimum=1)
    token = os.environ.get("SYLIXOS_TOKEN", "").strip()
    arch = os.environ.get("SYLIXOS_ARCH", "arm64").strip() or "arm64"
    transport_pref = os.environ.get("SYLIXOS_TEST_TRANSPORT", "auto").strip().lower() or "auto"
    mode = os.environ.get("SYLIXOS_TEST_MODE", "auto").strip().lower() or "auto"
    sp_policy = os.environ.get("SYLIXOS_TEST_SHOULD_PANIC", "auto").strip().lower() or "auto"
    stack_size = os.environ.get("SYLIXOS_TEST_STACK_SIZE", DEFAULT_STACK_SIZE).strip() or DEFAULT_STACK_SIZE
    timeout_ms = env_int("SYLIXOS_TEST_TIMEOUT_MS", DEFAULT_TIMEOUT_MS, minimum=500)
    max_bytes = env_int("SYLIXOS_TEST_MAX_BYTES", DEFAULT_MAX_BYTES, minimum=4096)
    max_batch = env_int("SYLIXOS_TEST_MAX_BATCH", DEFAULT_MAX_BATCH, minimum=1)
    log_stream = env_flag("SYLIXOS_TEST_LOG_STREAM", False)
    keep_remote = env_flag("SYLIXOS_TEST_KEEP_REMOTE", False)
    direct = env_flag("SYLIXOS_TEST_DIRECT", False)
    verbose = env_flag("SYLIXOS_TEST_VERBOSE", False)
    custom_ws = os.environ.get("SYLIXOS_TEST_WORKSPACE", "").strip()
    ws_id = custom_ws or f"rusttest-{os.getpid()}-{secrets.token_hex(4)}"

    sydb_path = resolve_sydb_path()
    transport = None
    if transport_pref in ("auto", "client"):
        cls = load_board_client_class(sydb_path)
        if cls is not None:
            transport = BoardClientTransport(
                cls,
                board=board,
                port=port,
                token=token,
                arch=arch,
                timeout_s=max(30.0, timeout_ms / 1000.0 + 15.0),
            )
        elif transport_pref == "client":
            raise RuntimeError(f"sydb_lib.client.BoardClient unavailable alongside {sydb_path}")
    if transport is None:
        transport = CliTransport(
            sydb_path=sydb_path,
            board=board,
            port=port,
            token=token,
            arch=arch,
            direct=direct,
        )

    parsed = parse_user_args(user_argv)
    is_libtest = looks_like_libtest_elf(elf_path)
    is_unwind = is_libtest and looks_like_unwind_elf(elf_path)
    if mode == "auto":
        if is_libtest:
            effective_mode = "native" if (is_unwind and sp_policy != "skip") else "hybrid"
        else:
            effective_mode = "raw"
    else:
        effective_mode = mode

    cfg = {
        "stack_size": stack_size,
        "timeout_ms": timeout_ms,
        "max_bytes": max_bytes,
        "max_batch": max_batch,
        "log_stream": log_stream,
        "verbose": verbose,
    }

    t_start = time.monotonic()
    transport.connect()
    ws_created = False
    session = None
    prev_int = signal.getsignal(signal.SIGINT)
    prev_term = signal.getsignal(signal.SIGTERM)
    try:
        ws_info = transport.ws_create(ws_id)
        ws_created = True
        remote_dir = ws_info["path"]
        bin_name = re.sub(r"[^A-Za-z0-9._-]", "_", elf_path.name) or "test_bin"
        remote_bin = f"{remote_dir}/{bin_name}"
        session = RunnerSession(transport, ws_id, remote_dir, remote_bin, cfg)
        signal.signal(signal.SIGINT, session.handle_signal)
        signal.signal(signal.SIGTERM, session.handle_signal)

        t_put0 = time.monotonic()
        transport.put_file(elf_path, remote_bin, mode=0o755)
        session.log_diag(
            f"transport={transport.name} mode={effective_mode} board={board} "
            f"put={(time.monotonic() - t_put0) * 1000.0:.1f}ms ws={ws_id}"
        )

        if effective_mode in ("raw", "native") or parsed["passthrough"]:
            res = session.run_cmd(user_argv, allow_stream_retry=True)
            return emit_raw_result(res)

        include_force_in_process = effective_mode == "hybrid"
        fast_args = build_fast_args(parsed, include_force_in_process=include_force_in_process)
        r_fast = session.run_cmd(fast_args, allow_stream_retry=True)
        fast_summary = parse_summary(r_fast.get("stdout", "")) if (
            r_fast.get("exit_code") == 0 and not r_fast.get("timed_out")
        ) else None

        if fast_summary is not None and (fast_summary["filtered_out"] == 0 or parsed["exclude_sp"]):
            session.log_diag(f"fast-path ok in {session.exec_count} rpc(s)")
            return emit_raw_result(r_fast)

        all_list = session.query_list(parsed, [])
        non_sp_list = session.query_list(parsed, ["-Z", "unstable-options", "--exclude-should-panic"])
        non_sp_set = set(non_sp_list)
        sp_all = [t for t in all_list if t not in non_sp_set]

        ignored_set: set[str] = set()
        if parsed["run_ignored"] == "no" and (fast_summary is None or sp_all):
            ignored_set = set(session.query_list(parsed, ["--ignored"]))

        non_sp_to_run = [t for t in non_sp_list if t not in ignored_set]
        non_sp_ignored = [t for t in non_sp_list if t in ignored_set]
        sp_to_run = [t for t in sp_all if t not in ignored_set]
        sp_ignored = [t for t in sp_all if t in ignored_set]

        if fast_summary is not None and (not sp_to_run or parsed["exclude_sp"]):
            session.log_diag(f"fast-path ok with 0 active should_panic in {session.exec_count} rpc(s)")
            return emit_raw_result(r_fast)

        failed: dict[str, dict] = {}
        if fast_summary is not None:
            passed_non_sp = list(non_sp_to_run)
        elif len(non_sp_to_run) == 1 and (r_fast.get("timed_out") or parsed["nocapture"]):
            passed_non_sp = []
            failed[non_sp_to_run[0]] = {
                "exit_code": r_fast.get("exit_code"),
                "signal": r_fast.get("signal"),
                "timed_out": r_fast.get("timed_out"),
                "stdout": r_fast.get("stdout", ""),
                "stderr": r_fast.get("stderr", ""),
            }
        else:
            passed_non_sp, non_sp_failed = session.bisect_non_sp(
                parsed,
                non_sp_to_run,
                include_force_in_process=include_force_in_process,
            )
            failed.update(non_sp_failed)

        passed_sp: list[str] = []
        skipped_sp: list[str] = []
        abort_only_sp = False

        if sp_to_run and not parsed["exclude_sp"]:
            if sp_policy == "skip":
                skipped_sp = list(sp_to_run)
            else:
                use_zabort = False
                if effective_mode == "hybrid":
                    use_zabort = session.probe_is_zabort()
                    session.log_diag(f"zabort_probe={use_zabort} sp_count={len(sp_to_run)}")
                if use_zabort:
                    sp_ok, sp_fail = session.run_should_panic_zabort(sp_to_run)
                    passed_sp.extend(sp_ok)
                    failed.update(sp_fail)
                elif sp_policy == "abort_only":
                    abort_only_sp = True
                    sp_ok, sp_fail = session.run_should_panic_abort_only(parsed, sp_to_run)
                    passed_sp.extend(sp_ok)
                    failed.update(sp_fail)
                else:
                    skipped_sp = list(sp_to_run)

        all_ignored = non_sp_ignored + sp_ignored
        unfiltered_total = len(all_list)
        if parsed["filters"] or parsed["skips"] or parsed["run_ignored"] == "only":
            full_list = session.query_list(
                {**parsed, "filters": [], "skips": [], "exact": False, "run_ignored": "no"},
                [],
            )
            unfiltered_total = len(full_list)
        accounted = len(passed_non_sp) + len(passed_sp) + len(failed) + len(all_ignored)
        filtered_out = max(0, unfiltered_total - accounted)
        elapsed_s = time.monotonic() - t_start
        session.log_diag(
            f"done rpcs={session.exec_count} stream_fallbacks={session.stream_fallbacks} "
            f"elapsed={elapsed_s:.2f}s"
        )
        return emit_combined_report(
            passed_non_sp=passed_non_sp,
            passed_sp=passed_sp,
            failed=failed,
            ignored_names=all_ignored,
            skipped_sp=skipped_sp,
            filtered_out=filtered_out,
            elapsed_s=elapsed_s,
            abort_only_sp=abort_only_sp,
        )
    except KeyboardInterrupt:
        sig_num = session.interrupted_sig if session and session.interrupted_sig else signal.SIGINT
        return 128 + int(sig_num)
    finally:
        signal.signal(signal.SIGINT, prev_int)
        signal.signal(signal.SIGTERM, prev_term)
        reconnected = False
        if session is not None and session.interrupted_sig is not None:
            try:
                transport.reconnect()
                reconnected = True
            except Exception as exc:
                sys.stderr.write(f"[sylixos-runner] warning: reconnect failed during cleanup: {exc}\n")
        if session is not None and session.active_spawn_pid is not None:
            session.had_timeout_or_kill = True
            try:
                if not reconnected:
                    transport.reconnect()
                    reconnected = True
                transport.proc_kill(session.active_spawn_pid, sig=9, pgroup=True)
            except Exception as exc:
                sys.stderr.write(
                    f"[sylixos-runner] warning: failed to kill process group {session.active_spawn_pid}: {exc}\n"
                )
            session.active_spawn_pid = None
        if ws_created and not keep_remote:
            had_timeout_or_kill = session is not None and (
                session.had_timeout_or_kill or session.interrupted_sig is not None
            )
            if had_timeout_or_kill:
                time.sleep(0.05)
            try:
                rm_res = transport.ws_rm(ws_id)
                if not had_timeout_or_kill:
                    for _ in range(20):
                        if not (isinstance(rm_res, dict) and rm_res.get("workspaces_skipped")):
                            break
                        time.sleep(0.05)
                        rm_res = transport.ws_rm(ws_id)
                if isinstance(rm_res, dict) and rm_res.get("workspaces_skipped"):
                    warn = rm_res.get("warning") or f"skipped removing workspace {ws_id}"
                    sys.stderr.write(f"[sylixos-runner] warning: {warn}\n")
            except Exception as exc:
                sys.stderr.write(f"[sylixos-runner] warning: failed to clean workspace {ws_id}: {exc}\n")
        transport.close()


def main(argv: list[str] | None = None) -> int:
    raw = list(sys.argv[1:] if argv is None else argv)
    if not raw or raw[0] in ("-h", "--help"):
        print_usage()
        return 0
    elf_path = Path(raw[0]).resolve()
    try:
        return run_session(elf_path, raw[1:])
    except Exception as exc:
        sys.stderr.write(f"[sylixos-runner] error: {exc}\n")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
