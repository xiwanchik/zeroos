"""Independent FAT32 image and integration verification; not Rust execution."""
from pathlib import Path
import struct,re
r=Path(__file__).resolve().parents[1]
old=(r/'fixtures/read-test.img').read_bytes(); image=(r/'fixtures/nvme-test.img').read_bytes()
assert image[2*512:64*512]==old[2*512:64*512] and image[96*512:8189*512]==old[96*512:8189*512] and image[8190*512:8191*512]==old[8190*512:8191*512] and image[8189*512:8190*512]==bytes((i*13+0x71)&255 for i in range(512)) and image[8191*512:8192*512]==bytes((i*19+0xb3)&255 for i in range(512)) and len(image)==143905*512
b=image[len(old):78192*512]; u16=lambda p:struct.unpack_from('<H',b,p)[0]; u32=lambda p:struct.unpack_from('<I',b,p)[0]
assert b[510:512]==b'\x55\xaa' and b[:512]==b[6*512:7*512]
assert (u16(11),b[13],u16(14),b[16],u16(17),u16(19),u16(22),u32(32),u32(36),u32(44))==(512,1,32,2,0,0,0,70000,550,2)
assert u32(512)==0x41615252 and u32(512+484)==0x61417272
assert b[32*512:582*512]==b[582*512:1132*512]
clusters=70000-1132;assert clusters==68868 and 65525<=clusters<0xffffff0 and 550*128>=clusters+2
next_c=lambda c:u32(32*512+c*4)&0xfffffff
cluster=lambda c:b[(1132+c-2)*512:(1133+c-2)*512]
def chain(c):
 seen=set()
 while c<0xffffff8:
  assert 2<=c<clusters+2 and c not in seen
  seen.add(c);yield c;c=next_c(c)
assert list(chain(2))==[2,7] and list(chain(65537))==[65537,9]
entries=[]
for c in chain(2):
 for i in range(0,512,32):
  e=cluster(c)[i:i+32]
  if not e[0]:break
  if e[0]!=0xe5 and not e[11]&0x18:entries.append(e)
assert [e[:11] for e in entries]==[b'HELLO   TXT',b'EMPTY   TXT',b'BAD     BIN']
assert struct.unpack_from('<H',entries[0],20)[0]==1 and struct.unpack_from('<H',entries[0],26)[0]==1
assert [struct.unpack_from('<I',e,28)[0] for e in entries]==[900,0,512]
assert (cluster(65537)+cluster(9))[:900]==bytes((i*29+7)&255 for i in range(900))
try:list(chain(10))
except AssertionError:pass
else:raise AssertionError('cycle accepted')
s=(r/'src/fat32.rs').read_text();assert 'impl<B:Backend> Filesystem for Fat32' in s and 'vfs.read("/fat32/hello.txt"' in s
assert 'crate::fat32::self_test(&mut dev)' in (r/'src/nvme.rs').read_text()
assert "'nvme-ext2-test.img'" in (r/'firmware.ps1').read_text() and 'fixtures/$nvmeFixture' in (r/'firmware.ps1').read_text() and 'fixtures/nvme-ext2-test.img' in (r/'run.sh').read_text() and 'fixtures/nvme-ext2-test.img' in (r/'smoke.py').read_text()
for m in re.findall(r'"(FAT32_[A-Z_]+_OK|FAT32 FILE BYTES: 900)"',s):
 assert all(m in (r/p).read_text() for p in ['smoke.py','smoke.ps1'])
print('PASS: independent FAT32 fixture, FAT copies, root chain, 28-bit entries, fragmented file, cycle and VFS integration (model/static)')
