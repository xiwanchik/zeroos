"""Independent raw-layout audit; does not replace full e2fsck or QEMU."""
from pathlib import Path
import hashlib,struct
r=Path(__file__).resolve().parents[1]
a=(r/'tests/ext2-external.img').read_bytes();assert len(a)==1048576
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
s=1024;B=4096
assert (u16(s+56),u16(s+58),u32(s+76),u16(s+88),u32(s+92),u32(s+96),u32(s+100))==(0xef53,1,1,128,0,2,2)
assert (u32(s),u32(s+4),u32(s+12),u32(s+16),u32(s+20),u32(s+24),u32(s+28),u32(s+32),u32(s+36),u32(s+40))==(32,256,248,21,0,2,2,32768,32768,32)
bb,ib,it,freeb,freei,dirs=struct.unpack_from('<IIIHHH',a,B);assert (bb,ib,it,freeb,freei,dirs)==(2,3,4,248,21,1)
# No group flags or unused-inode hint without a descriptor checksum feature.
assert u16(B+18)==0 and u16(B+28)==0
bit=lambda block,n:bool(a[block*B+n//8]&(1<<(n%8)))
assert {n for n in range(256) if bit(bb,n)}=={0,1,2,3,4,5,6,8}
assert {n for n in range(32) if bit(ib,n)}==set(range(11))
root=it*B+128;ino=it*B+10*128
assert (u16(root)&0xf000,u32(root+4),u16(root+26),u32(root+28),u32(root+40))==(0x4000,4096,2,8,5)
assert (u16(ino)&0xf000,u32(ino+4),u16(ino+26),u32(ino+28),u32(ino+40),u32(ino+44))==(0x8000,5000,1,16,6,8)
assert not any(a[ino+48:ino+100]);assert not any(a[root+44:root+100])
pos=5*B;rows=[]
while pos<6*B:
 n,rec,names,typ=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=6*B and names<=rec-8
 if n:rows.append((n,a[pos+8:pos+8+names],typ))
 pos+=rec
assert pos==6*B and rows==[(2,b'.',2),(2,b'..',2),(11,b'hello.bin',1)]
data=a[6*B:7*B]+a[8*B:8*B+904];assert data==bytes((i*37+19)&255 for i in range(5000))
h=2166136261
for b in data:h=((h^b)*16777619)&0xffffffff
assert h==3995708437
print('PASS: independent external ext2 raw audit, SHA256',hashlib.sha256(a).hexdigest())
