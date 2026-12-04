"""Independent GPT fixture and corruption checks (not execution of the Rust parser)."""
from pathlib import Path
import struct,zlib,uuid,re
r=Path(__file__).resolve().parents[1]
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
s=(r/'src/gpt.rs').read_text();n=(r/'src/nvme.rs').read_text();v=(r/'src/vfs.rs').read_text()
assert 'self.disk.read_blocks(self.part.first.checked_add(lba)' in s and 'crate::gpt::volume(&mut dev,part)' in n and 'Fat16::mount_at(dev,0)' in v
for marker in re.findall(r'"(GPT_[A-Z_]+_OK|GPT PARTITIONS: 4)"',s):
    assert all(marker in (r/name).read_text() for name in ('smoke.py','smoke.ps1'))
print('PASS: independent GPT PMBR, primary/backup CRC32, ranges, overlap, preserved FAT volumes and partition/VFS wiring (fixture/model/static)')
