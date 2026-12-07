"""Independent two-group NVMe raw audit: no guest or e2fsck claim."""
from pathlib import Path
import gzip,hashlib,struct
r=Path(__file__).resolve().parents[1];B=4096; start=143872*512;end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-p3.9g.img.gz').read_bytes());a=image[start:end]
old=gzip.decompress((r/'tests/nvme-ext2-p3.9e.img.gz').read_bytes());g=(r/'fixtures/ext2-groups.img').read_bytes()
assert image[:start]==old[:start] and image[end:]==old[end:]
assert hashlib.sha256(a).hexdigest()=='8ff5cb1cf1ad82ae45359755a416eb123ce508cbab7bfe4b80ec8bc1db053af1'
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
for sb in (1024,128*B):assert (u32(sb),u32(sb+4),u32(sb+12),u32(sb+16),u32(sb+32),u32(sb+40))==(64,256,228,52,128,32)
assert a[B:B+64]==a[129*B:129*B+64]
assert [struct.unpack_from('<IIIHHHH',a,B+32*i) for i in range(2)]==[(2,3,4,113,21,1,0),(130,131,132,115,31,0,0)]
blocks=[6+k if k%2==0 else 134+k for k in range(14)]
bit=lambda block,n:bool(a[block*B+n//8]&(1<<(n%8)))
for index,bb,ib,free in [(0,2,3,113),(1,130,131,115)]:
    base=index*128;owned=set(range(base,base+5))|{b for b in blocks if base<=b<base+128}|({5,7,9} if index==0 else {163})
    assert {n for n in range(base,base+128) if bit(bb,n-base)}==owned and len(owned)+free==128
    assert {n for n in range(32) if bit(ib,n)}==(set(range(11)) if index==0 else {0})
assert a[132*B:133*B]==g[132*B:133*B]
assert list(struct.unpack_from('<15I',a,132*B+40))==blocks[:12]+[163,0,0]
assert list(struct.unpack_from('<1024I',a,163*B))==blocks[12:]+[0]*1022
for b in blocks+[163]:assert a[b*B:(b+1)*B]==g[b*B:(b+1)*B]
assert a[4*B+10*128:4*B+11*128]==old[start+4*B+11*128:start+4*B+12*128]
pos=5*B;rows=[]
while pos<6*B:
    n,rec,names,typ=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=6*B and names<=rec-8
    if n:rows.append((n,a[pos+8:pos+8+names],typ))
    pos+=rec
assert rows==[(2,b'.',2),(2,b'..',2),(11,b'hello.bin',1),(33,b'indirect.bin',1)]
for data,size,fn,digest in [(a[7*B:8*B]+a[9*B:10*B],5000,lambda j:(j*37+19)&255,3995708437),(b''.join(a[n*B:(n+1)*B] for n in blocks),53265,lambda j:(j*37+j//B*11+19)&255,3103856341)]:
    data=data[:size];assert data==bytes(fn(j) for j in range(size))
    h=2166136261
    for b in data:h=((h^b)*16777619)&0xffffffff
    assert h==digest
print('PASS: two-group NVMe allocation, inode 33, both payloads, backup GDT and unchanged external bytes')
