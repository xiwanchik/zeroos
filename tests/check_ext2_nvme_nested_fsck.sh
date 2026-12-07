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
with gzip.open('nvme-ext2-p3.9i.img.gz','rb') as f: image=f.read(74727937)
assert len(image)==74727936
assert hashlib.sha256(image).hexdigest()=='d603d943bb0504605e197a6d36cd00f293c3c5c59230f9e21a18ca7e9b430215'
a=image[143872*512:145920*512]
assert hashlib.sha256(a).hexdigest()=='0f688c3a28d85ff20a02164e1e98c3750f3e985cce2d06b81747c079f8b2f452'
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
