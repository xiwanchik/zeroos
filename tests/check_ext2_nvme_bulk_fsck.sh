#!/bin/sh
# Independently verify the exact partition. No repairs, no privileged access.
set -eu
export LC_ALL=C
cd "$(dirname "$0")"
command -v e2fsck >/dev/null || { echo 'BLOCKED: e2fsck not installed' >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
python3 - "$work/partition.img" <<'PY'
import gzip,hashlib,pathlib,sys
with gzip.open('nvme-ext2-p3.9j.img.gz','rb') as f: image=f.read(74727937)
assert len(image)==74727936
assert hashlib.sha256(image).hexdigest()=='cf25f836df8c8fc25ef5b15ebf3950132a9f5abb6ffb119a5dd168fbfff515f4'
a=image[143872*512:145920*512]
assert hashlib.sha256(a).hexdigest()=='1f9bee2c204972cc8e8f2e488fc31e3edf87e3c8fcd40ce454183c3df3c61843'
pathlib.Path(sys.argv[1]).write_bytes(a)
PY
cd "$work"
before=$(sha256sum partition.img)
status=0
e2fsck -fn partition.img >fsck.log 2>&1 || status=$?
cat fsck.log
[ "$before" = "$(sha256sum partition.img)" ] || exit 1
[ "$status" -eq 0 ] || exit "$status"
awk '
/^e2fsck [0-9]/ { if (++header!=1) bad=1; next }
/^Pass [1-5]: Checking / { if (substr($0,6,1)!=++pass) bad=1; next }
/^partition\.img: [0-9]+\/[0-9]+ files .* [0-9]+\/[0-9]+ blocks$/ { if (++summary!=1) bad=1; next }
/^$/ {next}
{bad=1}
END {exit !(header==1 && pass==5 && summary==1 && !bad)}' fsck.log
printf 'PASS: offline e2fsck read-only, unchanged %s\n' "$before"
