#!/usr/bin/env bash
set -euo pipefail

export PYTHONDONTWRITEBYTECODE=1

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
RUST_DIR="${REPO_ROOT}/rust"
DIST_ROOT="${REPO_ROOT}/dist"
DIST_NAME="sylixos-rust-toolchain-aarch64"
DIST_DIR="${DIST_ROOT}/${DIST_NAME}"
STAGE1_DIR="${RUST_DIR}/build/host/stage1"
TARBALL_PATH="${DIST_ROOT}/sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz"

PACK_ONLY=0
RUST_SRC_ONLY=0
INCLUDE_RUST_SRC=1
VENDOR_RUST_SRC=1
NO_LINK=0
MAKE_TARBALL=1
MAKE_TARBALL_EXPLICIT=0
STRIP_HOST="${STRIP_HOST:-0}"
TOOLCHAIN_NAME="sylixos"
TARGETS_OVERRIDE=""

usage() {
    cat <<'EOF'
Usage: SYLIXOS_BASE=<path> build-toolchain.sh [OPTIONS]

Options:
  --pack-only             Reuse existing rust/build/host/stage1 without full x.py rebuild
  --rust-src-only         Refresh lib/rustlib/src/rust inside existing dist toolchain without rebuilding rustc
  --no-rust-src           Skip packaging rust-src into lib/rustlib/src/rust
  --no-rust-src-vendor    Package rust-src without offline cargo vendor directory
  --no-link               Skip rustup toolchain link
  --targets <list>        Comma-separated SylixOS targets (default: aarch64-unknown-sylixos, plus x86_64-unknown-sylixos when SYLIXOS_X86_64_BASE is set)
  --tarball               Generate dist/sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz and .sha256 (default)
  --no-tarball            Skip generating release tarball and sha256
  --tarball-path <path>   Custom output path for release .tar.gz
  --strip                 Strip host ELF binaries with strip --strip-unneeded
  --no-strip              Keep unstripped host ELF binaries (default)
  --toolchain-name <name> Name used for rustup toolchain link (default: sylixos)
  -h, --help              Show this help message

Environment:
  SYLIXOS_BASE            Required path to ARM64 SylixOS Base directory (optional with --rust-src-only)
  SYLIXOS_X86_64_BASE     Optional path to X86_64 SylixOS Base directory (enables x86_64-unknown-sylixos)
  CARGO_BIN               Optional path to host cargo binary (defaults to cargo in PATH)
  SYLIXOS_CC              Optional path to aarch64-sylixos-elf-gcc
  SYLIXOS_X86_64_CC       Optional path to x86_64-sylixos-elf-gcc
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --pack-only)
            PACK_ONLY=1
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

export PATH="${REPO_ROOT}/tools:${PATH}"

resolve_host_cargo() {
    local candidate=""
    if [[ -n "${CARGO_BIN:-}" ]]; then
        candidate="${CARGO_BIN}"
        if [[ ! -x "${candidate}" ]]; then
            echo "error: CARGO_BIN is not executable: ${candidate}" >&2
            exit 1
        fi
    else
        candidate="$(command -v cargo || true)"
        if [[ -z "${candidate}" ]]; then
            echo "error: cargo not found in PATH; set CARGO_BIN or install cargo" >&2
            exit 1
        fi
    fi

    local resolved
    resolved="$(readlink -f "${candidate}" 2>/dev/null || echo "${candidate}")"
    if [[ "$(basename "${resolved}")" == "rustup" ]]; then
        if ! command -v rustup >/dev/null 2>&1; then
            echo "error: ${candidate} is a rustup shim but rustup is not in PATH; set CARGO_BIN to a real cargo binary" >&2
            exit 1
        fi
        local via_rustup=""
        via_rustup="$(rustup which cargo 2>/dev/null || true)"
        if [[ -n "${via_rustup}" && -x "${via_rustup}" && "${via_rustup}" != "${DIST_DIR}/"* ]]; then
            resolved="${via_rustup}"
        else
            local tc
            while read -r tc _; do
                [[ -n "${tc}" && "${tc}" != "${TOOLCHAIN_NAME}" ]] || continue
                via_rustup="$(rustup which --toolchain "${tc}" cargo 2>/dev/null || true)"
                if [[ -n "${via_rustup}" && -x "${via_rustup}" && "${via_rustup}" != "${DIST_DIR}/"* ]]; then
                    resolved="${via_rustup}"
                    break
                fi
            done < <(rustup toolchain list 2>/dev/null || true)
        fi
        if [[ "$(basename "${resolved}")" == "rustup" ]]; then
            echo "error: failed to resolve non-shim host cargo binary; set CARGO_BIN explicitly" >&2
            exit 1
        fi
    fi

    echo "${resolved}"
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
}
trap cleanup EXIT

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

if [[ "${RUST_SRC_ONLY}" -eq 1 ]]; then
    if [[ ! -x "${DIST_DIR}/bin/rustc" || ! -x "${DIST_DIR}/bin/cargo" ]]; then
        echo "error: existing dist toolchain not found at ${DIST_DIR}; build toolchain first" >&2
        exit 1
    fi
    stage_rust_src "${DIST_DIR}" "${DIST_DIR}/bin/cargo" "${DIST_DIR}/bin/rustc"
    if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
        verify_libc_sync "${DIST_DIR}/lib/rustlib/src/rust/library/libc"
        mkdir -p "$(dirname "${TARBALL_PATH}")"
        TMP_TARBALL="${TARBALL_PATH}.tmp.$$"
        tar -C "${DIST_ROOT}" -czf "${TMP_TARBALL}" "${DIST_NAME}"
        mv -f "${TMP_TARBALL}" "${TARBALL_PATH}"
        TMP_TARBALL=""
        SHA256_PATH="${TARBALL_PATH}.sha256"
        (
            cd "$(dirname "${TARBALL_PATH}")"
            sha256sum "$(basename "${TARBALL_PATH}")" > "$(basename "${SHA256_PATH}")"
        )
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

HOST_CARGO="$(resolve_host_cargo)"

if [[ "${PACK_ONLY}" -eq 0 ]]; then
    cd "${RUST_DIR}"
    _xpy_targets="x86_64-unknown-linux-gnu"
    for _t in "${SYLIXOS_TARGETS[@]}"; do
        _xpy_targets="${_xpy_targets},${_t}"
    done
    python3 x.py build --stage 1 src/tools/rustdoc --target x86_64-unknown-linux-gnu
    python3 x.py build --stage 1 library/std library/test library/proc_macro --target "${_xpy_targets}"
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

mkdir -p "${STAGING_DIR}/bin" "${STAGING_DIR}/lib" \
    "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/lib"
for _t in "${SYLIXOS_TARGETS[@]}"; do
    mkdir -p "${STAGING_DIR}/lib/rustlib/${_t}/lib"
done

cp -L "${STAGE1_DIR}/bin/rustc" "${STAGING_DIR}/bin/rustc"
cp -L "${RUSTDOC_SRC}" "${STAGING_DIR}/bin/rustdoc"
cp -L "${HOST_CARGO}" "${STAGING_DIR}/bin/cargo"
chmod 755 "${STAGING_DIR}/bin/rustc" "${STAGING_DIR}/bin/rustdoc" "${STAGING_DIR}/bin/cargo"
if has_target "aarch64-unknown-sylixos"; then
    cp -L "${REPO_ROOT}/tools/aarch64-sylixos-rust-ld" "${STAGING_DIR}/bin/aarch64-sylixos-rust-ld"
    chmod 755 "${STAGING_DIR}/bin/aarch64-sylixos-rust-ld"
fi
if has_target "x86_64-unknown-sylixos"; then
    cp -L "${REPO_ROOT}/tools/x86_64-sylixos-rust-ld" "${STAGING_DIR}/bin/x86_64-sylixos-rust-ld"
    chmod 755 "${STAGING_DIR}/bin/x86_64-sylixos-rust-ld"
fi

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
        [[ -f "${so}" ]] || continue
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
    )
    for so in "${STAGING_DIR}/lib/"librustc_driver-*.so "${STAGING_DIR}/lib/"libLLVM.so.*; do
        [[ -f "${so}" ]] || continue
        strip_targets+=("${so}")
    done
    if [[ -d "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin" ]]; then
        while IFS= read -r -d '' binfile; do
            if file -b "${binfile}" | grep -q "ELF"; then
                strip_targets+=("${binfile}")
            fi
        done < <(find "${STAGING_DIR}/lib/rustlib/x86_64-unknown-linux-gnu/bin" -type f -print0)
    fi
    for item in "${strip_targets[@]}"; do
        chmod u+w "${item}"
        strip --strip-unneeded "${item}"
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
for so in "${STAGING_DIR}/lib/"librustc_driver-*.so; do
    [[ -f "${so}" ]] || continue
    verify_elf_deps "${so}"
done

env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/rustc" -V >/dev/null
env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/rustdoc" -V >/dev/null
env -i PATH="/usr/local/bin:/usr/bin:/bin" "${STAGING_DIR}/bin/cargo" -V >/dev/null

if [[ "${INCLUDE_RUST_SRC}" -eq 1 ]]; then
    stage_rust_src "${STAGING_DIR}" "${STAGING_DIR}/bin/cargo" "${STAGING_DIR}/bin/rustc"
fi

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
    mkdir -p "$(dirname "${TARBALL_PATH}")"
    TMP_TARBALL="${TARBALL_PATH}.tmp.$$"
    tar -C "${DIST_ROOT}" -czf "${TMP_TARBALL}" "${DIST_NAME}"
    mv -f "${TMP_TARBALL}" "${TARBALL_PATH}"
    TMP_TARBALL=""
    SHA256_PATH="${TARBALL_PATH}.sha256"
    (
        cd "$(dirname "${TARBALL_PATH}")"
        sha256sum "$(basename "${TARBALL_PATH}")" > "$(basename "${SHA256_PATH}")"
    )
fi

msg="Packaged toolchain at ${DIST_DIR}"
if [[ "${NO_LINK}" -eq 0 ]]; then
    msg="${msg} (linked as '${TOOLCHAIN_NAME}')"
fi
if [[ "${MAKE_TARBALL}" -eq 1 ]]; then
    msg="${msg}; tarball=${TARBALL_PATH}"
fi
echo "${msg}"
