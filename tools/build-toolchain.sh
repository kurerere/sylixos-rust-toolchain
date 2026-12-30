#!/usr/bin/env bash
set -euo pipefail

export PYTHONDONTWRITEBYTECODE=1

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
RUST_DIR="${REPO_ROOT}/rust"
PATCH_DIR="${REPO_ROOT}/patches"
BASE_REVS_FILE="${PATCH_DIR}/BASE_REVS.txt"
DIST_ROOT="${REPO_ROOT}/dist"
DIST_NAME="sylixos-rust-toolchain"
DIST_DIR="${DIST_ROOT}/${DIST_NAME}"
STAGE1_DIR="${RUST_DIR}/build/host/stage1"
STAGE1_STAMP_FILE="${STAGE1_DIR}/.sylixos-stage1-stamp.json"
LD_SRC_DIR="${REPO_ROOT}/tools/sylixos-rust-ld"
LD_BIN_DIR="${RUST_DIR}/build/sylixos-ld-bin"

read_base_rev() {
    local key="$1"
    if [[ ! -f "${BASE_REVS_FILE}" ]]; then
        echo "error: missing ${BASE_REVS_FILE}" >&2
        exit 1
    fi
    local val
    val="$(awk -F= -v k="${key}" '$1 == k { print $2; exit }' "${BASE_REVS_FILE}" | tr -d '[:space:]')"
    if [[ -z "${val}" ]]; then
        echo "error: missing key '${key}' in ${BASE_REVS_FILE}" >&2
        exit 1
    fi
    echo "${val}"
}

RUST_TAG="$(read_base_rev rust_tag)"
RUST_REV="$(read_base_rev rust_rev)"
TARBALL_PATH="${DIST_ROOT}/sylixos-rust-toolchain-${RUST_TAG}-linux-x86_64.tar.gz"

PACK_ONLY=0
ALLOW_STALE_STAGE1=0
RUST_SRC_ONLY=0
INCLUDE_RUST_SRC=1
VENDOR_RUST_SRC=1
NO_LINK=0
MAKE_TARBALL=1
MAKE_TARBALL_EXPLICIT=0
STRIP_HOST="${STRIP_HOST:-1}"
TOOLCHAIN_NAME="sylixos"
TARGETS_OVERRIDE=""

usage() {
    cat <<EOF
Usage: SYLIXOS_BASE=<path> build-toolchain.sh [OPTIONS]

Options:
  --pack-only             Reuse existing rust/build/host/stage1 (verifies stage1 fingerprint stamp)
  --allow-stale-stage1    Bypass stage1 fingerprint stamp check when using --pack-only
  --rust-src-only         Refresh lib/rustlib/src/rust inside existing dist toolchain without rebuilding rustc
  --no-rust-src           Skip packaging rust-src into lib/rustlib/src/rust
  --no-rust-src-vendor    Package rust-src without offline cargo vendor directory
  --no-link               Skip rustup toolchain link
  --targets <list>        Comma-separated SylixOS targets (default: aarch64-unknown-sylixos, plus x86_64-unknown-sylixos when SYLIXOS_X86_64_BASE is set)
  --tarball               Generate dist/sylixos-rust-toolchain-${RUST_TAG}-linux-x86_64.tar.gz and .sha256 (default)
  --no-tarball            Skip generating release tarball and sha256
  --tarball-path <path>   Custom output path for release .tar.gz
  --strip                 Strip host ELF binaries with strip --strip-unneeded (default)
  --no-strip              Keep unstripped host ELF binaries
  --toolchain-name <name> Name used for rustup toolchain link (default: sylixos)
  -h, --help              Show this help message

Environment:
  SYLIXOS_BASE            Required path to ARM64 SylixOS Base directory (optional with --rust-src-only)
  SYLIXOS_X86_64_BASE     Optional path to X86_64 SylixOS Base directory (enables x86_64-unknown-sylixos)
  RUSTC_BIN               Optional path to host rustc binary (defaults to matching rust_tag or rustc in PATH)
  CARGO_BIN               Optional path to host cargo binary (defaults to matching rust_tag or cargo in PATH)
  SYLIXOS_CC              Optional path to aarch64-sylixos-elf-gcc
  SYLIXOS_X86_64_CC       Optional path to x86_64-sylixos-elf-gcc
  SOURCE_DATE_EPOCH       Optional UNIX timestamp for reproducible tarball (defaults to git HEAD commit time)
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --pack-only)
            PACK_ONLY=1
            shift
            ;;
        --allow-stale-stage1)
            ALLOW_STALE_STAGE1=1
            shift
            ;;
        --rust-src-only)
            RUST_SRC_ONLY=1
            shift
            ;;
        --no-rust-src)
            INCLUDE_RUST_SRC=0
            shift
            ;;
        --no-rust-src-vendor)
            VENDOR_RUST_SRC=0
            shift
            ;;
        --no-link)
            NO_LINK=1
            shift
            ;;
        --tarball)
            MAKE_TARBALL=1
            MAKE_TARBALL_EXPLICIT=1
            shift
            ;;
        --no-tarball)
            MAKE_TARBALL=0
            MAKE_TARBALL_EXPLICIT=1
            shift
            ;;
        --tarball-path)
            if [[ $# -lt 2 ]]; then
                echo "error: --tarball-path requires a value" >&2
                exit 1
            fi
            TARBALL_PATH="$2"
            MAKE_TARBALL=1
            MAKE_TARBALL_EXPLICIT=1
            shift 2
            ;;
        --strip)
            STRIP_HOST=1
            shift
            ;;
        --no-strip)
            STRIP_HOST=0
            shift
            ;;
        --toolchain-name)
            if [[ $# -lt 2 ]]; then
                echo "error: --toolchain-name requires a value" >&2
                exit 1
            fi
            TOOLCHAIN_NAME="$2"
            shift 2
            ;;
        --targets)
            if [[ $# -lt 2 ]]; then
                echo "error: --targets requires a value" >&2
                exit 1
            fi
            TARGETS_OVERRIDE="$2"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

if [[ "${RUST_SRC_ONLY}" -eq 1 && "${INCLUDE_RUST_SRC}" -eq 0 ]]; then
    echo "error: --rust-src-only cannot be combined with --no-rust-src" >&2
    exit 1
fi

if [[ "${RUST_SRC_ONLY}" -eq 1 && "${MAKE_TARBALL_EXPLICIT}" -eq 0 ]]; then
    MAKE_TARBALL=0
fi

if [[ -z "${SOURCE_DATE_EPOCH:-}" ]]; then
    SOURCE_DATE_EPOCH="$(git -C "${REPO_ROOT}" log -1 --format=%ct 2>/dev/null || date -u +%s)"
fi
export SOURCE_DATE_EPOCH

SYLIXOS_TARGETS=()
if [[ -n "${TARGETS_OVERRIDE}" ]]; then
    IFS=',' read -r -a _raw_targets <<< "${TARGETS_OVERRIDE}"
    for _t in "${_raw_targets[@]}"; do
        _t="${_t//[[:space:]]/}"
        [[ -n "${_t}" ]] || continue
        case "${_t}" in
            aarch64-unknown-sylixos|x86_64-unknown-sylixos)
                SYLIXOS_TARGETS+=("${_t}")
                ;;
            *)
                echo "error: unsupported target in --targets: ${_t}" >&2
                exit 1
                ;;
        esac
    done
    if [[ "${#SYLIXOS_TARGETS[@]}" -eq 0 ]]; then
        echo "error: --targets produced an empty target list" >&2
        exit 1
    fi
else
    SYLIXOS_TARGETS=("aarch64-unknown-sylixos")
    if [[ -n "${SYLIXOS_X86_64_BASE:-}" ]]; then
        SYLIXOS_TARGETS+=("x86_64-unknown-sylixos")
    fi
fi

has_target() {
    local want="$1"
    local t
    for t in "${SYLIXOS_TARGETS[@]}"; do
        if [[ "${t}" == "${want}" ]]; then
            return 0
        fi
    done
    return 1
}

if [[ "${RUST_SRC_ONLY}" -eq 0 ]]; then
    if has_target "aarch64-unknown-sylixos"; then
        if [[ -z "${SYLIXOS_BASE:-}" ]]; then
            echo "error: SYLIXOS_BASE is not set" >&2
            echo "hint: SYLIXOS_BASE=/path/to/sylixos-base $0" >&2
            exit 1
        fi
        if [[ ! -d "${SYLIXOS_BASE}" ]]; then
            echo "error: SYLIXOS_BASE does not exist: ${SYLIXOS_BASE}" >&2
            exit 1
        fi
        export SYLIXOS_BASE
    fi
    if has_target "x86_64-unknown-sylixos"; then
        if [[ -z "${SYLIXOS_X86_64_BASE:-}" ]]; then
            if [[ -n "${SYLIXOS_BASE:-}" && -f "${SYLIXOS_BASE}/libsylixos/build/X86_64/Release/libvpmpdm.so" ]]; then
                export SYLIXOS_X86_64_BASE="${SYLIXOS_BASE}"
            else
                echo "error: SYLIXOS_X86_64_BASE is not set for x86_64-unknown-sylixos" >&2
                exit 1
            fi
        fi
        if [[ ! -d "${SYLIXOS_X86_64_BASE}" ]]; then
            echo "error: SYLIXOS_X86_64_BASE does not exist: ${SYLIXOS_X86_64_BASE}" >&2
            exit 1
        fi
        export SYLIXOS_X86_64_BASE
    fi
fi

resolve_host_tool() {
    local env_name="$1"
    local tool_name="$2"
    local candidate="${!env_name:-}"
    if [[ -n "${candidate}" ]]; then
        if [[ ! -x "${candidate}" ]]; then
            echo "error: ${env_name} is not executable: ${candidate}" >&2
            exit 1
        fi
    else
        if command -v rustup >/dev/null 2>&1; then
            local by_tag=""
            by_tag="$(rustup which --toolchain "${RUST_TAG}" "${tool_name}" 2>/dev/null || true)"
            if [[ -n "${by_tag}" && -x "${by_tag}" && "${by_tag}" != "${DIST_ROOT}/"* ]]; then
                echo "${by_tag}"
                return 0
            fi
        fi
        candidate="$(command -v "${tool_name}" || true)"
        if [[ -z "${candidate}" ]]; then
            echo "error: ${tool_name} not found in PATH; set ${env_name}" >&2
            exit 1
        fi
    fi

    local resolved
    resolved="$(readlink -f "${candidate}" 2>/dev/null || echo "${candidate}")"
    if [[ "$(basename "${resolved}")" == "rustup" ]]; then
        if ! command -v rustup >/dev/null 2>&1; then
            echo "error: ${candidate} is a rustup shim but rustup is not in PATH; set ${env_name}" >&2
            exit 1
        fi
        local via_rustup=""
        via_rustup="$(rustup which "${tool_name}" 2>/dev/null || true)"
        if [[ -n "${via_rustup}" && -x "${via_rustup}" && "${via_rustup}" != "${DIST_ROOT}/"* ]]; then
            resolved="${via_rustup}"
        else
            local tc
            while read -r tc _; do
                [[ -n "${tc}" && "${tc}" != "${TOOLCHAIN_NAME}" ]] || continue
                via_rustup="$(rustup which --toolchain "${tc}" "${tool_name}" 2>/dev/null || true)"
                if [[ -n "${via_rustup}" && -x "${via_rustup}" && "${via_rustup}" != "${DIST_ROOT}/"* ]]; then
                    resolved="${via_rustup}"
                    break
                fi
            done < <(rustup toolchain list 2>/dev/null || true)
        fi
        if [[ "$(basename "${resolved}")" == "rustup" ]]; then
            echo "error: failed to resolve non-shim host ${tool_name}; set ${env_name} explicitly" >&2
            exit 1
        fi
    fi

    echo "${resolved}"
}

verify_host_tool_version() {
    local tool_name="$1"
    local tool_bin="$2"
    local expected_tag="$3"
    local ver_line=""
    ver_line="$("${tool_bin}" -V 2>/dev/null || true)"
    if [[ -z "${ver_line}" ]]; then
        echo "error: failed to query version from ${tool_name}: ${tool_bin}" >&2
        exit 1
    fi
    local raw_ver
    raw_ver="$(awk '{print $2}' <<< "${ver_line}")"
    local actual_core="${raw_ver%%-*}"
    local expected_core="${expected_tag%%-*}"
    if [[ "${actual_core}" != "${expected_core}" ]]; then
        echo "error: host ${tool_name} version mismatch: got '${ver_line}' (core ${actual_core}), expected rust_tag '${expected_tag}' (${expected_core})" >&2
        echo "hint: install Rust ${expected_tag} or set RUSTC_BIN/CARGO_BIN explicitly" >&2
        exit 1
    fi
}

rustdoc_matches_stage1() {
    local doc_bin="$1"
    [[ -x "${doc_bin}" ]] || return 1
    local driver_name=""
    driver_name="$(readelf -d "${doc_bin}" 2>/dev/null | sed -n 's/.*Shared library: \[\(librustc_driver-[^]]*\.so\)\].*/\1/p' | head -n 1)"
    if [[ -z "${driver_name}" ]]; then
        return 0
    fi
    [[ -e "${STAGE1_DIR}/lib/${driver_name}" ]]
}

locate_stage1_rustdoc() {
    local candidates=(
        "${STAGE1_DIR}/bin/rustdoc"
        "${RUST_DIR}/build/host/stage1-tools/x86_64-unknown-linux-gnu/release/rustdoc-tool-binary"
    )
    local c
    for c in "${candidates[@]}"; do
        if rustdoc_matches_stage1 "${c}"; then
            echo "${c}"
            return 0
        fi
    done
    return 1
}

STAGING_DIR="${DIST_ROOT}/.${DIST_NAME}.staging.$$"
OLD_DIR="${DIST_ROOT}/.${DIST_NAME}.old.$$"
RUST_SRC_STAGING=""
RUST_SRC_OLD=""
TMP_TARBALL=""
TMP_LD_TARGET=""
TMP_FINGERPRINT=""

cleanup() {
    rm -rf "${STAGING_DIR}" "${OLD_DIR}"
    if [[ -n "${RUST_SRC_STAGING}" ]]; then
        rm -rf "${RUST_SRC_STAGING}"
    fi
    if [[ -n "${RUST_SRC_OLD}" ]]; then
        rm -rf "${RUST_SRC_OLD}"
    fi
    if [[ -n "${TMP_TARBALL}" ]]; then
        rm -f "${TMP_TARBALL}"
    fi
    if [[ -n "${TMP_LD_TARGET}" ]]; then
        rm -rf "${TMP_LD_TARGET}"
    fi
    if [[ -n "${TMP_FINGERPRINT}" ]]; then
        rm -f "${TMP_FINGERPRINT}"
    fi
}
trap cleanup EXIT

compute_source_fingerprint() {
    local out_json="$1"
    shift
    python3 - "${REPO_ROOT}" "${RUST_DIR}" "${out_json}" "$@" <<'EOF'
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

repo_root = Path(sys.argv[1])
rust_dir = Path(sys.argv[2])
out_json = Path(sys.argv[3])
targets = sorted(set(sys.argv[4:]))


def sha256_file(path: Path) -> str | None:
    if not path.is_file():
        return None
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1048576), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_tree(root: Path) -> str | None:
    if not root.is_dir():
        return None
    h = hashlib.sha256()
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
            key = (rel / name).as_posix().encode("utf-8", errors="surrogateescape")
            h.update(key + b"\0")
            if p.is_symlink():
                h.update(b"L\0" + os.readlink(p).encode("utf-8", errors="surrogateescape") + b"\0")
            else:
                h.update(b"F\0" + p.read_bytes() + b"\0")
    return h.hexdigest()


def git_head_and_diff_hash(repo_dir: Path, exclude_sub: str) -> tuple[str | None, str | None]:
    if not repo_dir.is_dir():
        return None, None
    res = subprocess.run(
        ["git", "-C", str(repo_dir), "rev-parse", "HEAD"],
        capture_output=True,
        text=True,
    )
    if res.returncode != 0:
        return None, None
    head = res.stdout.strip()
    git_dir = subprocess.run(
        ["git", "-C", str(repo_dir), "rev-parse", "--absolute-git-dir"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.strip()
    with tempfile.TemporaryDirectory(prefix="sylixos-fp-") as td:
        td_path = Path(td)
        tmp_index = td_path / "index"
        tmp_obj = td_path / "objects"
        tmp_obj.mkdir()
        env = os.environ.copy()
        env["GIT_INDEX_FILE"] = str(tmp_index)
        env["GIT_OBJECT_DIRECTORY"] = str(tmp_obj)
        env["GIT_ALTERNATE_OBJECT_DIRECTORIES"] = str(Path(git_dir) / "objects")
        subprocess.run(["git", "-C", str(repo_dir), "read-tree", "HEAD"], env=env, check=True)
        excl_args = ["--", f":!{exclude_sub}"] if exclude_sub else []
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
        excl_b = exclude_sub.encode("utf-8")
        excl_p = (exclude_sub + "/").encode("utf-8")
        uniq = []
        seen = set()
        for raw in (diff_names + other_names).split(b"\0"):
            if not raw:
                continue
            if exclude_sub and (raw == excl_b or raw.startswith(excl_p)):
                continue
            if raw not in seen:
                seen.add(raw)
                uniq.append(raw)
        if uniq:
            flist = td_path / "files"
            flist.write_bytes(b"\0".join(uniq) + b"\0")
            subprocess.run(
                [
                    "git",
                    "-C",
                    str(repo_dir),
                    "add",
                    "-A",
                    f"--pathspec-from-file={flist}",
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
        return head, hashlib.sha256(patch_bytes).hexdigest()


rust_head, rust_tree_sha = git_head_and_diff_hash(rust_dir, "library/backtrace")
bt_head, bt_tree_sha = git_head_and_diff_hash(rust_dir / "library" / "backtrace", "")

fp = {
    "base_revs_sha256": sha256_file(repo_root / "patches" / "BASE_REVS.txt"),
    "rust_patch_sha256": sha256_file(repo_root / "patches" / "rust.patch"),
    "backtrace_patch_sha256": sha256_file(repo_root / "patches" / "backtrace.patch"),
    "rust_head": rust_head,
    "backtrace_head": bt_head,
    "rust_tree_sha256": rust_tree_sha,
    "backtrace_tree_sha256": bt_tree_sha,
    "libc_sha256": sha256_tree(repo_root / "crates" / "libc"),
    "sylixos_rust_ld_sha256": sha256_tree(repo_root / "tools" / "sylixos-rust-ld"),
    "bootstrap_toml_sha256": sha256_file(rust_dir / "bootstrap.toml"),
    "targets": targets,
}
out_json.write_text(json.dumps(fp, indent=2, sort_keys=True) + "\n", encoding="utf-8")
EOF
}

verify_stage1_stamp() {
    local stamp_file="$1"
    local current_fp_file="$2"
    local allow_stale="$3"
    python3 - "${stamp_file}" "${current_fp_file}" "${allow_stale}" <<'EOF'
import json
import sys
from pathlib import Path

stamp_path = Path(sys.argv[1])
cur_path = Path(sys.argv[2])
allow_stale = sys.argv[3] == "1"

cur = json.loads(cur_path.read_text(encoding="utf-8"))
errors = []

if not stamp_path.is_file():
    errors.append(f"missing stage1 stamp file: {stamp_path}")
else:
    try:
        stamp = json.loads(stamp_path.read_text(encoding="utf-8"))
    except Exception as exc:
        errors.append(f"invalid stage1 stamp JSON ({exc}): {stamp_path}")
        stamp = None
    if isinstance(stamp, dict):
        check_keys = (
            "base_revs_sha256",
            "rust_patch_sha256",
            "backtrace_patch_sha256",
            "rust_head",
            "backtrace_head",
            "rust_tree_sha256",
            "backtrace_tree_sha256",
            "libc_sha256",
            "sylixos_rust_ld_sha256",
            "bootstrap_toml_sha256",
        )
        for key in check_keys:
            if stamp.get(key) != cur.get(key):
                errors.append(f"{key} mismatch: stage1={stamp.get(key)} current={cur.get(key)}")
        stamped_targets = set(stamp.get("targets") or [])
        wanted_targets = set(cur.get("targets") or [])
        missing_targets = sorted(wanted_targets - stamped_targets)
        if missing_targets:
            errors.append(f"targets not covered by stage1 stamp: {', '.join(missing_targets)}")

if errors:
    prefix = "warning" if allow_stale else "error"
    sys.stderr.write(f"{prefix}: --pack-only stage1 fingerprint check failed:\n")
    for err in errors:
        sys.stderr.write(f"  - {err}\n")
    if allow_stale:
        sys.stderr.write("warning: proceeding due to --allow-stale-stage1\n")
        sys.exit(0)
    sys.stderr.write("hint: rebuild without --pack-only or pass --allow-stale-stage1 to override\n")
    sys.exit(1)
EOF
}

build_native_linker() {
    local host_cargo="$1"
    local host_rustc="$2"

    if [[ ! -f "${LD_SRC_DIR}/Cargo.toml" ]]; then
        echo "error: native linker source not found at ${LD_SRC_DIR}/Cargo.toml" >&2
        exit 1
    fi

    TMP_LD_TARGET="$(mktemp -d)"
    local cargo_home_dir="${CARGO_HOME:-${HOME}/.cargo}"
    local rustup_home_dir="${RUSTUP_HOME:-${HOME}/.rustup}"
    local ld_rustflags=""
    if [[ -n "${HOME:-}" && "${HOME}" != "/" ]]; then
        ld_rustflags="--remap-path-prefix=${HOME}=/build-home"
    fi
    ld_rustflags="${ld_rustflags} --remap-path-prefix=${cargo_home_dir}=/cargo --remap-path-prefix=${rustup_home_dir}=/rustup --remap-path-prefix=${TMP_LD_TARGET}=/build-target --remap-path-prefix=${REPO_ROOT}=/sylixos-src"

    if ! env CARGO_TARGET_DIR="${TMP_LD_TARGET}" RUSTC="${host_rustc}" RUSTFLAGS="${ld_rustflags}" \
        "${host_cargo}" build --release --offline --manifest-path "${LD_SRC_DIR}/Cargo.toml" >/dev/null 2>&1; then
        env CARGO_TARGET_DIR="${TMP_LD_TARGET}" RUSTC="${host_rustc}" RUSTFLAGS="${ld_rustflags}" \
            "${host_cargo}" build --release --manifest-path "${LD_SRC_DIR}/Cargo.toml"
    fi

    local built_ld="${TMP_LD_TARGET}/release/sylixos-rust-ld"
    if [[ ! -x "${built_ld}" ]]; then
        echo "error: failed to build native sylixos-rust-ld at ${built_ld}" >&2
        exit 1
    fi

    if command -v strip >/dev/null 2>&1; then
        chmod u+w "${built_ld}"
        strip --strip-unneeded "${built_ld}"
    fi

    mkdir -p "${LD_BIN_DIR}"
    local ld_tmp="${LD_BIN_DIR}/.sylixos-rust-ld.tmp.$$"
    cp "${built_ld}" "${ld_tmp}"
    chmod 755 "${ld_tmp}"
    mv -f "${ld_tmp}" "${LD_BIN_DIR}/sylixos-rust-ld"
    ln -sfn sylixos-rust-ld "${LD_BIN_DIR}/aarch64-sylixos-rust-ld"
    ln -sfn sylixos-rust-ld "${LD_BIN_DIR}/x86_64-sylixos-rust-ld"

    rm -rf "${TMP_LD_TARGET}"
    TMP_LD_TARGET=""
}

verify_libc_sync() {
    local dst_libc="$1"
    python3 - "${REPO_ROOT}/crates/libc" "${dst_libc}" <<'EOF'
import os
import sys
from pathlib import Path

src = Path(sys.argv[1])
dst = Path(sys.argv[2])

if not src.is_dir():
    sys.stderr.write(f"error: source libc directory missing: {src}\n")
    sys.exit(1)
if not dst.is_dir():
    sys.stderr.write(f"error: dist libc directory missing: {dst}\n")
    sys.exit(1)


def collect(root: Path) -> dict[str, bytes]:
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


src_files = collect(src)
dst_files = collect(dst)
only_src = sorted(set(src_files) - set(dst_files))
only_dst = sorted(set(dst_files) - set(src_files))
diff_files = sorted(k for k in set(src_files) & set(dst_files) if src_files[k] != dst_files[k])

if only_src or only_dst or diff_files:
    sys.stderr.write(f"error: dist libc mismatch: {dst} vs {src}\n")
    if only_src:
        sys.stderr.write(f"  missing ({len(only_src)}): {', '.join(only_src[:20])}\n")
    if only_dst:
        sys.stderr.write(f"  extra ({len(only_dst)}): {', '.join(only_dst[:20])}\n")
    if diff_files:
        sys.stderr.write(f"  changed ({len(diff_files)}): {', '.join(diff_files[:20])}\n")
    sys.exit(1)
EOF
}

stage_rust_src() {
    local target_root="$1"
    local cargo_bin="$2"
    local rustc_bin="$3"

    if [[ ! -d "${RUST_DIR}/library" ]]; then
        echo "error: rust library sources not found at ${RUST_DIR}/library" >&2
        exit 1
    fi
    if [[ ! -f "${REPO_ROOT}/crates/libc/Cargo.toml" ]]; then
        echo "error: patched libc crate not found at ${REPO_ROOT}/crates/libc" >&2
        exit 1
    fi

    local rustlib_dir="${target_root}/lib/rustlib"
    mkdir -p "${rustlib_dir}"
    RUST_SRC_STAGING="${rustlib_dir}/.src.staging.$$"
    RUST_SRC_OLD="${rustlib_dir}/.src.old.$$"
    rm -rf "${RUST_SRC_STAGING}" "${RUST_SRC_OLD}"
    mkdir -p "${RUST_SRC_STAGING}/rust"

    tar -C "${RUST_DIR}" \
        --exclude='.git' \
        --exclude='library/backtrace/crates' \
        --exclude='library/target' \
        --exclude='library/*/target' \
        --exclude='*.pyc' \
        --exclude='*.pyo' \
        --exclude='__pycache__' \
        --exclude='.cargo-ok' \
        -cf - library | tar -C "${RUST_SRC_STAGING}/rust" -xf -

    if [[ -d "${RUST_DIR}/src/llvm-project/libunwind" ]]; then
        tar -C "${RUST_DIR}" \
            --exclude='.git' \
            --exclude='*.pyc' \
            --exclude='*.pyo' \
            --exclude='__pycache__' \
            -cf - src/llvm-project/libunwind | tar -C "${RUST_SRC_STAGING}/rust" -xf -
    fi

    tar -C "${REPO_ROOT}/crates" \
        --exclude='.git' \
        --exclude='libc/target' \
        --exclude='*.pyc' \
        --exclude='*.pyo' \
        --exclude='__pycache__' \
        --exclude='.cargo-ok' \
        -cf - libc | tar -C "${RUST_SRC_STAGING}/rust/library" -xf -

    verify_libc_sync "${RUST_SRC_STAGING}/rust/library/libc"

    python3 - "${RUST_SRC_STAGING}/rust/library/Cargo.toml" <<'EOF'
import re
import sys

path = sys.argv[1]
text = open(path, "r", encoding="utf-8").read()
pattern = re.compile(r"""libc\s*=\s*\{\s*path\s*=\s*['"]\.\./\.\./crates/libc['"]\s*\}""")
new_text, count = pattern.subn("libc = { path = 'libc' }", text)
if count != 1:
    sys.stderr.write(f"error: expected 1 libc path patch in {path}, found {count}\n")
    sys.exit(1)
with open(path, "w", encoding="utf-8") as f:
    f.write(new_text)
EOF

    if [[ "${VENDOR_RUST_SRC}" -eq 1 ]]; then
        local lib_dir="${RUST_SRC_STAGING}/rust/library"
        mkdir -p "${lib_dir}/.cargo"
        (
            cd "${lib_dir}"
            if ! RUSTC_BOOTSTRAP=1 RUSTC="${rustc_bin}" "${cargo_bin}" vendor --locked --offline --versioned-dirs vendor >/dev/null 2>&1; then
                RUSTC_BOOTSTRAP=1 RUSTC="${rustc_bin}" "${cargo_bin}" vendor --locked --versioned-dirs vendor >/dev/null
            fi
        )
        cat > "${lib_dir}/.cargo/config.toml" <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
EOF
        for _mt in "${SYLIXOS_TARGETS[@]}"; do
            RUSTC_BOOTSTRAP=1 RUSTC="${rustc_bin}" "${cargo_bin}" metadata \
                --offline \
                --format-version 1 \
                --manifest-path "${lib_dir}/sysroot/Cargo.toml" \
                --filter-platform "${_mt}" >/dev/null
        done
    fi

    local src_dest="${rustlib_dir}/src"
    if [[ -e "${src_dest}" ]]; then
        mv "${src_dest}" "${RUST_SRC_OLD}"
    fi
    mv "${RUST_SRC_STAGING}" "${src_dest}"
    RUST_SRC_STAGING=""
    rm -rf "${RUST_SRC_OLD}"
    RUST_SRC_OLD=""
}

write_manifest() {
    local target_root="$1"
    local fp_file="$2"
    python3 - "${REPO_ROOT}" "${RUST_DIR}" "${target_root}" "${fp_file}" \
        "${DIST_NAME}" "$(basename "${TARBALL_PATH}")" "${SOURCE_DATE_EPOCH}" \
        "${STRIP_HOST}" "${PACK_ONLY}" "${ALLOW_STALE_STAGE1}" \
        "${INCLUDE_RUST_SRC}" "${VENDOR_RUST_SRC}" "${SYLIXOS_TARGETS[@]}" <<'EOF'
import hashlib
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

repo_root = Path(sys.argv[1])
rust_dir = Path(sys.argv[2])
dist_root = Path(sys.argv[3])
fp_file = Path(sys.argv[4])
dist_name = sys.argv[5]
tarball_name = sys.argv[6]
source_date_epoch = int(sys.argv[7])
strip_host = sys.argv[8] == "1"
pack_only = sys.argv[9] == "1"
allow_stale_stage1 = sys.argv[10] == "1"
rust_src_included = sys.argv[11] == "1"
rust_src_vendored = sys.argv[12] == "1"
targets = sorted(set(sys.argv[13:]))


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1048576), b""):
            h.update(chunk)
    return h.hexdigest()


def run_capture(cmd: list[str], clean_env: bool = False) -> str | None:
    env = {"PATH": "/usr/local/bin:/usr/bin:/bin"} if clean_env else None
    try:
        res = subprocess.run(cmd, env=env, capture_output=True, text=True)
    except OSError:
        return None
    if res.returncode != 0:
        return None
    return res.stdout.strip()


base_revs: dict[str, str] = {}
base_revs_path = repo_root / "patches" / "BASE_REVS.txt"
if base_revs_path.is_file():
    for line in base_revs_path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if s and "=" in s:
            k, v = s.split("=", 1)
            base_revs[k.strip()] = v.strip()

repo_commit = run_capture(["git", "-C", str(repo_root), "rev-parse", "HEAD"])
repo_status = run_capture(["git", "-C", str(repo_root), "status", "--porcelain"])
repo_tag = run_capture(["git", "-C", str(repo_root), "describe", "--tags", "--exact-match"])

os_pretty = None
os_release = Path("/etc/os-release")
if os_release.is_file():
    for line in os_release.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("PRETTY_NAME="):
            os_pretty = line.split("=", 1)[1].strip().strip('"')
            break

glibc_ver = None
ldd_out = run_capture(["ldd", "--version"])
if ldd_out:
    glibc_ver = ldd_out.splitlines()[0].strip()

gxx_ver = None
gxx_out = run_capture(["g++", "--version"])
if gxx_out:
    gxx_ver = gxx_out.splitlines()[0].strip()

ci_llvm = []
cache_dir = rust_dir / "build" / "cache"
if cache_dir.is_dir():
    for p in sorted(cache_dir.glob("llvm-*/*.tar.*")):
        if p.is_file():
            ci_llvm.append(
                {
                    "cache_entry": p.relative_to(cache_dir).as_posix(),
                    "size_bytes": p.stat().st_size,
                    "sha256": sha256_file(p),
                }
            )

artifact_paths: list[Path] = []
for rel in (
    "bin/rustc",
    "bin/rustdoc",
    "bin/cargo",
    "bin/sylixos-rust-ld",
    "share/sylixos/patch-crates-io.toml",
):
    p = dist_root / rel
    if p.is_file() and not p.is_symlink():
        artifact_paths.append(p)

for pat in (
    "lib/librustc_driver-*.so",
    "lib/libLLVM.so.*",
    "lib/rustlib/x86_64-unknown-linux-gnu/lib/libstd-*.so",
):
    for p in sorted(dist_root.glob(pat)):
        if p.is_file() and not p.is_symlink():
            artifact_paths.append(p)

for tgt in targets:
    for pat in (f"lib/rustlib/{tgt}/lib/libstd-*.rlib", f"lib/rustlib/{tgt}/lib/libstd-*.so"):
        for p in sorted(dist_root.glob(pat)):
            if p.is_file() and not p.is_symlink():
                artifact_paths.append(p)

artifacts_sha256: dict[str, str] = {}
for p in sorted(set(artifact_paths)):
    artifacts_sha256[p.relative_to(dist_root).as_posix()] = sha256_file(p)


def ver_tuple(v: str) -> tuple[int, ...]:
    return tuple(int(x) for x in v.split("."))


ver_line_re = re.compile(r"Name:\s+(GLIBC|GLIBCXX|GCC)_([0-9]+(?:\.[0-9]+)*)\s+Flags:\s+(\S+)")
elf_host_abi: dict[str, dict[str, str]] = {}
for rel in sorted(artifacts_sha256):
    if not (rel.startswith("bin/") or rel.startswith("lib/lib") or rel.startswith("lib/rustlib/x86_64-unknown-linux-gnu/lib/")):
        continue
    p = dist_root / rel
    out = run_capture(["readelf", "-V", "-W", str(p)])
    if not out:
        continue
    req: dict[str, str] = {}
    for lib, ver, flags in ver_line_re.findall(out):
        if flags != "none":
            continue
        if lib not in req or ver_tuple(ver) > ver_tuple(req[lib]):
            req[lib] = ver
    if req:
        elf_host_abi[rel] = req

source_fp = json.loads(fp_file.read_text(encoding="utf-8")) if fp_file.is_file() else None

manifest = {
    "schema_version": 1,
    "dist_name": dist_name,
    "tarball_name": tarball_name,
    "source_date_epoch": source_date_epoch,
    "repo": {
        "commit": repo_commit,
        "dirty": bool(repo_status),
        "tag": repo_tag,
    },
    "base_revs": base_revs,
    "targets": targets,
    "build_options": {
        "strip_host": strip_host,
        "pack_only": pack_only,
        "allow_stale_stage1": allow_stale_stage1,
        "rust_src_included": rust_src_included,
        "rust_src_vendored": rust_src_vendored,
    },
    "versions": {
        "rustc": run_capture([str(dist_root / "bin" / "rustc"), "-Vv"], clean_env=True),
        "rustdoc": run_capture([str(dist_root / "bin" / "rustdoc"), "-Vv"], clean_env=True),
        "cargo": run_capture([str(dist_root / "bin" / "cargo"), "-Vv"], clean_env=True),
    },
    "ci_llvm": ci_llvm,
    "host_build_env": {
        "os_pretty_name": os_pretty,
        "uname_machine": platform.machine(),
        "glibc_version": glibc_ver,
        "gxx_version": gxx_ver,
    },
    "source_fingerprints": source_fp,
    "elf_host_abi": elf_host_abi,
    "artifacts_sha256": artifacts_sha256,
}

rendered = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
if re.search(r"/(?:home|Users)/[A-Za-z0-9._-]+", rendered):
    sys.stderr.write("error: generated MANIFEST.json contains a personal host path\n")
    sys.exit(1)

manifest_tmp = dist_root / f".MANIFEST.json.tmp.{os.getpid()}"
manifest_tmp.write_text(rendered, encoding="utf-8")
os.replace(manifest_tmp, dist_root / "MANIFEST.json")
EOF
}

create_reproducible_tarball() {
    mkdir -p "$(dirname "${TARBALL_PATH}")"
    TMP_TARBALL="${TARBALL_PATH}.tmp.$$"
    tar -C "${DIST_ROOT}" \
        --sort=name \
        --owner=0 \
        --group=0 \
        --numeric-owner \
        --mtime="@${SOURCE_DATE_EPOCH}" \
        --mode='go-w' \
        -cf - "${DIST_NAME}" | gzip -n -9 > "${TMP_TARBALL}"
    mv -f "${TMP_TARBALL}" "${TARBALL_PATH}"
    TMP_TARBALL=""
    SHA256_PATH="${TARBALL_PATH}.sha256"
    (
        cd "$(dirname "${TARBALL_PATH}")"
        sha256sum "$(basename "${TARBALL_PATH}")" > "$(basename "${SHA256_PATH}")"
    )
}

if [[ "${RUST_SRC_ONLY}" -eq 1 ]]; then
    if [[ ! -x "${DIST_DIR}/bin/rustc" || ! -x "${DIST_DIR}/bin/cargo" ]]; then
        echo "error: existing dist toolchain not found at ${DIST_DIR}; build toolchain first" >&2
        exit 1
    fi
    if [[ -z "${TARGETS_OVERRIDE}" ]]; then
        SYLIXOS_TARGETS=()
        for _cand in aarch64-unknown-sylixos x86_64-unknown-sylixos; do
            if [[ -d "${DIST_DIR}/lib/rustlib/${_cand}/lib" ]]; then
                SYLIXOS_TARGETS+=("${_cand}")
            fi
        done
        if [[ "${#SYLIXOS_TARGETS[@]}" -eq 0 ]]; then
            SYLIXOS_TARGETS=("aarch64-unknown-sylixos")
        fi
    fi
    stage_rust_src "${DIST_DIR}" "${DIST_DIR}/bin/cargo" "${DIST_DIR}/bin/rustc"
    mkdir -p "${DIST_DIR}/share/sylixos"
    cp "${REPO_ROOT}/crates/patch-crates-io.toml" "${DIST_DIR}/share/sylixos/patch-crates-io.toml"
    chmod 644 "${DIST_DIR}/share/sylixos/patch-crates-io.toml"
    TMP_FINGERPRINT="$(mktemp)"
    compute_source_fingerprint "${TMP_FINGERPRINT}" "${SYLIXOS_TARGETS[@]}"
    write_manifest "${DIST_DIR}" "${TMP_FINGERPRINT}"
    if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
        verify_libc_sync "${DIST_DIR}/lib/rustlib/src/rust/library/libc"
        create_reproducible_tarball
    fi
    msg="Updated rust-src at ${DIST_DIR}/lib/rustlib/src/rust"
    if [[ "${VENDOR_RUST_SRC}" -eq 1 ]]; then
        msg="${msg} (offline vendored)"
    else
        msg="${msg} (no vendor)"
    fi
    if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
        msg="${msg}; tarball=${TARBALL_PATH}"
    fi
    echo "${msg}"
    exit 0
fi

HOST_RUSTC="$(resolve_host_tool RUSTC_BIN rustc)"
HOST_CARGO="$(resolve_host_tool CARGO_BIN cargo)"
verify_host_tool_version "rustc" "${HOST_RUSTC}" "${RUST_TAG}"
verify_host_tool_version "cargo" "${HOST_CARGO}" "${RUST_TAG}"

build_native_linker "${HOST_CARGO}" "${HOST_RUSTC}"
export PATH="${LD_BIN_DIR}:${PATH}"

TMP_FINGERPRINT="$(mktemp)"
compute_source_fingerprint "${TMP_FINGERPRINT}" "${SYLIXOS_TARGETS[@]}"

if [[ "${PACK_ONLY}" -eq 0 ]]; then
    CARGO_HOME_DIR="${CARGO_HOME:-${HOME}/.cargo}"
    RUSTUP_HOME_DIR="${RUSTUP_HOME:-${HOME}/.rustup}"
    XPY_REMAP_FLAGS="--remap-path-prefix=${CARGO_HOME_DIR}=/cargo --remap-path-prefix=${RUSTUP_HOME_DIR}=/rustup --remap-path-prefix=${REPO_ROOT}/crates=/sylixos-crates --remap-path-prefix=${REPO_ROOT}/crates/libc=/rustc/${RUST_REV}/library/libc --remap-path-prefix=${RUST_DIR}/build=/rustc-build"
    if [[ ! -f "${RUST_DIR}/bootstrap.toml" ]] || ! grep -Eq '^[[:space:]]*remap-debuginfo[[:space:]]*=[[:space:]]*true' "${RUST_DIR}/bootstrap.toml"; then
        XPY_REMAP_FLAGS="--remap-path-prefix=${RUST_DIR}=/rustc/${RUST_REV} ${XPY_REMAP_FLAGS}"
    fi
    if [[ -n "${RUSTFLAGS:-}" ]]; then
        XPY_RUSTFLAGS="${RUSTFLAGS} ${XPY_REMAP_FLAGS}"
    else
        XPY_RUSTFLAGS="${XPY_REMAP_FLAGS}"
    fi

    cd "${RUST_DIR}"
    _xpy_targets="x86_64-unknown-linux-gnu"
    for _t in "${SYLIXOS_TARGETS[@]}"; do
        _xpy_targets="${_xpy_targets},${_t}"
    done
    RUSTFLAGS="${XPY_RUSTFLAGS}" python3 x.py build --stage 1 src/tools/rustdoc --target x86_64-unknown-linux-gnu
    RUSTFLAGS="${XPY_RUSTFLAGS}" python3 x.py build --stage 1 library/std library/test library/proc_macro --target "${_xpy_targets}"

    compute_source_fingerprint "${TMP_FINGERPRINT}" "${SYLIXOS_TARGETS[@]}"
    mkdir -p "${STAGE1_DIR}"
    cp "${TMP_FINGERPRINT}" "${STAGE1_STAMP_FILE}.tmp.$$"
    mv -f "${STAGE1_STAMP_FILE}.tmp.$$" "${STAGE1_STAMP_FILE}"
else
    verify_stage1_stamp "${STAGE1_STAMP_FILE}" "${TMP_FINGERPRINT}" "${ALLOW_STALE_STAGE1}"
fi

if [[ ! -x "${STAGE1_DIR}/bin/rustc" ]]; then
    echo "error: stage1 rustc not found at ${STAGE1_DIR}/bin/rustc; run without --pack-only first" >&2
    exit 1
fi

RUSTDOC_SRC="$(locate_stage1_rustdoc || true)"
if [[ -z "${RUSTDOC_SRC}" ]]; then
    echo "error: no stage1 rustdoc matching ${STAGE1_DIR}/lib/librustc_driver-*.so; run without --pack-only first" >&2
    exit 1
fi

mkdir -p "${DIST_ROOT}"

mkdir -p "${STAGING_DIR}/bin" "${STAGING_DIR}/lib" "${STAGING_DIR}/share/sylixos" \
    "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib"
for _t in "${SYLIXOS_TARGETS[@]}"; do
    mkdir -p "${STAGING_DIR}/lib/rustlib/${_t}/lib"
done

cp -L "${STAGE1_DIR}/bin/rustc" "${STAGING_DIR}/bin/rustc"
cp -L "${RUSTDOC_SRC}" "${STAGING_DIR}/bin/rustdoc"
cp -L "${HOST_CARGO}" "${STAGING_DIR}/bin/cargo"
cp -L "${LD_BIN_DIR}/sylixos-rust-ld" "${STAGING_DIR}/bin/sylixos-rust-ld"
chmod 755 "${STAGING_DIR}/bin/rustc" "${STAGING_DIR}/bin/rustdoc" "${STAGING_DIR}/bin/cargo" "${STAGING_DIR}/bin/sylixos-rust-ld"
ln -sfn sylixos-rust-ld "${STAGING_DIR}/bin/aarch64-sylixos-rust-ld"
ln -sfn sylixos-rust-ld "${STAGING_DIR}/bin/x86_64-sylixos-rust-ld"

cp "${REPO_ROOT}/crates/patch-crates-io.toml" "${STAGING_DIR}/share/sylixos/patch-crates-io.toml"
chmod 644 "${STAGING_DIR}/share/sylixos/patch-crates-io.toml"

for f in "${STAGE1_DIR}/lib/"*.so*; do
    [[ -e "$f" ]] || continue
    cp -a "$f" "${STAGING_DIR}/lib/"
done

if [[ -d "${STAGE1_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin" ]]; then
    mkdir -p "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin"
    cp -a "${STAGE1_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin/." "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin/"
fi

for f in "${STAGE1_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib/"*; do
    [[ -e "$f" ]] || continue
    cp -a "$f" "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib/"
done

for host_llvm in "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib/"libLLVM*.so*; do
    [[ -e "${host_llvm}" && ! -L "${host_llvm}" ]] || continue
    base_llvm="$(basename "${host_llvm}")"
    if [[ -f "${STAGING_DIR}/lib/${base_llvm}" ]]; then
        rm -f "${host_llvm}"
        ln -s "../../../${base_llvm}" "${host_llvm}"
    fi
done

for _t in "${SYLIXOS_TARGETS[@]}"; do
    for f in "${STAGE1_DIR}/lib/rustlib/${_t}/lib/"*; do
        [[ -e "$f" ]] || continue
        cp -a "$f" "${STAGING_DIR}/lib/rustlib/${_t}/lib/"
    done
done

for target in x86_64-unknown-linux-gnu "${SYLIXOS_TARGETS[@]}"; do
    tlib="${STAGING_DIR}/lib/rustlib/${target}/lib"
    std_rlib_count=0
    for rlib in "${tlib}"/*.rlib; do
        [[ -e "${rlib}" ]] || continue
        base="${rlib%.rlib}"
        if [[ ! -f "${base}.rmeta" ]]; then
            echo "error: missing matching .rmeta for ${rlib}" >&2
            exit 1
        fi
        if [[ "$(basename "${rlib}")" == libstd-*.rlib ]]; then
            std_rlib_count=$((std_rlib_count + 1))
        fi
    done
    for rmeta in "${tlib}"/*.rmeta; do
        [[ -e "${rmeta}" ]] || continue
        base="${rmeta%.rmeta}"
        if [[ ! -f "${base}.rlib" ]]; then
            echo "error: orphan .rmeta without matching .rlib: ${rmeta}" >&2
            exit 1
        fi
    done
    if [[ "${std_rlib_count}" -ne 1 ]]; then
        echo "error: expected exactly 1 libstd-*.rlib in ${tlib}, found ${std_rlib_count}" >&2
        exit 1
    fi
done

if command -v patchelf >/dev/null 2>&1; then
    patchelf --set-rpath '$ORIGIN/../lib' "${STAGING_DIR}/bin/rustc"
    patchelf --set-rpath '$ORIGIN/../lib' "${STAGING_DIR}/bin/rustdoc"
    for so in "${STAGING_DIR}/lib/"librustc_driver-*.so; do
        [[ -f "${so}" && ! -L "${so}" ]] || continue
        patchelf --set-rpath '$ORIGIN' "${so}"
    done
fi

if [[ "${STRIP_HOST}" -eq 1 ]]; then
    if ! command -v strip >/dev/null 2>&1; then
        echo "error: --strip requested but strip is not installed" >&2
        exit 1
    fi
    strip_targets=(
        "${STAGING_DIR}/bin/rustc"
        "${STAGING_DIR}/bin/rustdoc"
        "${STAGING_DIR}/bin/cargo"
        "${STAGING_DIR}/bin/sylixos-rust-ld"
    )
    for so in \
        "${STAGING_DIR}/lib/"librustc_driver-*.so \
        "${STAGING_DIR}/lib/"libLLVM.so.* \
        "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib/"libstd-*.so; do
        [[ -f "${so}" && ! -L "${so}" ]] || continue
        strip_targets+=("${so}")
    done
    if [[ -d "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin" ]]; then
        while IFS= read -r -d '' binfile; do
            [[ ! -L "${binfile}" ]] || continue
            if file -b "${binfile}" | grep -q "ELF"; then
                strip_targets+=("${binfile}")
            fi
        done < <(find "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin" -type f -print0)
    fi
    declare -A stripped_inodes=()
    for item in "${strip_targets[@]}"; do
        [[ -f "${item}" && ! -L "${item}" ]] || continue
        if ! file -b "${item}" | grep -q "ELF"; then
            continue
        fi
        inode_key="$(stat -c '%d:%i' "${item}")"
        if [[ -n "${stripped_inodes[${inode_key}]:-}" ]]; then
            continue
        fi
        chmod u+w "${item}"
        strip --strip-unneeded "${item}"
        stripped_inodes["${inode_key}"]=1
    done
fi

verify_elf_deps() {
    local target_bin="$1"
    local ldd_out
    ldd_out="$(ldd "${target_bin}")"
    if echo "${ldd_out}" | grep -q "not found"; then
        echo "error: unresolved shared library in ${target_bin}" >&2
        echo "${ldd_out}" >&2
        exit 1
    fi
    if echo "${ldd_out}" | grep -q "rust/build"; then
        echo "error: ${target_bin} still references rust/build" >&2
        echo "${ldd_out}" >&2
        exit 1
    fi
}

verify_elf_deps "${STAGING_DIR}/bin/rustc"
verify_elf_deps "${STAGING_DIR}/bin/rustdoc"
verify_elf_deps "${STAGING_DIR}/bin/cargo"
verify_elf_deps "${STAGING_DIR}/bin/sylixos-rust-ld"
for so in "${STAGING_DIR}/lib/"librustc_driver-*.so; do
    [[ -f "${so}" && ! -L "${so}" ]] || continue
    verify_elf_deps "${so}"
done
for llvm_tool in \
    "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-objcopy" \
    "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"; do
    [[ -x "${llvm_tool}" ]] || continue
    verify_elf_deps "${llvm_tool}"
done

env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/rustc" -V >/dev/null
env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/rustdoc" -V >/dev/null
env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/cargo" -V >/dev/null

if [[ "${INCLUDE_RUST_SRC}" -eq 1 ]]; then
    stage_rust_src "${STAGING_DIR}" "${STAGING_DIR}/bin/cargo" "${STAGING_DIR}/bin/rustc"
fi

write_manifest "${STAGING_DIR}" "${TMP_FINGERPRINT}"

if [[ -e "${DIST_DIR}" ]]; then
    mv "${DIST_DIR}" "${OLD_DIR}"
fi
mv "${STAGING_DIR}" "${DIST_DIR}"
rm -rf "${OLD_DIR}"

if [[ "${NO_LINK}" -eq 0 ]]; then
    if ! command -v rustup >/dev/null 2>&1; then
        echo "error: rustup not found in PATH; re-run with --no-link to skip linking" >&2
        exit 1
    fi
    rustup toolchain link "${TOOLCHAIN_NAME}" "${DIST_DIR}"
fi

if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
    if [[ "${INCLUDE_RUST_SRC}" -eq 1 ]]; then
        verify_libc_sync "${DIST_DIR}/lib/rustlib/src/rust/library/libc"
    fi
    create_reproducible_tarball
fi

msg="Packaged toolchain at ${DIST_DIR}"
if [[ "${NO_LINK}" -eq 0 ]]; then
    msg="${msg} (linked as '${TOOLCHAIN_NAME}')"
fi
if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
    msg="${msg}; tarball=${TARBALL_PATH}"
fi
echo "${msg}"
