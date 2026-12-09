"""Deterministic private normal-profile package disk, never edit a pinned fixture.
The independently assembled payloads are standalone static ELF64 files; no
kernel image or embedded boot application is read by the package loader.
"""
from pathlib import Path
import hashlib, json, struct, sys
ROOT = Path(__file__).resolve().parents[1]
BASE = 8192*512
FATS = (BASE+32*512, BASE+582*512)
DATA = BASE+1132*512

def elf(code):
    assert 0 < len(code) <= 4096
    base=0x400000000000
    ident=b'\x7fELF\x02\x01\x01'+bytes(9)
    head=struct.pack('<16sHHIQQQIHHHHHH',ident,2,62,1,base,64,0,0,64,56,1,0,0,0)
    ph=struct.pack('<IIQQQQQQ',1,5,4096,base,base,len(code),len(code),4096)
    return (head+ph).ljust(4096,b'\0')+code

def package(image,role):
    if role not in (1,2,3) or not 4097<=len(image)<=8192:
        raise ValueError('unsupported role or ELF size')
    return b'ZEROZPK1'+bytes([1,role,1,0])+struct.pack('<I',len(image))+hashlib.sha256(image).digest()+bytes(16)+image

def build(base):
    pin=json.loads((ROOT/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
    if len(base)!=74727936 or hashlib.sha256(base).hexdigest().upper()!=pin:
        raise ValueError('package source disk differs from P3 pin')
    img=bytearray(base)
    def u32(at): return struct.unpack_from('<I',img,at)[0]
    def put(at,value): struct.pack_into('<I',img,at,value)
    def cluster(c): return DATA+(c-2)*512
    assert img[FATS[0]:FATS[0]+550*512]==img[FATS[1]:FATS[1]+550*512]
    assert u32(FATS[0]+2*4)&0xfffffff==7 and u32(FATS[0]+7*4)&0xfffffff>=0xffffff8
    root=cluster(7)
    assert img[root:root+11]==b'EMPTY   TXT' and img[root+32:root+43]==b'BAD     BIN' and not any(img[root+64:root+512])
    # Use only free, verified zeroed clusters in the otherwise unchanged FAT32.
    files=[]
    for name,src,role in [(b'SHELL   ZPK','shell',1),(b'CAT     ZPK','package_cat',2),(b'SERVICE ZPK','package_service',3)]:
        files.append((name,package(elf((ROOT/f'apps/{src}.bin').read_bytes()),role)))
    bad=bytearray(files[0][1]);bad[-1]^=1
    files.extend([(b'BAD     ZPK',bytes(bad)),(b'PKGINFO TXT',b'ZEROOS_P4_DISK_FILE_CONTENT\r\n')])
    cursor=11
    for i,(name,raw) in enumerate(files):
        assert len(name)==11
        count=(len(raw)+511)//512
        first=cursor
        for j in range(count):
            c=cursor+j
            assert all(u32(f+c*4)==0 for f in FATS)
            pos=cluster(c);assert not any(img[pos:pos+512])
            for f in FATS:put(f+c*4,c+1 if j+1<count else 0x0fffffff)
            img[pos:pos+512]=raw[j*512:(j+1)*512].ljust(512,b'\0')
        cursor+=count
        pos=root+(2+i)*32
        ent=bytearray(32);ent[:11]=name;ent[11]=0x20
        struct.pack_into('<H',ent,26,first);struct.pack_into('<I',ent,28,len(raw));img[pos:pos+32]=ent
    return img

if __name__=='__main__':
    if len(sys.argv)!=3:raise SystemExit('usage: make_p4_packages.py BASE OUTPUT (OUTPUT must be absent)')
    source,dest=map(Path,sys.argv[1:]);raw=build(source.read_bytes())
    expected=(ROOT/'tests/p4-packages.sha256').read_text().strip()
    actual=hashlib.sha256(raw).hexdigest().upper()
    if actual!=expected:raise ValueError('derived package disk differs from independent pin')
    with dest.open('xb') as f:f.write(raw)
    print('P4_PACKAGE_DISK_READY',actual)
