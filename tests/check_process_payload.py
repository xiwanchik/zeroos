"""Verify the exact bytes and ABI offsets of the embedded lifecycle payload."""
from pathlib import Path
import subprocess, tempfile, re
root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as d:
    d=Path(d)
    subprocess.run(['clang','-c',str(root/'src/process_payload.S'),'-o',str(d/'process.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'process.o'),str(d/'process.bin')],check=True)
    raw=(root/'src/process_payload.bin').read_bytes()
    assert raw==(d/'process.bin').read_bytes() and len(raw)<4096
    symbols=subprocess.check_output(['nm','-n',str(d/'process.o')],text=True)
    offset=int(re.search(r'^([0-9a-f]+) T process_exit_return$',symbols,re.M)[1],16)
    assert offset==int(re.search(r'PROCESS_EXIT_RETURN: u64 = (\d+)',(root/'src/user.rs').read_text())[1])
    assert raw[offset-2:offset+2]==b'\xcd\x80\x0f\x0b'
    assert raw.count(b'\xcd\x80')==3
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'process.o')],text=True)
print('PASS: process payload bytes, exit offset and ABI match')
