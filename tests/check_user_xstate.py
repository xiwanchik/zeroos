"""Assemble the actual user AVX payload and compare checked-in bytes."""
from pathlib import Path
import re, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
s=(r/'src/user.rs').read_text()
with tempfile.TemporaryDirectory() as td:
    d=Path(td)
    subprocess.run(['clang','-c',str(r/'tests/user_xstate_payload.S'),'-o',str(d/'p.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'p.o'),str(d/'p.bin')],check=True)
    expected=bytes(int(v.strip(),0) for v in re.search(r'const USER_XSTATE_PAYLOAD: &\[u8\] = &\[([^]]+)\]',s)[1].split(','))
    assert expected==(d/'p.bin').read_bytes() and len(expected)==84
    assert expected[38:40]==expected[53:55]==b'\xcd\x80'
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'p.o')],text=True)
print('PASS: user AVX payload assembly/offsets (not runtime)')
