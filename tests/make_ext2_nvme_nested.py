"""Derive a two-group nested NVMe partition from the pinned P3.9g image. No device I/O."""
from pathlib import Path
import gzip,hashlib,struct,json
r=Path(__file__).resolve().parents[1]
B=4096;start=143872*512;end=145920*512

def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9g.img.gz').read_bytes())
    assert hashlib.sha256(old).hexdigest()=='4fd448828f8adf51b5a2ef11abe46204907cbfb9444018e847d35b528c4608e6'
    a=bytearray(old[start:end])
    def p16(off,v):struct.pack_into('<H',a,off,v)
    def p32(off,v):struct.pack_into('<I',a,off,v)
    def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
    def allocate(bitmap,idx):
        off=bitmap*B+idx//8;mask=1<<(idx%8)
        assert not a[off]&mask
        a[off]|=mask
    def directory(n,blocks,links):
        p=inode(n);assert not any(a[p:p+128]);a[p:p+128]=a[inode(2):inode(2)+128]
        p32(p+4,len(blocks)*B);p16(p+26,links);p32(p+28,len(blocks)*8)
        a[p+40:p+100]=bytes(60)
        for k,b in enumerate(blocks):p32(p+40+k*4,b)
    def rows(block,entries):
        a[block*B:(block+1)*B]=bytes(B);pos=block*B
        for k,(n,name,typ) in enumerate(entries):
            size=(8+len(name)+3)&~3 if k+1<len(entries) else (block+1)*B-pos
            struct.pack_into('<IHBB',a,pos,n,size,len(name),typ);a[pos+8:pos+8+len(name)]=name;pos+=size
    # Existing flat files stay unchanged. New file has its own inode and blocks.
    for b in [36,37,38,*range(40,55)]:allocate(2,b)
    for n in (12,13):allocate(3,n-1)
    allocate(131,1)
    directory(12,[36],3);directory(13,[37,38],2);p16(inode(2)+26,3)
    p=inode(34);assert not any(a[p:p+128]);a[p:p+128]=a[inode(33):inode(33)+128]
    for k in range(12):p32(p+40+k*4,40+k)
    p32(p+88,54)
    for k in range(14):
        src=6+k if k%2==0 else 134+k
        a[(40+k)*B:(41+k)*B]=a[src*B:(src+1)*B]
    a[54*B:55*B]=bytes(B);struct.pack_into('<II',a,54*B,52,53)
    rows(5,[(2,b'.',2),(2,b'..',2),(11,b'hello.bin',1),(33,b'indirect.bin',1),(12,b'games',2)])
    rows(36,[(12,b'.',2),(2,b'..',2),(13,b'data',2)])
    rows(37,[(13,b'.',2),(12,b'..',2)])
    rows(38,[(34,b'groups.bin',1)])
    for sb in (1024,128*B):p32(sb+12,210);p32(sb+16,49)
    for gd in (B,129*B):
        p16(gd+12,95);p16(gd+14,19);p16(gd+16,3);p16(gd+32+14,30)
    return old[:start]+a+old[end:]

if __name__=='__main__':
    raw=build();pin=json.loads((r/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    assert hashlib.sha256(raw).hexdigest().upper()==pin
    (r/'tests/nvme-ext2-test.img.gz').write_bytes(gzip.compress(raw,compresslevel=9,mtime=0))
    print('PASS: exact nested NVMe fixture',pin)
