"""Independent raw audit of the actual nested/multi-block NVMe partition."""
from pathlib import Path
import gzip, hashlib, struct
r=Path(__file__).resolve().parents[1]; B=4096; start=143872*512;end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-p3.9i.img.gz').read_bytes());a=image[start:end]
old=gzip.decompress((r/'tests/nvme-ext2-p3.9g.img.gz').read_bytes());o=old[start:end]
assert image[:start]==old[:start] and image[end:]==old[end:]
assert hashlib.sha256(a).hexdigest()=='0f688c3a28d85ff20a02164e1e98c3750f3e985cce2d06b81747c079f8b2f452'
assert a==(r/'fixtures/ext2-nvme-nested.img').read_bytes()
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
for sb in (1024,128*B):assert (u32(sb),u32(sb+4),u32(sb+12),u32(sb+16))==(64,256,210,49)
assert a[B:B+64]==a[129*B:129*B+64]
assert [struct.unpack_from('<IIIHHHH',a,B+32*i) for i in range(2)]==[(2,3,4,95,19,3,0),(130,131,132,115,30,0,0)]
blocks=[6+k if k%2==0 else 134+k for k in range(14)]
bit=lambda block,n:bool(a[block*B+n//8]&(1<<(n%8)))
for g,bb,ib,free in [(0,2,3,95),(1,130,131,115)]:
    base=g*128;owned=set(range(base,base+5))|{b for b in blocks if base<=b<base+128}|({5,7,9,36,37,38,*range(40,55)} if g==0 else {163})
    assert {n for n in range(base,base+128) if bit(bb,n-base)}==owned and len(owned)+free==128
    assert {n for n in range(32) if bit(ib,n)}==(set(range(13)) if g==0 else {0,1})
for n in (11,33):assert a[inode(n):inode(n)+128]==o[inode(n):inode(n)+128]
for b in [7,9,*blocks,163]:assert a[b*B:(b+1)*B]==o[b*B:(b+1)*B]
def rows(n):
    p=inode(n);assert u16(p)&0xf000==0x4000; count=u32(p+4)//B;assert u32(p+28)==count*8
    out=[]
    for i in range(count):
        start=u32(p+40+i*4)*B;pos=start
        while pos<start+B:
            j,l,k,t=struct.unpack_from('<IHBB',a,pos);assert l>=8 and l%4==0 and pos+l<=start+B and k<=l-8
            if j:out.append((j,a[pos+8:pos+8+k],t))
            pos+=l
        assert pos==start+B
    return out
assert rows(2)==[(2,b'.',2),(2,b'..',2),(11,b'hello.bin',1),(33,b'indirect.bin',1),(12,b'games',2)]
assert rows(12)==[(12,b'.',2),(2,b'..',2),(13,b'data',2)]
assert rows(13)==[(13,b'.',2),(12,b'..',2),(34,b'groups.bin',1)]
assert (u16(inode(2)+26),u16(inode(12)+26),u16(inode(13)+26))==(3,3,2)
assert list(struct.unpack_from('<15I',a,inode(13)+40))==[37,38]+[0]*13
p=inode(34);assert (u16(p)&0xf000,u32(p+4),u16(p+26),u32(p+28))==(0x8000,53265,1,120)
assert list(struct.unpack_from('<15I',a,p+40))==list(range(40,52))+[54,0,0]
assert list(struct.unpack_from('<1024I',a,54*B))==[52,53]+[0]*1022
for k,b in enumerate(blocks):assert a[(40+k)*B:(41+k)*B]==a[b*B:(b+1)*B]
data=a[40*B:54*B][:53265];assert data==bytes((j*37+j//B*11+19)&255 for j in range(len(data)))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==3103856341
assert u32(38*B+4)&65535==4096 and u32(37*B+12)==12 and u32(inode(13)+44)==38 and u32(p+40)==40
s=(r/'src/ext2.rs').read_text()
for t in ('MAX_DIR_BLOCKS:usize=4','for &block in &root.blocks[..root.used]','inode.references(&dir_blocks[..seen_blocks])','nested_volume_probe(&mut fs)?','for fault in 1..=4','v.position(other)!=Ok(0)','v.position(h)!=Ok(49389)'):assert t in s
print('PASS: exact multi-block nested NVMe partition, allocation/link counts, both old files, new file, and fault sites')
