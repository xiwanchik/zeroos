"""Check actual CPU-bound AVX timer payload bytes and symbol offsets (not runtime)."""
from pathlib import Path
import re, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
s=(r/'src/user.rs').read_text()
with tempfile.TemporaryDirectory() as td:
    d=Path(td)
    subprocess.run(['clang','-c',str(r/'tests/user_xstate_timer_payload.S'),'-o',str(d/'p.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'p.o'),str(d/'p.bin')],check=True)
    expected=bytes(int(v.strip(),0) for v in re.search(r'const USER_XSTATE_TIMER_PAYLOAD: &\[u8\] = &\[([^]]+)\]',s)[1].split(','))
    assert expected==(d/'p.bin').read_bytes() and len(expected)==62
    nm=subprocess.check_output(['nm','-n',str(d/'p.o')],text=True)
    for symbol,constant in [('timer_loop','XSTATE_TIMER_LOOP'),('timer_fail','XSTATE_TIMER_FAIL')]:
        assert int(re.search(r'^([0-9a-f]+) T '+symbol+'$',nm,re.M)[1],16)==int(re.search(constant+r':u64=(\d+)',s)[1])
    dis=subprocess.check_output(['objdump','-d',str(d/'p.o')],text=True)
    assert not re.search(r'\b(int|syscall|sysenter|hlt|cli|sti)\b',dis)
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'p.o')],text=True)
print('PASS: actual AVX timer payload assembly/offsets (not runtime)')
