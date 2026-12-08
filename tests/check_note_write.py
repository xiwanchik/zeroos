"""Independent fixture and bounded note-write model; not Rust execution."""
from pathlib import Path
import struct,re
r=Path(__file__).resolve().parents[1]
raw=(r/'fixtures/nvme-test.img').read_bytes()
sec=lambda n:raw[n*512:(n+1)*512]
root=sec(193)+sec(194)
assert root[128:139]==b'SAVE    TXT' and root[139]==0x20
assert struct.unpack_from('<HI',root,154)==(100,64) and not any(root[192:])
a=raw[129*512:161*512];b=raw[161*512:193*512]
assert a==b
fat=struct.unpack('<8192H',a)
assert fat[100]>=0xfff8 and 100 not in fat
assert sec(293)==b'empty note'.ljust(64,b' ')+bytes(448)
assert 128<=293<=8127 and 195+100-2==293
# Independent overlay with repeated write, exact sector and unchanged metadata/adjacent data.
over={}
def save(text):
    if not 0<len(text)<=64 or any(not 32<=v<=126 for v in text):return False
    over[293]=text.ljust(64,b' ')+bytes(448);return True
assert not save(b'') and not save(b'x'*65) and not save(b'\x00') and not over
assert save(b'first') and save(b'hello zeroos')
read=lambda n:over.get(n,sec(n))
assert set(over)=={293} and read(293)[:64]==b'hello zeroos'.ljust(64,b' ')
for n in (1,129,161,193,292,294,8190,8192,len(raw)//512-1):assert read(n)==sec(n)
h=2166136261
for v in read(293)[:64]:h=((h^v)*16777619)&0xffffffff
assert h==1510907785
s=(r/'src/nvme.rs').read_text();f=(r/'src/fat16.rs').read_text();t=(r/'src/terminal.rs').read_text()
assert 'write_target:u64::MAX' in s and 'self.with_device_mode(u64::MAX,operation)' in s
assert 'if self.cache.is_some() || !permitted || count!=1' in s and 'self.with_device_mode(NOTE_LBA' in s
w=s[s.index('fn save_note_inner'):]
assert w.index('note_target(disk)')<w.index('disk.write_blocks(NOTE_LBA,1,expected)')<w.index('disk.flush()')<w.index('self.with_device(|disk|')<w.index('v.read("/nvme/SAVE.TXT"')
assert 'if a!=b' in f and 'next==100' in f and 'root[192..]' in f
for n in ('smoke.py','smoke.ps1'):
    x=(r/n).read_text()
    assert all(m in x for m in re.findall(r'"(FILE_SAVE_[A-Z_]+_OK)"',s+t))
    assert '1510907785' in x and 'NOTE TEXT: hello zeroos' in x
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    x=(r/n).read_text();assert x.index('FILE_SAVE_SELF_TEST_OK')<x.index('STORAGE LIVE READ: /nvme/save.txt')<x.index('STORAGE_LIVE_REFRESH_OK')
print('PASS: independent preallocated FAT16 file, mirrored allocation, overwrite/invalid input model, scoped write and VFS reread contract')

assert "else {lba==self.write_target}" in s and "crate::ext2::fixture_write_allowed(lba)" in s
