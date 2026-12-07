#!/bin/sh
# Independent full offline checker. No repairs, no privileged access.
set -eu
export LC_ALL=C
cd "$(dirname "$0")"
command -v e2fsck >/dev/null || { echo 'BLOCKED: e2fsck not installed' >&2; exit 2; }
img=../fixtures/ext2-indirect.img
before=$(sha256sum "$img")
log=$(mktemp)
trap 'rm -f "$log"' EXIT HUP INT TERM
status=0
e2fsck -fn "$img" >"$log" 2>&1 || status=$?
cat "$log"
after=$(sha256sum "$img")
[ "$before" = "$after" ] || { echo 'FAIL: fixture modified' >&2; exit 1; }
[ "$status" -eq 0 ] || exit "$status"
# e2fsck can return 0 after a declined correction. Accept only the normal
# version header, all five check passes and one standard image summary.
if ! awk '
/^e2fsck [0-9]/ { if (++header!=1) bad=1; next }
/^Pass [1-5]: Checking / { if (substr($0,6,1)!=++pass) bad=1; next }
/^\.\.\/fixtures\/ext2-indirect\.img: [0-9]+\/[0-9]+ files .* [0-9]+\/[0-9]+ blocks$/ { if (++summary!=1) bad=1; next }
/^$/ {next}
{bad=1}
END {exit !(header==1 && pass==5 && summary==1 && !bad)}' "$log"; then
    echo 'FAIL: non-clean or unexpected e2fsck output' >&2; exit 1
fi
printf 'PASS: offline e2fsck read-only, unchanged %s\n' "$after"
