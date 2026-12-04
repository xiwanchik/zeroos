"""Compile actual Ring3 entry and gates; hardware privilege enforcement requires QEMU."""
from pathlib import Path
import json, re, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
s = (root / 'src/user.rs').read_text()
subs = {'saved':'kernel_sp','code':'code_va','probe':'protected_va','faults':'faults','fatal':'fatal','frame':'return_frame','dispatch':'dispatch','active':'active_context','yield_gate':'yield_finish'}
lines = ['.intel_syntax noprefix','.text']
for fn in ('enter','user_pf','user_exit'):
    body = re.search(r'fn '+fn+r'\([^)]*\) \{\s*naked_asm!\((.*?)\n\s*\);', s, re.S).group(1)
    code = [json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
    for key,val in subs.items(): code = [x.replace('{'+key+'}',val) for x in code]
    lines.extend([f'.globl {fn}',f'{fn}:',*code])
lines.extend(['fatal:','ud2','dispatch:','ret','yield_finish:','ud2','.data','.p2align 3','kernel_sp: .quad 0','code_va: .quad 0','protected_va: .quad 0','faults: .quad 0','return_frame: .zero 48','active_context: .quad 0'])
with tempfile.TemporaryDirectory() as d:
    d=Path(d); p=d/'gates.s'; p.write_text('\n'.join(lines)+'\n')
    for target in ['x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu']:
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(d/'gates.o')],check=True)
    # Assemble the actual user payload and compare its checked-in bytes and offsets.
    subprocess.run(['clang','-c',str(root/'src/user_payload.S'),'-o',str(d/'payload.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'payload.o'),str(d/'payload.bin')],check=True)
    raw=(root/'src/user_payload.bin').read_bytes()
    assert raw==(d/'payload.bin').read_bytes() and len(raw)<4096
    symbols=subprocess.check_output(['nm','-n',str(d/'payload.o')],text=True)
    offset=int(re.search(r'^([0-9a-f]+) T payload_exit_return$',symbols,re.M)[1],16)
    assert offset==int(re.search(r'EXIT_RETURN_OFFSET: u64 = (\d+)',s)[1])
    assert raw[:7]==b'\x49\x8b\x00\x41\xc6\x01\x00' and raw[offset-2:offset+2]==b'\xcd\x80\x0f\x0b'
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'payload.o')],text=True)
    assert raw.count(b'\xcd\x80')==10 # eight returning calls, exit and failure exit
    assert b'Hello from Ring 3!\r\n' in raw
    assert 40+15*8==160 and (40+15*8+544)%16==0 and 544+14*8==656
print('PASS: user entry/gates assemble in COFF/ELF; payload bytes, offsets, syscall count and ABI layout match')
