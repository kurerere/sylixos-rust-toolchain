#!/usr/bin/env bash
set -euo pipefail

export PYTHONDONTWRITEBYTECODE=1

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
PATCH_DIR="${REPO_ROOT}/patches"
BASE_REVS_FILE="${PATCH_DIR}/BASE_REVS.txt"

CHECK_ONLY=0
WRITE_BOOTSTRAP=0
FETCH=0
FORCE=0
DEST_DIR="${REPO_ROOT}/rust"
RUST_URL_OVERRIDE=""
BACKTRACE_URL_OVERRIDE=""

usage() {
    cat <<'EOF'
Usage: setup-source.sh [OPTIONS]

Options:
  --fetch                  Fetch rust and backtrace repos at BASE_REVS commits when missing
  --dest <dir>             Destination directory for rust source (default: <repo>/rust)
  --rust-url <url>         Override rust_repo URL from BASE_REVS.txt
  --backtrace-url <url>    Override backtrace_repo URL from BASE_REVS.txt
  --force                  Remove and re-fetch existing --dest directory when used with --fetch
  --check-only             Verify patch metadata and local repo state without writing files
  --write-bootstrap        Rewrite <dest>/bootstrap.toml even if it already exists
  -h, --help               Show this help message

Environment:
  RUSTC_BIN                Optional path to host rustc binary (defaults to matching rust_tag or rustc in PATH)
  CARGO_BIN                Optional path to host cargo binary (defaults to matching rust_tag or cargo in PATH)
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --fetch)
            FETCH=1
            shift
            ;;
        --force)
            FORCE=1
            shift
            ;;
        --dest)
            if [[ $# -lt 2 ]]; then
                echo "error: --dest requires a directory argument" >&2
                exit 1
            fi
            DEST_DIR="$2"
            shift 2
            ;;
        --rust-url)
            if [[ $# -lt 2 ]]; then
                echo "error: --rust-url requires a URL argument" >&2
                exit 1
            fi
            RUST_URL_OVERRIDE="$2"
            shift 2
            ;;
        --backtrace-url)
            if [[ $# -lt 2 ]]; then
                echo "error: --backtrace-url requires a URL argument" >&2
                exit 1
            fi
            BACKTRACE_URL_OVERRIDE="$2"
            shift 2
            ;;
        --check-only)
            CHECK_ONLY=1
            shift
            ;;
        --write-bootstrap)
            WRITE_BOOTSTRAP=1
            shift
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

if [[ ! -f "${REPO_ROOT}/crates/libc/Cargo.toml" ]]; then
    echo "error: missing crates/libc/Cargo.toml" >&2
    exit 1
fi

if [[ ! -f "${BASE_REVS_FILE}" ]]; then
    echo "error: missing ${BASE_REVS_FILE}" >&2
    exit 1
fi

read_rev() {
    local key="$1"
    local val
    val="$(awk -F= -v k="${key}" '$1 == k { print $2; exit }' "${BASE_REVS_FILE}" | tr -d '[:space:]')"
    if [[ -z "${val}" ]]; then
        echo "error: missing key '${key}' in ${BASE_REVS_FILE}" >&2
        exit 1
    fi
    echo "${val}"
}

RUST_REPO="$(read_rev rust_repo)"
RUST_TAG="$(read_rev rust_tag)"
RUST_REV="$(read_rev rust_rev)"
BACKTRACE_REPO="$(read_rev backtrace_repo)"
BACKTRACE_REV="$(read_rev backtrace_rev)"

if [[ -n "${RUST_URL_OVERRIDE}" ]]; then
    RUST_REPO="${RUST_URL_OVERRIDE}"
fi
if [[ -n "${BACKTRACE_URL_OVERRIDE}" ]]; then
    BACKTRACE_REPO="${BACKTRACE_URL_OVERRIDE}"
fi

RUST_PATCH="${PATCH_DIR}/rust.patch"
BACKTRACE_PATCH="${PATCH_DIR}/backtrace.patch"

for patch_file in "${RUST_PATCH}" "${BACKTRACE_PATCH}"; do
    if [[ ! -s "${patch_file}" ]]; then
        echo "error: missing or empty patch file: ${patch_file}" >&2
        exit 1
    fi
done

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
            if [[ -n "${by_tag}" && -x "${by_tag}" && "${by_tag}" != "${REPO_ROOT}/dist/"* ]]; then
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
        if [[ -n "${via_rustup}" && -x "${via_rustup}" && "${via_rustup}" != "${REPO_ROOT}/dist/"* ]]; then
            resolved="${via_rustup}"
        else
            echo "error: failed to resolve non-shim host ${tool_name}; set ${env_name}" >&2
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

fetch_repo_exact() {
    local name="$1"
    local target_dir="$2"
    local url="$3"
    local expected_rev="$4"

    mkdir -p "${target_dir}"
    git -C "${target_dir}" init -q

    if ! git -C "${target_dir}" fetch -q --depth 1 "${url}" "${expected_rev}" 2>/dev/null; then
        git -C "${target_dir}" fetch -q --depth 1 "${url}" HEAD
    fi

    local fetched_rev
    fetched_rev="$(git -C "${target_dir}" rev-parse FETCH_HEAD)"
    if [[ "${fetched_rev}" != "${expected_rev}" ]]; then
        echo "error: ${name} fetched rev mismatch: expected ${expected_rev}, got ${fetched_rev}" >&2
        exit 1
    fi

    git -C "${target_dir}" checkout -q --detach FETCH_HEAD
    echo "fetched: ${name} (${fetched_rev}) -> ${target_dir}"
}

ensure_fetched() {
    if [[ "${FETCH}" -ne 1 || "${CHECK_ONLY}" -eq 1 ]]; then
        return 0
    fi

    if [[ -e "${DEST_DIR}" && "${FORCE}" -eq 1 ]]; then
        rm -rf "${DEST_DIR}"
    fi

    if [[ ! -d "${DEST_DIR}" ]]; then
        fetch_repo_exact "rust" "${DEST_DIR}" "${RUST_REPO}" "${RUST_REV}"
    elif git -C "${DEST_DIR}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        echo "ok: rust repository already exists at ${DEST_DIR}"
    elif [[ -n "$(ls -A "${DEST_DIR}" 2>/dev/null || true)" ]]; then
        echo "error: ${DEST_DIR} exists and is not a git repository; pass --force to replace" >&2
        exit 1
    else
        fetch_repo_exact "rust" "${DEST_DIR}" "${RUST_REPO}" "${RUST_REV}"
    fi

    local bt_dir="${DEST_DIR}/library/backtrace"
    if [[ "${FORCE}" -eq 1 && -e "${bt_dir}" ]]; then
        rm -rf "${bt_dir}"
    fi

    if [[ ! -d "${bt_dir}" ]] || ! git -C "${bt_dir}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        if [[ -d "${bt_dir}" && -n "$(ls -A "${bt_dir}" 2>/dev/null || true)" ]]; then
            rm -rf "${bt_dir}"
        fi
        fetch_repo_exact "backtrace" "${bt_dir}" "${BACKTRACE_REPO}" "${BACKTRACE_REV}"
    elif [[ "$(git -C "${bt_dir}" rev-parse --show-toplevel)" != "$(cd "${bt_dir}" && pwd -P)" ]]; then
        rm -rf "${bt_dir}"
        fetch_repo_exact "backtrace" "${bt_dir}" "${BACKTRACE_REPO}" "${BACKTRACE_REV}"
    else
        echo "ok: backtrace repository already exists at ${bt_dir}"
    fi
}

check_and_apply_repo() {
    local name="$1"
    local repo_dir="$2"
    local expected_rev="$3"
    local patch_file="$4"

    if [[ ! -d "${repo_dir}" ]]; then
        if [[ "${CHECK_ONLY}" -eq 1 ]]; then
            echo "skip: ${name} directory not present (${repo_dir})"
            return 0
        fi
        echo "error: missing repository directory: ${repo_dir}" >&2
        exit 1
    fi

    if ! git -C "${repo_dir}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        echo "error: not a git repository: ${repo_dir}" >&2
        exit 1
    fi

    local actual_rev
    actual_rev="$(git -C "${repo_dir}" rev-parse HEAD)"
    if [[ "${actual_rev}" != "${expected_rev}" ]]; then
        echo "error: ${name} HEAD mismatch: expected ${expected_rev}, got ${actual_rev}" >&2
        exit 1
    fi

    if git -C "${repo_dir}" apply --reverse --check "${patch_file}" >/dev/null 2>&1; then
        echo "ok: ${name} already has ${patch_file##*/} applied (${actual_rev})"
        return 0
    fi

    if git -C "${repo_dir}" apply --check "${patch_file}" >/dev/null 2>&1; then
        if [[ "${CHECK_ONLY}" -eq 1 ]]; then
            echo "ok: ${name} matches ${actual_rev} and ${patch_file##*/} applies cleanly"
            return 0
        fi
        git -C "${repo_dir}" apply "${patch_file}"
        echo "applied: ${patch_file##*/} -> ${repo_dir}"
        return 0
    fi

    echo "error: ${patch_file##*/} neither applies cleanly nor matches applied state in ${repo_dir}" >&2
    exit 1
}

ensure_fetched
check_and_apply_repo "rust" "${DEST_DIR}" "${RUST_REV}" "${RUST_PATCH}"
check_and_apply_repo "backtrace" "${DEST_DIR}/library/backtrace" "${BACKTRACE_REV}" "${BACKTRACE_PATCH}"

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
    echo "source setup check PASSED"
    exit 0
fi

DEST_DIR_ABS="$(cd "${DEST_DIR}" && pwd -P)"
LD_BIN_DIR="${DEST_DIR_ABS}/build/sylixos-ld-bin"
BOOTSTRAP_FILE="${DEST_DIR_ABS}/bootstrap.toml"

if [[ ! -f "${BOOTSTRAP_FILE}" || "${WRITE_BOOTSTRAP}" -eq 1 ]]; then
    HOST_RUSTC="$(resolve_host_tool RUSTC_BIN rustc)"
    HOST_CARGO="$(resolve_host_tool CARGO_BIN cargo)"
    verify_host_tool_version "rustc" "${HOST_RUSTC}" "${RUST_TAG}"
    verify_host_tool_version "cargo" "${HOST_CARGO}" "${RUST_TAG}"

    BOOTSTRAP_TMP="${BOOTSTRAP_FILE}.tmp.$$"
    cat > "${BOOTSTRAP_TMP}" <<EOF
change-id = "ignore"

[llvm]
download-ci-llvm = "if-unchanged"
static-libstdcpp = true

[build]
rustc = "${HOST_RUSTC}"
cargo = "${HOST_CARGO}"
local-rebuild = true
submodules = false
optimized-compiler-builtins = false
description = "sylixos"
host = ["x86_64-unknown-linux-gnu"]
target = ["x86_64-unknown-linux-gnu", "aarch64-unknown-sylixos"]

[rust]
channel = "nightly"
deny-warnings = false
remap-debuginfo = true

[target.aarch64-unknown-sylixos]
cc = "aarch64-sylixos-elf-gcc"
cxx = "aarch64-sylixos-elf-g++"
ar = "aarch64-sylixos-elf-ar"
ranlib = "aarch64-sylixos-elf-ranlib"
linker = "${LD_BIN_DIR}/aarch64-sylixos-rust-ld"
rpath = false

[target.x86_64-unknown-sylixos]
cc = "x86_64-sylixos-elf-gcc"
cxx = "x86_64-sylixos-elf-g++"
ar = "x86_64-sylixos-elf-ar"
ranlib = "x86_64-sylixos-elf-ranlib"
linker = "${LD_BIN_DIR}/x86_64-sylixos-rust-ld"
rpath = false
EOF
    mv -f "${BOOTSTRAP_TMP}" "${BOOTSTRAP_FILE}"
    echo "wrote: ${BOOTSTRAP_FILE}"
fi

echo "source setup DONE"
