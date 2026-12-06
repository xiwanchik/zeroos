"""Assemble the actual runtime ELF AVX payload, compare machine code and offsets."""
from pathlib import Path
import re, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
s=(r/'src/user.rs').read_text()
with tempfile.TemporaryDirectory() as td:
    d=Path(td)
    subprocess.run(['clang','-c',str(r/'tests/runtime_elf_xstate_payload.S'),'-o',str(d/'p.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'p.o'),str(d/'p.bin')],check=True)
    expected=bytes(int(v,0) for v in re.search(r'const RUNTIME_XSTATE_ELF_CODE:&\[u8\]=&\[([^\]]+)\]',s)[1].split(','))
    assert expected==(d/'p.bin').read_bytes() and len(expected)==328
    nm=subprocess.check_output(['nm','-n',str(d/'p.o')],text=True)
    for symbol,constant in [('after_yield','RUNTIME_XSTATE_YIELD'),('exit_gate','RUNTIME_XSTATE_EXIT_GATE'),('after_exit','RUNTIME_XSTATE_EXIT')]:
        assert int(re.search(r'^([0-9a-f]+) T '+symbol+'$',nm,re.M)[1],16)==int(re.search(constant+r':u64=(\d+)',s)[1])
    assert expected[315:317]==b'\xcd\x80'
    dis=subprocess.check_output(['objdump','-d',str(d/'p.o')],text=True)
    for i in range(16):
        assert re.search(r'vmovdqu\s+%ymm'+str(i)+r',',dis)
    assert 'fnstcw' in dis and 'stmxcsr' in dis
    assert 'cmpq' in dis and 'vptest' not in dis
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'p.o')],text=True)
print('PASS: runtime ELF AVX payload assembly/offsets (not runtime)')
