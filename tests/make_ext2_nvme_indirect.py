"""Derive a disposable two-file NVMe fixture from the two pinned ext2 images.
No device access; original images are never modified. The derived image still
requires independent e2fsck qualification before any ext2 write admission.
"""
from pathlib import Path
import gzip, hashlib, struct, json
r=Path(__file__).resolve().parents[1]
B=4096; start=143872*512; end=145920*512
sha=lambda x: hashlib.sha256(x).hexdigest()

def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9c-fix1.img.gz').read_bytes())
    hello=(r/'tests/ext2-external.img').read_bytes()
    indirect=(r/'fixtures/ext2-indirect.img').read_bytes()
    assert sha(old)=='39b98992df46389a93b3658804dc8a72ae36a33c7b0690aa00482784e593f68e'
    assert sha(hello)=='418c14f2adc6a52aeae5bd37ed8f3231ece1199683a1a8cbee6eb292f0a9b630'
    assert sha(indirect)=='908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80'
    assert old[start:end]==hello and len(indirect)==end-start
    fs=bytearray(indirect)
    # Keep indirect inode 11 and all its data/pointer blocks untouched.
    # Add hello inode 12 using two free blocks; copy exact old file bytes.
    src=4*B+10*128; dst=4*B+11*128
    assert not any(fs[dst:dst+128])
    for block,source in ((7,6),(9,8)):
        off=2*B+block//8; mask=1<<(block%8)
        assert not fs[off]&mask
        fs[off]|=mask
        fs[block*B:(block+1)*B]=hello[source*B:(source+1)*B]
    fs[dst:dst+128]=hello[src:src+128]
    struct.pack_into('<II',fs,dst+40,7,9)
    assert not fs[3*B+1]&8
    fs[3*B+1]|=8
    struct.pack_into('<II',fs,1024+12,233,20)
    struct.pack_into('<HH',fs,B+12,233,20)
    # Preserve dot entries; list hello first and indirect second.
    pos=5*B+24
    fs[pos:6*B]=bytes(6*B-pos)
    struct.pack_into('<IHBB',fs,pos,12,20,9,1)
    fs[pos+8:pos+17]=b'hello.bin'
    pos+=20
    struct.pack_into('<IHBB',fs,pos,11,6*B-pos,12,1)
    fs[pos+8:pos+20]=b'indirect.bin'
    return old[:start]+fs+old[end:]

if __name__=='__main__':
    image=build()
    pin=json.loads((r/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    assert sha(image).upper()==pin
    (r/'tests/nvme-ext2-test.img.gz').write_bytes(gzip.compress(image,compresslevel=9,mtime=0))
    print('PASS: derived exact two-file NVMe fixture',sha(image))
