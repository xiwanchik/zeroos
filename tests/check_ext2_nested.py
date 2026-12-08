"""Independent raw audit of the nested fixture (not guest execution)."""
from pathlib import Path
import hashlib,struct
r=Path(__file__).resolve().parents[1]
a=(r/'fixtures/ext2-nested.img').read_bytes();B=4096
assert len(a)==1048576 and hashlib.sha256(a).hexdigest()=='37225a0a55cbbf8f05113ebc9b66575ec85baefde8fd7ba3e565eb98f602a7f9'
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
assert (u32(1024),u32(1028),u32(1056),u32(1064))==(64,256,128,32)
def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
def rows(n):
    p=inode(n);assert u16(p)&0xf000==0x4000 and u32(p+4)==B
    start=u32(p+40)*B;pos=start;out=[]
    while pos<start+B:
        i,l,k,t=struct.unpack_from('<IHBB',a,pos);assert l>=8 and l%4==0 and pos+l<=start+B and k<=l-8
        if i:out.append((i,a[pos+8:pos+8+k],t))
        pos+=l
    assert pos==start+B
    return out
assert rows(2)==[(2,b'.',2),(2,b'..',2),(11,b'games',2)]
assert rows(11)==[(11,b'.',2),(2,b'..',2),(12,b'data',2)]
assert rows(12)==[(12,b'.',2),(11,b'..',2),(33,b'groups.bin',1)]
p=inode(33);assert u16(p)&0xf000==0x8000 and u32(p+4)==53265 and u32(p+28)==120
blocks=[6+k if k%2==0 else 134+k for k in range(14)]
assert list(struct.unpack_from('<15I',a,p+40))==blocks[:12]+[163,0,0]
assert list(struct.unpack_from('<1024I',a,163*B))==blocks[12:]+[0]*1022
data=b''.join(a[b*B:(b+1)*B] for b in blocks)[:53265]
assert data==bytes((j*37+j//B*11+19)&255 for j in range(len(data)))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==3103856341
assert [u32(x) for x in [7*B+12,9*B+12,7*B+24,4*B+11*128+40,9*B+24]]==[2,11,12,9,33]
s=(r/'src/ext2.rs').read_text();v=(r/'src/vfs.rs').read_text()
for t in ('dirs[..depth].contains(&n)','inode.references(&dir_blocks[..seen_blocks])','if duplicate','if n!=parent','nested_test()?','for fault in 1..=6'):assert t in s
assert 'name.split(\'/\').count()<=4' in v and 'fn nested_paths(&self)->bool{false}' in v and 'fn nested_paths(&self)->bool{true}' in s
print('PASS: nested fixture, parent chain, complete payload, fault locations and bounded path policy')
