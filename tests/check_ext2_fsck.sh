#!/bin/sh
# Independent full offline checker. No repairs, no privileged access.
set -eu
cd "$(dirname "$0")"
command -v e2fsck >/dev/null || { echo 'BLOCKED: e2fsck not installed' >&2; exit 2; }
img=ext2-external.img
before=$(sha256sum "$img")
status=0
e2fsck -fn "$img" || status=$?
after=$(sha256sum "$img")
[ "$before" = "$after" ] || { echo 'FAIL: fixture modified' >&2; exit 1; }
[ "$status" -eq 0 ] || exit "$status"
printf 'PASS: offline e2fsck read-only, unchanged %s\n' "$after"
