"""Assemble the actual waitpid fixture; compare to the VFS embedded bytes."""
from pathlib import Path
import re, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
src=(r/'src/vfs.rs').read_text()
expected=bytes(int(x,16) for x in re.findall(r'0x[0-9a-f]{2}',src.split('const WAIT_CODE:[u8;86]=[')[1].split('];')[0]))
with tempfile.TemporaryDirectory() as d:
    o=Path(d)/'wait.o'
    b=Path(d)/'wait.bin'
    subprocess.run(['clang','-target','x86_64-unknown-linux-gnu','-c',str(r/'tests/ap_wait_payload.S'),'-o',str(o)],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(o),str(b)],check=True)
    assert b.read_bytes()==expected and len(expected)==86
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(o)],text=True)
print('AP wait payload byte check OK')
