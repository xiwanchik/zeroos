"""Independent GPT fixture and corruption checks (not execution of the Rust parser)."""
from pathlib import Path
import struct,zlib,uuid,re
r=Path(__file__).resolve().parents[1]
from prepare_ext2_nvme_fixture import prepare
prepare(r)
raw=(r/'fixtures/nvme-test.img').read_bytes(); blocks=len(raw)//512
assert blocks==143905
sec=lambda n:raw[n*512:(n+1)*512]
m=sec(0);assert m[510:]==b'\x55\xaa' and m[450]==0xee and struct.unpack_from('<II',m,454)==(1,blocks-1) and not any(m[462:510])
def header(h,here):
    assert h[:8]==b'EFI PART' and struct.unpack_from('<II',h,8)==(0x10000,92)
    expected=struct.unpack_from('<I',h,16)[0]; tmp=bytearray(h[:92]);tmp[16:20]=bytes(4)
    assert zlib.crc32(tmp)==expected
    current,other,first,last=struct.unpack_from('<QQQQ',h,24);table,count,size,crc=struct.unpack_from('<QIII',h,72)
    assert current==here and other==(blocks-1 if here==1 else 1) and 34<=first<=last<blocks-1 and count==128 and size==128
    assert (2<=table and table+32<=first) if here==1 else (last<table and table+32<=here)
    return first,last,h[56:72],table,count,size,crc
def entries(h,arr):
    first,last,_,_,count,size,crc=h;assert len(arr)==count*size and zlib.crc32(arr)==crc
    parts=[];ids=set()
    for i in range(count):
        e=bytes(arr[i*size:(i+1)*size])
        if not any(e[:16]):continue
        a,b=struct.unpack_from('<QQ',e,32);assert first<=a<=b<=last and any(e[16:32]) and e[16:32] not in ids
        assert all(b<x or a>y for x,y,_ in parts)
        ids.add(e[16:32]);parts.append((a,b,uuid.UUID(bytes_le=e[:16])))
    return parts
p=header(sec(1),1);q=header(sec(blocks-1),blocks-1)
assert p[:3]+p[4:]==q[:3]+q[4:] and p[3]==64 and q[3]==143872
arr=raw[p[3]*512:(p[3]+32)*512];backup=raw[q[3]*512:(q[3]+32)*512];assert arr==backup
basic=uuid.UUID('EBD0A0A2-B9E5-4433-87C0-68B6B72699C7');assert entries(p,arr)==[(128,8127,basic),(8192,78191,basic),(78208,110975,basic),(111104,143871,basic)]
assert sec(128)[510:]==sec(8192)[510:]==b'\x55\xaa'
assert struct.unpack_from('<H',sec(128),19)[0]==8000 and struct.unpack_from('<I',sec(8192),32)[0]==70000
# Corrupt header, corrupt array, and overlapping entries with a recomputed CRC.
def rejects(fn,*args):
    try:fn(*args)
    except AssertionError:return
    raise AssertionError('malformed GPT accepted')
bad=bytearray(sec(1));bad[56]^=1;rejects(header,bad,1)
bad=bytearray(arr);bad[128+32]^=1;rejects(entries,p,bad)
struct.pack_into('<Q',bad,128+32,8127);rejects(entries,p[:-1]+(zlib.crc32(bad),),bad)
struct.pack_into('<QQ',bad,128+32,8192,143872);rejects(entries,p[:-1]+(zlib.crc32(bad),),bad)
# Independently verify extended five-partition image and every preserved byte.
original=raw;raw=(r/'fixtures/nvme-ext2-test.img').read_bytes();blocks=len(raw)//512;assert blocks==145953
m=sec(0);assert struct.unpack_from('<II',m,454)==(1,blocks-1) and m[450]==0xee and m[510:]==b'\x55\xaa'
p=header(sec(1),1);q=header(sec(blocks-1),blocks-1)
assert p[:3]+p[4:]==q[:3]+q[4:] and p[3]==64 and q[3]==145920 and p[1]==145919
arr=raw[p[3]*512:(p[3]+32)*512];backup=raw[q[3]*512:(q[3]+32)*512];assert arr==backup
linux=uuid.UUID('0fc63daf-8483-4772-8e79-3d69d8477de4')
assert entries(p,arr)==[(128,8127,basic),(8192,78191,basic),(78208,110975,basic),(111104,143871,basic),(143872,145919,linux)]
bad=bytearray(arr);struct.pack_into('<Q',bad,4*128+32,143871);rejects(entries,p[:-1]+(zlib.crc32(bad),),bad)
bad=bytearray(arr);bad[4*128+16:4*128+32]=arr[16:32];rejects(entries,p[:-1]+(zlib.crc32(bad),),bad)
from make_ext2_nvme_indirect import build as build_previous
import gzip
assert gzip.decompress((r/'tests/nvme-ext2-p3.9e.img.gz').read_bytes())==build_previous()
from make_ext2_nvme_groups import build as build_groups
assert gzip.decompress((r/'tests/nvme-ext2-p3.9g.img.gz').read_bytes())==build_groups()
from make_ext2_nvme_nested import build as build_nested
assert gzip.decompress((r/'tests/nvme-ext2-p3.9i.img.gz').read_bytes())==build_nested()
from make_ext2_nvme_bulk import build as build_bulk
assert gzip.decompress((r/'tests/nvme-ext2-p3.9j.img.gz').read_bytes())==build_bulk()
from make_ext2_nvme_sparse import build as build_sparse
assert gzip.decompress((r/'tests/nvme-ext2-p3.9k.img.gz').read_bytes())==build_sparse()
from make_ext2_nvme_double import build
assert raw==build()
assert raw[143872*512:145920*512] != (r/'tests/ext2-external.img').read_bytes()
# Restore only explicitly changed PMBR / primary GPT bytes before comparing old data region.
restored=bytearray(raw[:143872*512]);allowed=[(458,462),(512+16,512+20),(512+32,512+40),(512+48,512+56),(512+88,512+92),(64*512+512,64*512+640)]
for a,b in allowed:restored[a:b]=original[a:b]
assert restored==original[:143872*512]
assert arr[:512]==original[64*512:64*512+512] and arr[640:]==original[64*512+640:96*512]
# Previous accepted derived image and original remain byte-pinned.
import hashlib,json,gzip
pins=json.loads((r/'tests/p03-baseline.json').read_text())['fixtures']
assert hashlib.sha256(original).hexdigest().upper()==pins['nvme-test.img']
assert hashlib.sha256(raw).hexdigest().upper()==pins['nvme-ext2-test.img']
assert hashlib.sha256(gzip.decompress((r/'tests/nvme-ext2-p3.9b.img.gz').read_bytes())).hexdigest().upper()=='1C8F221CD5D2E97E8429C28ACD39B0A186D6EF4257AF83063B63F316092CF04B'
s=(r/'src/gpt.rs').read_text();n=(r/'src/nvme.rs').read_text();v=(r/'src/vfs.rs').read_text()
assert 'self.disk.read_blocks(self.part.first.checked_add(lba)' in s and 'crate::gpt::volume(&mut dev,part)' in n and 'Fat16::mount_at(dev,0)' in v
for marker in re.findall(r'"(GPT_[A-Z_]+_OK|GPT PARTITIONS: 5)"',s):
    assert all(marker in (r/name).read_text() for name in ('smoke.py','smoke.ps1'))
print('PASS: independent GPT PMBR, primary/backup CRC32, ranges, overlap, preserved FAT volumes and partition/VFS wiring (fixture/model/static)')

# Preserve P3.9c and prove the correction changes only its unsupported group hint.
old=gzip.decompress((r/'tests/nvme-ext2-p3.9c.img.gz').read_bytes())
assert hashlib.sha256(old).hexdigest().upper()=='C508AEEB17A281529A5A0B6C844530436876242B623FF1C9A3586A173FE56F79'
new=gzip.decompress((r/'tests/nvme-ext2-p3.9c-fix1.img.gz').read_bytes());off=143872*512+4124
assert old[off]==21 and new[off]==0 and old[:off]==new[:off] and old[off+1:]==new[off+1:]
