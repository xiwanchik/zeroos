"""Assemble actual P1 context gates and payload; privilege transitions need QEMU."""
from pathlib import Path
import json,re,subprocess,tempfile
root=Path(__file__).resolve().parents[1]
s=(root/'src/user.rs').read_text();main=(root/'src/main.rs').read_text()
subs={'saved':'kernel_sp','active':'active_context','yielded':'yielded','entry_sp':'entry_sp'}
lines=['.intel_syntax noprefix','.text']
for fn in ('resume_enter','yield_finish'):
    body=re.search(r'fn '+fn+r'\([^)]*\) \{\s*naked_asm!\((.*?)\n\s*\);',s,re.S)[1]
    code=[json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
    for key,val in subs.items():code=[x.replace('{'+key+'}',val) for x in code]
    lines.extend([f'.globl {fn}',f'{fn}:',*code])
lines+=['.data','.p2align 3','kernel_sp: .quad 0','active_context: .quad 0','yielded: .quad 0','entry_sp: .quad 0']
with tempfile.TemporaryDirectory() as td:
    d=Path(td);p=d/'context.S';p.write_text('\n'.join(lines)+'\n')
    for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(d/'context.o')],check=True)
    subprocess.run(['clang','-c',str(root/'src/resume_payload.S'),'-o',str(d/'payload.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'payload.o'),str(d/'payload.bin')],check=True)
    raw=(root/'src/resume_payload.bin').read_bytes();assert raw==(d/'payload.bin').read_bytes() and len(raw)<4096
    symbols=subprocess.check_output(['nm','-n',str(d/'payload.o')],text=True)
    for label,constant in [('resume_after_yield','RESUME_YIELD_RETURN'),('resume_after_exit','RESUME_EXIT_RETURN')]:
        offset=int(re.search(r'^([0-9a-f]+) T '+label+'$',symbols,re.M)[1],16)
        assert offset==int(re.search(constant+r': u64 = (\d+)',s)[1]) and raw[offset-2:offset]==b'\xcd\x80'
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'payload.o')],text=True)
# Explicit frame layout and ABI alignment. Old gates and original tests retained.
assert 15*8+5*8==160 and 14*8==112 and 160%16==0 and 160+512==672
assert '#[repr(C, align(16))]' in s and 'frame: [u64; 20], fx: [u8; 512]' in s
assert 'cmp rax, 24' in s and 'cmp qword ptr [rip + {active}], 0' in s
assert 'resume_enter(ptr)' in s and 'write_volatile(addr_of_mut!(ACTIVE_CONTEXT), 0)' in s
assert 'paging::switch_test_root(old)' in s and 'cpu::restore_user_test_gates()' in s
assert 'c.frame[..14].iter().enumerate()' in s and 'p.space.stack_top - 8' in s
assert 'c.fx[160..168]' in s and 'c.fx[400..408]' in s
assert s.count('execute_inner(Some(&mut ca))')==2 and s.count('execute_inner(Some(&mut cb))')==2
assert 'a.destroy(frames)' in s and 'b.destroy(frames)' in s and 'frames.remaining() != before' in s
assert '        if !unsafe { user::resume_context_self_test' in main
for m in ('USER_CONTEXT_SAVE_OK','USER_CONTEXT_RESUME_OK','USER_CONTEXT_RECLAIM_OK'):
    assert m in s and all(m in (root/p).read_text() for p in ('smoke.ps1','smoke.py'))
print('PASS: context gates COFF/ELF, payload bytes and offsets, layout and diagnostic contract (not runtime)')
