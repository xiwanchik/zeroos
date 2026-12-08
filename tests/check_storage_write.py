"""Independent scratch layout, command model and host snapshot contract; no Rust execution."""
from pathlib import Path
import struct, zlib, re
r=Path(__file__).resolve().parents[1]
raw=(r/'fixtures/nvme-test.img').read_bytes()
sec=lambda n:raw[n*512:(n+1)*512]
lba=8190
for n,m,s in [(lba-1,13,0x71),(lba+1,19,0xb3)]:
    assert sec(n)==bytes((i*m+s)&255 for i in range(512))
assert sec(lba)==bytes(512)
for header in [sec(1),sec(len(raw)//512-1)]:
    first,last=struct.unpack_from('<QQ',header,40)
    arr,count,size,crc=struct.unpack_from('<QIII',header,72)
    table=raw[arr*512:arr*512+count*size]
    assert zlib.crc32(table)==crc
    assert first<=lba-1<lba+1<=last
    for i in range(count):
        entry=table[i*size:(i+1)*size]
        if any(entry[:16]):
            a,b=struct.unpack_from('<QQ',entry,32)
            assert b<lba-1 or a>lba+1
    assert not arr<=lba<arr+count*size//512
# Model one-block NVM Write + FUA and Flush, including no PRP for flush.
cmd=[0]*16;cmd[0]=1;cmd[1]=1;cmd[6]=0x12345000;cmd[10]=lba;cmd[12]=1<<30
b=struct.pack('<16I',*cmd)
assert len(b)==64 and struct.unpack_from('<Q',b,40)[0]==lba and struct.unpack_from('<I',b,48)[0]==0x40000000
flush=struct.pack('<16I',0,1,*([0]*14));assert flush[4:8]==b'\1\0\0\0' and not any(flush[8:])
a=bytes((i*37+0x53)&255 for i in range(512)); b=bytes((i*37+0xb9)&255 for i in range(512));assert a!=b and a!=sec(lba)
h=2166136261
for v in a:h=((h^v)*16777619)&0xffffffff
assert h==127087045
# Model snapshot (in-memory overlay); untouched sectors retain original bytes.
overlay={lba:a}; read=lambda n:overlay.get(n,sec(n))
assert read(lba)==a and read(lba-1)==sec(lba-1) and read(lba+1)==sec(lba+1)
assert read(1)==sec(1) and read(8192)==sec(8192)
s=(r/'src/nvme.rs').read_text();g=(r/'src/gpt.rs').read_text();block=(r/'src/block.rs').read_text()
assert 'if self.cache.is_some() || !permitted || count!=1' in s and 'command(1,1,self.data,lba as u32,(lba>>32) as u32,1<<30)' in s
assert 'command(0,1,0,0,0,0)' in s and 'pub trait WriteBackend: Backend' in block
assert 'impl WriteBackend' not in g and 't.len==EXPECTED.len()' in g and 'fixture_layout(&t)' in g[g.index('pub fn scratch_allowed'):]
w=s[s.index('fn write_check_inner'):s.index('pub fn save_note')]
assert w.index('scratch_allowed')<w.index('scratch_guards')<w.index('STORAGE_WRITE_BOUNDS_OK')<w.index('disk.write_blocks(SCRATCH_LBA,1,&next)')<w.index('disk.flush()')<w.rindex('self.with_device')<w.index('actual!=expected')<w.index('STORAGE_WRITE_GUARDS_OK')
for n in ('smoke.py','smoke.ps1'):
    t=(r/n).read_text();assert 'NVME_BACKING_SHA256_OK' in t and '127087045' in t
    for m in re.findall(r'"(STORAGE_WRITE_[A-Z_]+_OK)"',s):assert m in t
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    t=(r/n).read_text()
    if n=='qmp-input.ps1': t=t.split('if ($BenchmarkOnly)',1)[1]
    assert t.index('STORAGE_WRITE_SELF_TEST_OK')<t.index('STORAGE LIVE READ: /nvme/hello.txt')
print('PASS: scratch gap, both GPT copies, guard sectors, Write/FUA/Flush layout, checksum, snapshot and regression contract (model/static only)')

assert "else {lba==self.write_target}" in s and "crate::ext2::fixture_write_allowed(lba)" in s
