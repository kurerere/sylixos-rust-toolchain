#!/usr/bin/env bash
set -euo pipefail

export PYTHONDONTWRITEBYTECODE=1

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
PATCH_DIR="${REPO_ROOT}/patches"
BASE_REVS_FILE="${PATCH_DIR}/BASE_REVS.txt"
RUST_DIR="${REPO_ROOT}/rust"
BT_DIR="${RUST_DIR}/library/backtrace"

VERIFY=1
UPDATE_REVS=0

usage() {
    cat <<'EOF'
Usage: export-patches.sh [OPTIONS]

Options:
  --no-verify      Skip clean archive + git apply byte-for-byte verification
  --update-revs    Update rust_rev and backtrace_rev in patches/BASE_REVS.txt to current HEAD
  -h, --help       Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --no-verify)
            VERIFY=0
            shift
            ;;
        --update-revs)
            UPDATE_REVS=1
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

read_rev() {
    local key="$1"
    awk -F= -v k="${key}" '$1 == k { print $2; exit }' "${BASE_REVS_FILE}" | tr -d '[:space:]'
}

write_updated_revs() {
    local src_file="$1"
    local dst_file="$2"
    local new_rust_rev="$3"
    local new_bt_rev="$4"
    python3 - "${src_file}" "${dst_file}" "${new_rust_rev}" "${new_bt_rev}" <<'EOF'
import sys

src_path, dst_path, rust_rev, bt_rev = sys.argv[1:5]
updates = {"rust_rev": rust_rev, "backtrace_rev": bt_rev}
lines = open(src_path, "r", encoding="utf-8").read().splitlines()
out = []
seen = set()
for line in lines:
    matched = False
    for key, val in updates.items():
        if line.startswith(key + "="):
            out.append(f"{key}={val}")
            seen.add(key)
            matched = True
            break
    if not matched:
        out.append(line)
for key, val in updates.items():
    if key not in seen:
        out.append(f"{key}={val}")
with open(dst_path, "w", encoding="utf-8") as f:
    f.write("\n".join(out) + "\n")
EOF
}

for dir in "${RUST_DIR}" "${BT_DIR}"; do
    if [[ ! -d "${dir}" ]] || ! git -C "${dir}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        echo "error: not a git repository: ${dir}" >&2
        exit 1
    fi
done

if [[ ! -f "${BASE_REVS_FILE}" ]]; then
    echo "error: missing ${BASE_REVS_FILE}" >&2
    exit 1
fi

RUST_HEAD="$(git -C "${RUST_DIR}" rev-parse HEAD)"
BT_HEAD="$(git -C "${BT_DIR}" rev-parse HEAD)"
EXPECTED_RUST_REV="$(read_rev rust_rev)"
EXPECTED_BT_REV="$(read_rev backtrace_rev)"

if [[ "${UPDATE_REVS}" -eq 0 ]]; then
    if [[ "${RUST_HEAD}" != "${EXPECTED_RUST_REV}" ]]; then
        echo "error: rust HEAD (${RUST_HEAD}) != BASE_REVS rust_rev (${EXPECTED_RUST_REV}); pass --update-revs to update" >&2
        exit 1
    fi
    if [[ "${BT_HEAD}" != "${EXPECTED_BT_REV}" ]]; then
        echo "error: backtrace HEAD (${BT_HEAD}) != BASE_REVS backtrace_rev (${EXPECTED_BT_REV}); pass --update-revs to update" >&2
        exit 1
    fi
fi

TMP_DIR="$(mktemp -d)"
COMMIT_TMPS=()

cleanup() {
    local f
    for f in "${COMMIT_TMPS[@]:-}"; do
        if [[ -n "${f}" && -e "${f}" ]]; then
            rm -f "${f}"
        fi
    done
    rm -rf "${TMP_DIR}"
}
trap cleanup EXIT

STAGED_BASE_REVS="${TMP_DIR}/BASE_REVS.txt"
if [[ "${UPDATE_REVS}" -eq 1 ]]; then
    write_updated_revs "${BASE_REVS_FILE}" "${STAGED_BASE_REVS}" "${RUST_HEAD}" "${BT_HEAD}"
fi

stage_and_verify_patch() {
    local name="$1"
    local repo_dir="$2"
    local staged_patch="$3"
    local exclude_submodule="$4"

    local git_dir
    git_dir="$(git -C "${repo_dir}" rev-parse --absolute-git-dir)"
    local tmp_index="${TMP_DIR}/${name}.index"
    local tmp_obj_dir="${TMP_DIR}/${name}.objects"
    mkdir -p "${tmp_obj_dir}"

    GIT_INDEX_FILE="${tmp_index}" \
        GIT_OBJECT_DIRECTORY="${tmp_obj_dir}" \
        GIT_ALTERNATE_OBJECT_DIRECTORIES="${git_dir}/objects" \
        git -C "${repo_dir}" read-tree HEAD

    local file_list="${TMP_DIR}/${name}.files"
    : > "${file_list}"
    if [[ -n "${exclude_submodule}" ]]; then
        git -C "${repo_dir}" diff --name-only -z HEAD -- ":!${exclude_submodule}" >> "${file_list}"
        git -C "${repo_dir}" ls-files --others --exclude-standard -z -- ":!${exclude_submodule}" >> "${file_list}"
    else
        git -C "${repo_dir}" diff --name-only -z HEAD >> "${file_list}"
        git -C "${repo_dir}" ls-files --others --exclude-standard -z >> "${file_list}"
    fi

    if [[ -s "${file_list}" ]]; then
        local uniq_list="${TMP_DIR}/${name}.files.uniq"
        python3 - "${file_list}" "${uniq_list}" "${exclude_submodule}" <<'EOF'
import sys

src, dst, excl = sys.argv[1], sys.argv[2], sys.argv[3]
data = open(src, "rb").read()
items = []
seen = set()
excl_bytes = excl.encode("utf-8")
excl_prefix = (excl + "/").encode("utf-8")
for raw in data.split(b"\0"):
    if not raw:
        continue
    if excl and (raw == excl_bytes or raw.startswith(excl_prefix)):
        continue
    if raw not in seen:
        seen.add(raw)
        items.append(raw)
with open(dst, "wb") as f:
    for item in items:
        f.write(item + b"\0")
EOF
        if [[ -s "${uniq_list}" ]]; then
            GIT_INDEX_FILE="${tmp_index}" \
                GIT_OBJECT_DIRECTORY="${tmp_obj_dir}" \
                GIT_ALTERNATE_OBJECT_DIRECTORIES="${git_dir}/objects" \
                git -C "${repo_dir}" add -A --pathspec-from-file="${uniq_list}" --pathspec-file-nul
        fi
    fi

    if [[ -n "${exclude_submodule}" ]]; then
        GIT_INDEX_FILE="${tmp_index}" \
            GIT_OBJECT_DIRECTORY="${tmp_obj_dir}" \
            GIT_ALTERNATE_OBJECT_DIRECTORIES="${git_dir}/objects" \
            git -C "${repo_dir}" diff --cached --binary HEAD -- ":!${exclude_submodule}" > "${staged_patch}"
    else
        GIT_INDEX_FILE="${tmp_index}" \
            GIT_OBJECT_DIRECTORY="${tmp_obj_dir}" \
            GIT_ALTERNATE_OBJECT_DIRECTORIES="${git_dir}/objects" \
            git -C "${repo_dir}" diff --cached --binary HEAD > "${staged_patch}"
    fi

    if grep -q '^Subproject commit ' "${staged_patch}"; then
        echo "error: ${name} patch contains forbidden Subproject commit entry" >&2
        exit 1
    fi

    if [[ ! -s "${staged_patch}" ]]; then
        echo "error: ${name} patch is empty" >&2
        exit 1
    fi

    if [[ "${VERIFY}" -eq 1 ]]; then
        local check_dir="${TMP_DIR}/verify-${name}"
        mkdir -p "${check_dir}"
        local changed_paths="${TMP_DIR}/${name}.changed"
        git -C "${repo_dir}" apply --numstat -z "${staged_patch}" | python3 -c '
import sys

data = sys.stdin.buffer.read()
out = []
parts = data.split(b"\0")
idx = 0
while idx < len(parts):
    rec = parts[idx]
    if not rec:
        idx += 1
        continue
    fields = rec.split(b"\t", 2)
    if len(fields) == 3 and fields[2]:
        out.append(fields[2])
        idx += 1
    else:
        idx += 2
        if idx < len(parts) and parts[idx]:
            out.append(parts[idx])
        idx += 1
sys.stdout.buffer.write(b"\0".join(out) + (b"\0" if out else b""))
' > "${changed_paths}"

        local base_paths="${TMP_DIR}/${name}.basepaths"
        python3 - "${repo_dir}" "${changed_paths}" "${base_paths}" <<'EOF'
import subprocess
import sys

repo, src, dst = sys.argv[1], sys.argv[2], sys.argv[3]
r = subprocess.run(["git", "-C", repo, "ls-tree", "-r", "--name-only", "-z", "HEAD"], capture_output=True, check=True)
tracked = set(x for x in r.stdout.split(b"\0") if x)
wanted = [x for x in open(src, "rb").read().split(b"\0") if x and x in tracked]
with open(dst, "wb") as f:
    for item in wanted:
        f.write(item + b"\0")
EOF

        git -C "${check_dir}" init -q
        if [[ -s "${base_paths}" ]]; then
            xargs -0 git -C "${repo_dir}" archive HEAD -- < "${base_paths}" | tar -x -C "${check_dir}"
        fi

        git -C "${check_dir}" apply --check "${staged_patch}"
        git -C "${check_dir}" apply "${staged_patch}"

        python3 - "${repo_dir}" "${check_dir}" "${changed_paths}" <<'EOF'
import os
import sys

repo, check_dir, changed_file = sys.argv[1], sys.argv[2], sys.argv[3]
paths = [x.decode("utf-8") for x in open(changed_file, "rb").read().split(b"\0") if x]
for rel in paths:
    src = os.path.join(repo, rel)
    dst = os.path.join(check_dir, rel)
    src_exists = os.path.lexists(src)
    dst_exists = os.path.lexists(dst)
    if src_exists != dst_exists:
        sys.stderr.write(f"error: existence mismatch for {rel}: repo={src_exists} patch={dst_exists}\n")
        sys.exit(1)
    if src_exists:
        src_is_link = os.path.islink(src)
        dst_is_link = os.path.islink(dst)
        if src_is_link != dst_is_link:
            sys.stderr.write(f"error: file type mismatch for {rel}\n")
            sys.exit(1)
        if src_is_link:
            if os.readlink(src) != os.readlink(dst):
                sys.stderr.write(f"error: symlink mismatch for {rel}\n")
                sys.exit(1)
        elif open(src, "rb").read() != open(dst, "rb").read():
            sys.stderr.write(f"error: content mismatch for {rel}\n")
            sys.exit(1)
print(f"verified: {len(paths)} file(s) match byte-for-byte")
EOF
    fi
}

STAGED_RUST_PATCH="${TMP_DIR}/rust.patch"
STAGED_BT_PATCH="${TMP_DIR}/backtrace.patch"

stage_and_verify_patch "rust" "${RUST_DIR}" "${STAGED_RUST_PATCH}" "library/backtrace"
stage_and_verify_patch "backtrace" "${BT_DIR}" "${STAGED_BT_PATCH}" ""

RUST_COMMIT_TMP="${PATCH_DIR}/.rust.patch.tmp.$$"
BT_COMMIT_TMP="${PATCH_DIR}/.backtrace.patch.tmp.$$"
COMMIT_TMPS+=("${RUST_COMMIT_TMP}" "${BT_COMMIT_TMP}")
cp "${STAGED_RUST_PATCH}" "${RUST_COMMIT_TMP}"
cp "${STAGED_BT_PATCH}" "${BT_COMMIT_TMP}"

REVS_COMMIT_TMP=""
if [[ "${UPDATE_REVS}" -eq 1 ]]; then
    REVS_COMMIT_TMP="${PATCH_DIR}/.BASE_REVS.txt.tmp.$$"
    COMMIT_TMPS+=("${REVS_COMMIT_TMP}")
    cp "${STAGED_BASE_REVS}" "${REVS_COMMIT_TMP}"
fi

mv -f "${RUST_COMMIT_TMP}" "${PATCH_DIR}/rust.patch"
mv -f "${BT_COMMIT_TMP}" "${PATCH_DIR}/backtrace.patch"
if [[ -n "${REVS_COMMIT_TMP}" ]]; then
    mv -f "${REVS_COMMIT_TMP}" "${BASE_REVS_FILE}"
fi
COMMIT_TMPS=()

echo "exported: ${PATCH_DIR}/rust.patch ($(wc -c < "${PATCH_DIR}/rust.patch") bytes)"
echo "exported: ${PATCH_DIR}/backtrace.patch ($(wc -c < "${PATCH_DIR}/backtrace.patch") bytes)"
if [[ "${UPDATE_REVS}" -eq 1 ]]; then
    echo "updated: ${BASE_REVS_FILE}"
fi
echo "export patches DONE"
