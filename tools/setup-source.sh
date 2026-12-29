#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
PATCH_DIR="${REPO_ROOT}/patches"
BASE_REVS_FILE="${PATCH_DIR}/BASE_REVS.txt"

CHECK_ONLY=0
WRITE_BOOTSTRAP=0

usage() {
    cat <<'EOF'
Usage: setup-source.sh [OPTIONS]

Options:
  --check-only        Verify patch metadata and local repo revisions/patch state without writing files
  --write-bootstrap   Rewrite rust/bootstrap.toml even if it already exists
  -h, --help          Show this help message

Environment:
  RUSTC_BIN           Optional path to host rustc binary (defaults to rustc in PATH)
  CARGO_BIN           Optional path to host cargo binary (defaults to cargo in PATH)
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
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

LIBC_REV="$(read_rev libc_rev)"
RUST_REV="$(read_rev rust_rev)"
BACKTRACE_REV="$(read_rev backtrace_rev)"

LIBC_PATCH="${PATCH_DIR}/libc.patch"
RUST_PATCH="${PATCH_DIR}/rust.patch"
BACKTRACE_PATCH="${PATCH_DIR}/backtrace.patch"

for patch_file in "${LIBC_PATCH}" "${RUST_PATCH}" "${BACKTRACE_PATCH}"; do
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
        if [[ -n "${via_rustup}" && -x "${via_rustup}" ]]; then
            resolved="${via_rustup}"
        else
            echo "error: failed to resolve non-shim host ${tool_name}; set ${env_name}" >&2
            exit 1
        fi
    fi

    echo "${resolved}"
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

check_and_apply_repo "libc" "${REPO_ROOT}/libc" "${LIBC_REV}" "${LIBC_PATCH}"
check_and_apply_repo "rust" "${REPO_ROOT}/rust" "${RUST_REV}" "${RUST_PATCH}"
check_and_apply_repo "backtrace" "${REPO_ROOT}/rust/library/backtrace" "${BACKTRACE_REV}" "${BACKTRACE_PATCH}"

if [[ "${CHECK_ONLY}" -eq 1 ]]; then
    echo "source setup check PASSED"
    exit 0
fi

BOOTSTRAP_FILE="${REPO_ROOT}/rust/bootstrap.toml"
if [[ ! -f "${BOOTSTRAP_FILE}" || "${WRITE_BOOTSTRAP}" -eq 1 ]]; then
    HOST_RUSTC="$(resolve_host_tool RUSTC_BIN rustc)"
    HOST_CARGO="$(resolve_host_tool CARGO_BIN cargo)"
    cat > "${BOOTSTRAP_FILE}" <<EOF
change-id = "ignore"

[llvm]
download-ci-llvm = "if-unchanged"

[build]
rustc = "${HOST_RUSTC}"
cargo = "${HOST_CARGO}"
local-rebuild = true
submodules = false
optimized-compiler-builtins = false
host = ["x86_64-unknown-linux-gnu"]
target = ["x86_64-unknown-linux-gnu", "aarch64-unknown-sylixos"]

[rust]
channel = "nightly"
deny-warnings = false

[target.aarch64-unknown-sylixos]
cc = "aarch64-sylixos-elf-gcc"
cxx = "aarch64-sylixos-elf-g++"
ar = "aarch64-sylixos-elf-ar"
ranlib = "aarch64-sylixos-elf-ranlib"
linker = "aarch64-sylixos-rust-ld"
EOF
    echo "wrote: ${BOOTSTRAP_FILE}"
fi

echo "source setup DONE"
