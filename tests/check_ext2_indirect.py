"""Independent raw audit of the separately libext2fs-generated read-only test image."""
from pathlib import Path
import hashlib,struct
r=Path(__file__).resolve().parents[1]
a=(r/'fixtures/ext2-indirect.img').read_bytes();B=4096;size=13*B+17
assert len(a)==1048576 and hashlib.sha256(a).hexdigest()=='908ca4d2f52ca5bee485f471d2b1738b639c41bcc91e080189232b5c22c33e80'
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
s=1024
assert (u16(s+56),u16(s+58),u32(s+76),u16(s+88),u32(s+92),u32(s+96),u32(s+100))==(0xef53,1,1,128,0,2,2)
assert (u32(s),u32(s+4),u32(s+12),u32(s+16),u32(s+20),u32(s+24),u32(s+28),u32(s+32),u32(s+36),u32(s+40))==(32,256,235,21,0,2,2,32768,32768,32)
assert struct.unpack_from('<IIIHHHH',a,B)==(2,3,4,235,21,1,0) and u16(B+28)==0
bit=lambda block,n:bool(a[block*B+n//8]&(1<<(n%8)))
blocks=list(range(6,34,2));pointer=35
assert {n for n in range(256) if bit(2,n)}==set(range(6))|set(blocks)|{pointer}
assert {n for n in range(32) if bit(3,n)}==set(range(11))
ino=4*B+10*128;root=4*B+128
assert (u16(ino)&0xf000,u32(ino+4),u16(ino+26),u32(ino+28))==(0x8000,size,1,120)
assert (u16(root)&0xf000,u32(root+4),u32(root+40))==(0x4000,B,5)
assert list(struct.unpack_from('<15I',a,ino+40))==blocks[:12]+[pointer,0,0]
assert list(struct.unpack_from('<1024I',a,pointer*B))==blocks[12:]+[0]*1022
pos=5*B;rows=[]
while pos<6*B:
    n,rec,names,typ=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=6*B and names<=rec-8
    if n:rows.append((n,a[pos+8:pos+8+names],typ))
    pos+=rec
assert pos==6*B and rows==[(2,b'.',2),(2,b'..',2),(11,b'indirect.bin',1)]
data=b''.join(a[n*B:(n+1)*B] for n in blocks)[:size]
assert data==bytes((j*37+j//B*11+19)&255 for j in range(size))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==3103856341
# Verify fault sites are on the intended inode/table and represent distinct corruptions.
assert u32(ino+88)==35 and u32(pointer*B)==30 and u32(pointer*B+4)==32 and u32(pointer*B+8)==0
assert u32(ino+92)==0 and not bit(2,250)
print('PASS: independent indirect fixture raw layout, full payload, FNV32 and fault sites (not guest execution)')
