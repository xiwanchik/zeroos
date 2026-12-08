"""Independent physical map / logical range audit. Not guest execution."""
from pathlib import Path
import gzip,hashlib,struct
from make_ext2_nvme_double import build,SLOTS,SIZE
r=Path(__file__).resolve().parents[1];B=4096;start=143872*512;end=145920*512
image=gzip.decompress((r/'tests/nvme-ext2-test.img.gz').read_bytes());a=image[start:end];o=gzip.decompress((r/'tests/nvme-ext2-p3.9k.img.gz').read_bytes())[start:end]
assert image==build() and a==(r/'fixtures/ext2-nvme-double.img').read_bytes()
assert hashlib.sha256(a).hexdigest()=='16c1e704b0443b34cd18225e2aa700185cf0eba960bccf03cf952f5136968941'
u16=lambda p:struct.unpack_from('<H',a,p)[0];u32=lambda p:struct.unpack_from('<I',a,p)[0]
ino=lambda n:(4 if n<=32 else 132)*B+((n-1)%32)*128
p=ino(38);assert (u32(p+4),u32(p+108),u32(p+28),u32(p+92),u32(p+96))==(17,1,72,245,0)
assert not any(a[p+40:p+92]);assert a[131*B]&63==63
assert a[B:B+64]==a[129*B:129*B+64]
for sb in (1024,128*B):assert (u32(sb+12),u32(sb+16))==(2,45)
for g,bb in [(0,2),(1,130)]:
    base=g*128
    used=lambda x:{n for n in range(base,base+128) if x[bb*B+(n-base)//8]&(1<<((n-base)%8))}
    before=used(o);after=used(a);assert after==before|({*range(245,254)} if g else set())
    assert u16(B+32*g+12)==128-len(after)
    for n in before-set(range(base,base+5))-{38}:assert a[n*B:(n+1)*B]==o[n*B:(n+1)*B]
for n in (2,11,12,13,33,34,35,36,37):assert a[ino(n):ino(n)+128]==o[ino(n):ino(n)+128]
assert struct.unpack_from('<IHBB',a,38*B+72)==(38,4024,10,1) and a[38*B+80:38*B+90]==b'double.bin'
# Validate all top and leaf pointers, including absent branches and unused tail slots.
def mapping(raw):
    u=lambda off:struct.unpack_from('<I',raw,off)[0]
    size=u(p+4)|(u(p+108)<<32);used=(size+B-1)//B
    if size>(1036+1024*1024)*B or u(p+96):raise ValueError('size/triple')
    root=u(p+92);seen={root};out={};tables=0
    def admit(n):
        if n in seen or not (245<=n<=253):raise ValueError('alias/range')
        seen.add(n)
    if root!=245:raise ValueError('fixture root')
    for i,table in enumerate(struct.unpack_from('<1024I',raw,root*B)):
        if not table:continue
        base=1036+i*1024
        if base>=used or tables==8:raise ValueError('table limit')
        admit(table);tables+=1
        for j,b in enumerate(struct.unpack_from('<1024I',raw,table*B)):
            if not b:continue
            k=base+j
            if k>=used or len(out)==64:raise ValueError('data limit')
            admit(b);out[k]=b
    if len(seen)*8!=u(p+28):raise ValueError('allocation count')
    return out
assert mapping(a)==dict(zip(SLOTS,range(249,254)))
for k,n in mapping(a).items():assert a[n*B:(n+1)*B]==bytes((j*37+j//B*11+19)&255 for j in range(k*B,min((k+1)*B,SIZE))).ljust(B,b'\0')
for off,value in [(245*B+4,246),(246*B,245),(247*B,249),(245*B+4,130),(248*B+1013*4,254),(p+28,64),(p+108,2),(p+96,245)]:
    bad=bytearray(a);assert u32(off)!=value;struct.pack_into('<I',bad,off,value)
    try:mapping(bad)
    except ValueError:pass
    else:raise AssertionError((off,value))
s=(r/'src/ext2.rs').read_text();assert 'MAX_DOUBLE_TABLES:usize=8' in s and 'MAX_DOUBLE_DATA:usize=64' in s and 'i.block((pos/B) as usize)' in s and 'let ino=132*4096+5*128;let root=245*4096;' in s
assert 'inode.references(&root.blocks[..root.used])' in s and 'inode.references(&dir_blocks[..seen_blocks])' in s
print('PASS: double-indirect 64-bit image, all allocated blocks, all pointer slots, old bytes and eight fault mutations')
