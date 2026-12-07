"""Build two-group NVMe image from pinned read-only fixtures, preserving prior disk."""
from pathlib import Path
import gzip, hashlib, struct, json
r=Path(__file__).resolve().parents[1]
B=4096; start=143872*512; end=145920*512
sha=lambda x: hashlib.sha256(x).hexdigest()

def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9e.img.gz').read_bytes())
    groups=(r/'fixtures/ext2-groups.img').read_bytes()
    assert sha(old)=='b9faf73597113b11bc48b7cebc62165532bd66cabca88ab8249c6a54cec7527f'
    assert sha(groups)=='19a47f4c3b527d79c18207941b46db6f8b34ad92f28768bcce2d28514855a85d'
    prior=old[start:end]; fs=bytearray(groups)
    # Copy the qualified small file to inode 11 in group zero. Keep inode 33
    # and every cross-group data/pointer block intact.
    src=4*B+11*128; dst=4*B+10*128
    assert not any(fs[dst:dst+128])
    for block in (7,9):
        off=2*B+block//8; mask=1<<(block%8)
        assert not fs[off]&mask
        fs[off]|=mask
        fs[block*B:(block+1)*B]=prior[block*B:(block+1)*B]
    fs[dst:dst+128]=prior[src:src+128]
    assert not fs[3*B+1]&4
    fs[3*B+1]|=4
    # Update both primary and backup superblock and GDT summaries.
    for sb in (1024,128*B):
        struct.pack_into('<II',fs,sb+12,228,52)
    for gd in (B,129*B):
        struct.pack_into('<HH',fs,gd+12,113,21)
    pos=5*B+24
    fs[pos:6*B]=bytes(6*B-pos)
    struct.pack_into('<IHBB',fs,pos,11,20,9,1)
    fs[pos+8:pos+17]=b'hello.bin'
    pos+=20
    struct.pack_into('<IHBB',fs,pos,33,6*B-pos,12,1)
    fs[pos+8:pos+20]=b'indirect.bin'
    return old[:start]+fs+old[end:]

if __name__=='__main__':
    image=build()
    pin=json.loads((r/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    assert sha(image).upper()==pin
    (r/'tests/nvme-ext2-test.img.gz').write_bytes(gzip.compress(image,compresslevel=9,mtime=0))
    print('PASS: exact two-group NVMe fixture',sha(image))
