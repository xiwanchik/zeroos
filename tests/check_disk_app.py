"""Validate file on disk and independent ELF compilation; not a kernel runtime test."""
from pathlib import Path
import os, struct, subprocess, tempfile
root=Path(__file__).resolve().parents[1]
raw=(root/'fixtures/read-test.img').read_bytes(); base=128*512
entry=base+65*512+3*32
assert raw[entry:entry+11]==b'DISKAPP ELF'
c,size=struct.unpack_from('<HI',raw,entry+26)
chain=[]; data=bytearray()
while len(data)<size:
    assert 2<=c<0xfff0 and c not in chain
    chain.append(c); off=base+(67+c-2)*512; data.extend(raw[off:off+512])
    c=struct.unpack_from('<H',raw,base+512+c*2)[0]
assert c>=0xfff8 and chain==list(range(10,30,2)) and size==4784
assert raw[base+512:base+33*512]==raw[base+33*512:base+65*512]
app=bytes(data[:size]); assert app==(root/'apps/diskapp.elf').read_bytes()
with tempfile.TemporaryDirectory() as td:
    obj=Path(td)/'diskapp.o'; elf=Path(td)/'diskapp.elf'
    subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(root/'apps/diskapp.S'),'-o',str(obj)],check=True)
    subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(root/'apps/hello.ld'),str(obj),'-o',str(elf)],check=True)
    assert elf.read_bytes()==app
assert app[:9]==b'\x7fELF\x02\x01\x01\x00\x00'
assert struct.unpack_from('<Q',app,24)[0]==0x400000000010
assert struct.unpack_from('<IIQQQQQQ',app,64)==(1,5,4096,0x400000000000,0x400000000000,107,144,4096)
assert b'Hello from NVMe FAT16!\r\n' in app
assert all('diskapp.elf' not in p.read_text() for p in (root/'src').glob('*.rs'))
markers=('DISK_APP_READ_SELF_TEST_OK','DISK APP BYTES: 4784','DISK_APP_ELF_SELF_TEST_OK','Hello from NVMe FAT16!','DISK_APP_EXECUTION_SELF_TEST_OK','DISK_APP_RECLAIM_SELF_TEST_OK','DISK_APP_SELF_TEST_OK')
for m in markers:
    for name in ('smoke.py','smoke.ps1'): assert m in (root/name).read_text(),(m,name)
print('PASS: independent ELF, 10 fragmented clusters, 4784 exact bytes, not embedded in kernel, marker agreement')
