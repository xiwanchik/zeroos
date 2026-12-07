"""Independent raw audit of the bulk NVMe partition, not guest execution."""
from pathlib import Path
import gzip,hashlib,struct
r=Path(__file__).resolve().parents[1];B=4096;start=143872*512;end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-p3.9j.img.gz').read_bytes());a=image[start:end]
old=gzip.decompress((r/'tests/nvme-ext2-p3.9i.img.gz').read_bytes());o=old[start:end]
assert image[:start]==old[:start] and image[end:]==old[end:]
assert hashlib.sha256(a).hexdigest()=='1f9bee2c204972cc8e8f2e488fc31e3edf87e3c8fcd40ce454183c3df3c61843' and a==(r/'fixtures/ext2-nvme-bulk.img').read_bytes()
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
p=inode(35);assert (u16(p)&0xf000,u32(p+4),u16(p+26),u32(p+28))==(0x8000,782353,1,1544)
ptr=u32(p+88);blocks=list(struct.unpack_from('<12I',a,p+40))+list(struct.unpack_from('<180I',a,ptr*B))
assert ptr==11 and blocks[140]==187 and len(set(blocks+[ptr]))==193 and min(blocks)<128<max(blocks)
assert u32(p+92)==u32(p+96)==0 and not any(a[ptr*B+180*4:(ptr+1)*B])
for g,bb,ib in [(0,2,3),(1,130,131)]:
    base=g*128
    def allocated(x,n):return bool(x[bb*B+(n-base)//8]&(1<<((n-base)%8)))
    old_used={n for n in range(base,base+128) if allocated(o,n)};new_used={n for n in range(base,base+128) if allocated(a,n)}
    assert old_used.isdisjoint(blocks+[ptr]) and new_used==old_used|{n for n in blocks+[ptr] if base<=n<base+128}
    assert u16(B+32*g+12)==128-len(new_used)
    # Old payload blocks preserved, including all earlier file pointer tables.
    for n in old_used-set(range(base,base+5))-{38}:assert a[n*B:(n+1)*B]==o[n*B:(n+1)*B]
assert a[B:B+64]==a[129*B:129*B+64]
for sb in (1024,128*B):assert (u32(sb+12),u32(sb+16))==(17,48)
for n in (2,11,12,13,33,34):assert a[inode(n):inode(n)+128]==o[inode(n):inode(n)+128]
assert struct.unpack_from('<IHBB',a,38*B)==(34,20,10,1)
assert struct.unpack_from('<IHBB',a,38*B+20)==(35,4076,8,1) and a[38*B+28:38*B+36]==b'bulk.bin'
data=b''.join(a[n*B:(n+1)*B] for n in blocks)[:782353]
assert data==bytes((j*37+j//B*11+19)&255 for j in range(len(data)))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==2950281591
assert u32(ptr*B+128*4)==blocks[140] and u32(ptr*B+180*4)==0
print('PASS: bulk NVMe fixture, old data, allocation counts, second pointer sector and complete payload')

# Tie the guest's fault injector to the actual inode and pointer table, not a
# generated source path. Each mutation changes a real field in the pinned image.
s=(r/'src/ext2.rs').read_text()
assert 'let ino=132*4096+2*128;let ptr=11*4096;' in s
assert '/tmp/z9' not in s
assert p==132*B+2*128 and ptr==11
assert 13 in blocks[:12] and blocks[140]!=13 and 130 not in blocks
for off,value in [(ptr*B+128*4,13),(ptr*B+128*4,0),(ptr*B+128*4,130),
                  (ptr*B+180*4,13),(p+28,8),(p+4,1037*B)]:
    assert u32(off)!=value
print('PASS: bulk fault injector source offsets match all six real mutation fields')
