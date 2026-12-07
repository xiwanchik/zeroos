"""Expand a bounded, pinned fixture; reject corruption, never replace an existing file."""
from pathlib import Path
import gzip
import hashlib
import json
import tempfile


def prepare(root=None):
    root = Path(root) if root is not None else Path(__file__).resolve().parents[1]
    dest = root / 'fixtures/nvme-ext2-test.img'
    packed = root / 'tests/nvme-ext2-test.img.gz'
    expected = json.loads((root / 'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    size = 74727936
    def verify(path):
        if path.stat().st_size != size or hashlib.sha256(path.read_bytes()).hexdigest().upper() != expected:
            raise ValueError('ext2 NVMe fixture differs from pin')
    if dest.exists():
        verify(dest)
        return dest
    tmp = None
    try:
        with tempfile.NamedTemporaryFile(dir=dest.parent, suffix='.tmp', delete=False) as out:
            tmp = Path(out.name)
            total = 0
            with gzip.open(packed, 'rb') as src:
                while True:
                    chunk = src.read(65536)
                    if not chunk:
                        break
                    total += len(chunk)
                    if total > size:
                        raise ValueError('ext2 fixture exceeds expected size')
                    out.write(chunk)
        verify(tmp)
        # Atomic publication without replacing a preexisting fixture.
        try:
            import os
            os.link(tmp, dest)
        except FileExistsError:
            verify(dest)
        return dest
    finally:
        if tmp is not None:
            tmp.unlink(missing_ok=True)


if __name__ == '__main__':
    print('EXT2_NVME_FIXTURE_READY', prepare())
