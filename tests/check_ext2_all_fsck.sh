#!/bin/sh
# Run every preserved strict offline gate, not just the current fixture.
# No mounts, repairs, or privileges. Missing tooling is BLOCKED, never PASS.
set -eu
export LC_ALL=C
cd "$(dirname "$0")"
if ! command -v e2fsck >/dev/null; then
    echo 'BLOCKED: e2fsck not installed (install e2fsprogs in Linux/WSL)' >&2
    exit 2
fi
pass=0; fail=0
for check in check_ext2_fsck.sh check_ext2_indirect_fsck.sh check_ext2_groups_fsck.sh check_ext2_nested_fsck.sh check_ext2_nvme_indirect_fsck.sh check_ext2_nvme_groups_fsck.sh check_ext2_nvme_nested_fsck.sh check_ext2_nvme_bulk_fsck.sh check_ext2_nvme_sparse_fsck.sh check_ext2_nvme_double_fsck.sh; do
    printf '\n=== %s ===\n' "$check"
    if sh "$check"; then pass=$((pass+1)); else fail=$((fail+1)); fi
done
printf '\nEXT2_OFFLINE_GATES PASS=%s FAIL=%s TOTAL=10\n' "$pass" "$fail"
[ "$pass" -eq 10 ] && [ "$fail" -eq 0 ]
