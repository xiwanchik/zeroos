"""Independent full logical payload and allocation audit; not guest execution."""
from pathlib import Path
import gzip, hashlib, struct
from make_ext2_nvme_sparse import build,SLOTS,SIZE
r=Path(__file__).resolve().parents[1];B=4096;start=143872*512;end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-test.img.gz').read_bytes());old=gzip.decompress((r/'tests/nvme-ext2-p3.9j.img.gz').read_bytes());a=image[start:end];o=old[start:end]
assert image==build() and image[:start]==old[:start] and image[end:]==old[end:]
assert a==(r/'fixtures/ext2-nvme-sparse.img').read_bytes() and hashlib.sha256(a).hexdigest()=='2832c0a5828528a3353152a96a719c8c6d14341698e4fa30e3609b458b97617f'
u16=lambda p:struct.unpack_from('<H',a,p)[0];u32=lambda p:struct.unpack_from('<I',a,p)[0]
ino=lambda n:(4 if n<=32 else 132)*B+((n-1)%32)*128
p=ino(36);z=ino(37);ptr=u32(p+88);blocks=list(struct.unpack_from('<12I',a,p+40))+list(struct.unpack_from('<1024I',a,ptr*B));data=[n for n in blocks if n]
assert (u32(p+4),u32(p+28),u32(z+4),u32(z+28))==(SIZE,48,70001,0) and not any(a[z+40:z+100])
assert [k for k,n in enumerate(blocks) if n]==list(SLOTS) and len(set(data+[ptr]))==6 and ptr==239 and data[0]==240
assert u32(p+92)==u32(p+96)==0
for k,n in enumerate(blocks):
    if n:assert a[n*B:(n+1)*B]==bytes((j*37+j//B*11+19)&255 for j in range(k*B,min((k+1)*B,SIZE))).ljust(B,b'\0')
for g,bb in [(0,2),(1,130)]:
    base=g*128
    used=lambda x:{n for n in range(base,base+128) if x[bb*B+(n-base)//8]&(1<<((n-base)%8))}
    before=used(o);after=used(a);assert before.isdisjoint(data+[ptr]) and after==before|{n for n in data+[ptr] if base<=n<base+128}
    assert u16(B+32*g+12)==128-len(after)
    for n in before-set(range(base,base+5))-{38}:assert a[n*B:(n+1)*B]==o[n*B:(n+1)*B]
for n in (2,11,12,13,33,34,35):assert a[ino(n):ino(n)+128]==o[ino(n):ino(n)+128]
assert a[B:B+64]==a[129*B:129*B+64]
for sb in (1024,128*B):assert (u32(sb+12),u32(sb+16))==(11,46)
assert a[131*B]&31==31
pos=38*B;rows=[]
while pos<39*B:
    n,rec,names,typ=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=39*B and names<=rec-8
    rows.append((n,a[pos+8:pos+8+names],typ));pos+=rec
assert rows==[(34,b'groups.bin',1),(35,b'bulk.bin',1),(36,b'sparse.bin',1),(37,b'zero.bin',1)]
for off,value in [(p+28,40),(ptr*B+1023*4,240),(ptr*B+1023*4,130),(p+4,1037*B),(p+92,240),(ptr*B+128*4,0)]:assert u32(off)!=value
s=(r/'src/ext2.rs').read_text();assert 'let ino=132*4096+3*128;let ptr=239*4096;' in s and '/tmp/z9' not in s
assert 'MAX_FILE_BLOCKS:usize=12+1024' in s and '(allocated+extra)*8' in s and 'out[done..done+len].fill(0)' in s and 'else if mode==0x4000' in s
print('PASS: sparse logical extent, exact allocated data, zero-file, counts, six fault fields and preserved prior files')
