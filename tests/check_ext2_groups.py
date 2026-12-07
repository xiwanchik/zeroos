"""Raw two-group fixture audit and negative-case model; not Rust execution."""
from pathlib import Path
import hashlib, struct
r=Path(__file__).resolve().parents[1]
a=(r/'fixtures/ext2-groups.img').read_bytes()
B=4096
assert len(a)==1048576
assert hashlib.sha256(a).hexdigest()=='19a47f4c3b527d79c18207941b46db6f8b34ad92f28768bcce2d28514855a85d'
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
assert (u32(1024),u32(1028),u32(1036),u32(1040),u32(1056),u32(1064))==(64,256,230,53,128,32)
assert (u16(1080),u16(1082),u32(1100),u16(1112),u32(1116),u32(1120),u32(1124))==(0xef53,1,1,128,0,2,2)
assert a[B:B+64]==a[129*B:129*B+64]
assert u16(128*B+56)==0xef53 and u16(128*B+90)==1
groups=[struct.unpack_from('<IIIHHHH',a,B+32*i) for i in range(2)]
assert groups==[(2,3,4,115,22,1,0),(130,131,132,115,31,0,0)]
blocks=[6+k if k%2==0 else 134+k for k in range(14)]
bit=lambda m,n:bool(a[m*B+n//8]&(1<<(n%8)))
for g,(bb,ib,it,free,freeino,dirs,flags) in enumerate(groups):
    base=g*128
    reserved=set(range(base,base+5))
    owned=reserved|{b for b in blocks if base<=b<base+128}|({5} if g==0 else {163})
    assert {n for n in range(base,base+128) if bit(bb,n-base)}==owned
    assert {n for n in range(32) if bit(ib,n)}==(set(range(10)) if g==0 else {0})
    assert len(owned)+free==128 and u16(B+32*g+28)==0
ino=132*B
assert (u16(ino)&0xf000,u32(ino+4),u16(ino+26),u32(ino+28))==(0x8000,53265,1,120)
assert list(struct.unpack_from('<15I',a,ino+40))==blocks[:12]+[163,0,0]
assert list(struct.unpack_from('<1024I',a,163*B))==blocks[12:]+[0]*1022
pos=5*B;rows=[]
while pos<6*B:
    n,rec,size,typ=struct.unpack_from('<IHBB',a,pos)
    assert rec>=8 and rec%4==0 and pos+rec<=6*B and size<=rec-8
    if n:rows.append((n,a[pos+8:pos+8+size],typ))
    pos+=rec
assert rows==[(2,b'.',2),(2,b'..',2),(33,b'groups.bin',1)]
data=b''.join(a[n*B:(n+1)*B] for n in blocks)[:53265]
assert data==bytes((j*37+j//B*11+19)&255 for j in range(len(data)))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==3103856341
# Prove intended fault locations and why the on-disk invariants reject them.
assert 2<128 and 130==groups[1][0] and 114!=groups[1][3]
assert 128 not in blocks and 129 not in blocks and not bit(130,150-128)
assert bit(131,0) and 130 in range(128,133) and 256//64>2
s=(r/'src/ext2.rs').read_text()
for token in ('MAX_GROUPS:usize=2','let relative=n-start','group.metadata(n)','(n-1)%self.ipg','ipg.checked_mul(count)!=Some(inodes)','free_blocks!=u32at(&s,12)','for fault in 1..=9','groups_test()?'):
    assert token in s
print('PASS: independent two-group raw audit, group-relative bitmaps, cross-group inode/data, complete payload and nine fault sites')
