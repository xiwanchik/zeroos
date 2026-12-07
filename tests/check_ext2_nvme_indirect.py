"""Raw audit of the derived two-file partition; not guest execution or e2fsck."""
from pathlib import Path
import gzip, hashlib, struct
r=Path(__file__).resolve().parents[1]
B=4096; start=143872*512; end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-p3.9e.img.gz').read_bytes());a=image[start:end]
old=gzip.decompress((r/'tests/nvme-ext2-p3.9c-fix1.img.gz').read_bytes())
indirect=(r/'fixtures/ext2-indirect.img').read_bytes();hello=(r/'tests/ext2-external.img').read_bytes()
assert image[:start]==old[:start] and image[end:]==old[end:]
assert hashlib.sha256(a).hexdigest()=='dc6bcd2faae49408e1201800cb656dce5b485c37566d81d99b0ea97e09299bdc'
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
assert (u32(1024),u32(1028),u32(1036),u32(1040))==(32,256,233,20)
assert struct.unpack_from('<IIIHHHH',a,B)==(2,3,4,233,20,1,0) and u16(B+28)==0
bit=lambda block,n:bool(a[block*B+n//8]&(1<<(n%8)))
blocks=list(range(6,34,2));pointer=35
assert {n for n in range(256) if bit(2,n)}==set(range(6))|set(blocks)|{7,9,pointer}
assert {n for n in range(32) if bit(3,n)}==set(range(12))
ino=4*B+10*128;other=ino+128;root=4*B+128
assert a[ino:other]==indirect[ino:other] and a[root:root+128]==indirect[root:root+128]
assert (u16(other)&0xf000,u32(other+4),u16(other+26),u32(other+28))==(0x8000,5000,1,16)
assert list(struct.unpack_from('<15I',a,other+40))==[7,9]+[0]*13
assert list(struct.unpack_from('<15I',a,ino+40))==blocks[:12]+[35,0,0]
assert list(struct.unpack_from('<1024I',a,pointer*B))==blocks[12:]+[0]*1022
for b in blocks+[pointer]:assert a[b*B:(b+1)*B]==indirect[b*B:(b+1)*B]
assert a[7*B:8*B]==hello[6*B:7*B] and a[9*B:10*B]==hello[8*B:9*B]
pos=5*B;rows=[]
while pos<6*B:
    n,rec,names,typ=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=6*B and names<=rec-8
    if n:rows.append((n,a[pos+8:pos+8+names],typ))
    pos+=rec
assert pos==6*B and rows==[(2,b'.',2),(2,b'..',2),(12,b'hello.bin',1),(11,b'indirect.bin',1)]
for data,size,fn,digest in [(a[7*B:8*B]+a[9*B:10*B],5000,lambda j:(j*37+19)&255,3995708437),(b''.join(a[n*B:(n+1)*B] for n in blocks),53265,lambda j:(j*37+j//B*11+19)&255,3103856341)]:
    data=data[:size];assert data==bytes(fn(j) for j in range(size))
    h=2166136261
    for b in data:h=((h^b)*16777619)&0xffffffff
    assert h==digest
assert len(a)==1048576
print('PASS: derived NVMe partition, both complete payloads, indirect layout, counts and unchanged non-ext2 bytes')
