"""Assemble actual AP user entry/return and verify payload and mailbox ownership. No guest execution."""
from pathlib import Path
import re,json,subprocess,tempfile
r=Path(__file__).resolve().parents[1]
s=(r/'src/ap_ring3.rs').read_text(); smp=(r/'src/smp.rs').read_text(); cpu=(r/'src/cpu.rs').read_text()
lines=['.intel_syntax noprefix','.text']
for fn in ('enter','exit','slice_irq','resume'):
    body=re.search(r'fn '+fn+r'\([^)]*\) \{\s*naked_asm!\((.*?)\n\s*\);',s,re.S).group(1)
    code=[json.loads(v) for v in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
    lines.extend([f'.globl ap_{fn}',f'ap_{fn}:',*[v.replace('{base}','base').replace('{records}','records') for v in code]])
lines.extend(['.data','.p2align 6','records: .zero 16384','base: .quad 0'])
with tempfile.TemporaryDirectory() as d:
    p=Path(d)/'ap.s';p.write_text('\n'.join(lines)+'\n')
    for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(Path(d)/'ap.o')],check=True)
    p.write_text('.intel_syntax noprefix\n.text\nmov rax,r9\nxor rax,0x12345678\nmov [rsp-8],rax\nint 0x80\nud2\n')
    subprocess.run(['clang','-c',str(p),'-o',str(Path(d)/'ap.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(Path(d)/'ap.o'),str(Path(d)/'payload.bin')],check=True)
    payload=bytes(int(v,16) for v in re.search(r'const PAYLOAD: &\[u8\] = &\[(.*?)\]',s)[1].split(','))
    assert payload==(Path(d)/'payload.bin').read_bytes() and payload[14:]==b'\xcd\x80\x0f\x0b'
assert 'size_of::<Exit>() == 64' in s and 'shl rdx, 6' in s and 'cmp qword ptr [rsp + 8], 0x33' in s
assert 'handler==top-40' in s and 'paging::current_cr3()!=old' in s and 'before!=after' in s
assert s.index('paging::switch_test_root(root)')<s.index('enter(entry,stack,record,seed,flags)')<s.index('paging::switch_test_root(old)')<s.index('set_ap_user_gate(index-1,None)')
assert 'handler.unwrap_or(ap_fatal)' in cpu and 'gate.attr = 0xee' in cpu
probe=smp.split('pub(crate) struct RuntimeProbe',1)[1].split('// Each directed IPI',1)[0]
assert probe.index('ap_ring3::prepare')<probe.index('post(slot,rate,base,seq)')<probe.index('slot.completed.load(Ordering::Acquire)==seq')<probe.index('ap_ring3::reclaim')<probe.index('free.checked_add(pages)!=Some(frames.remaining())')
assert 'read_volatile((space.stack_phys+4088)' in s
for text in ((r/'smoke.ps1').read_text(),(r/'smoke.py').read_text()):
    assert 'SMP RUNTIME AP RING3 EXITS:' in text and 'SMP_RUNTIME_AP_RING3_OK' in text
print('PASS: actual AP entry/exit COFF/ELF and payload bytes, local CPL3 frame, root lifetime and host evidence (static)')
