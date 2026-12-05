"""Static source/assembly checks; actual exception delivery requires QEMU."""
from pathlib import Path
import os, re, json, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
u=(r/'src/user.rs').read_text(); c=(r/'src/cpu.rs').read_text()
rows=re.findall(r'process_extra_fault!\((\w+), (\d+), (\w+)\);',u)
assert [int(v) for _,v,_ in rows]==[1,3,4,5,7,10,11,12,16,17,19]
assert {int(v) for _,v,e in rows if e=='error'}=={10,11,12,17}
for name,v,e in rows:
 assert name in u.split('cpu::install_extra_process_gates([',1)[1].split(']);',1)[0]
assert 'if vector == 3 { gate.attr = 0xee; }' in c
assert 'if vector == 3 { breakpoint } else { unexpected }' in c
assert 'configure_user_abi()' in c and 'USER_UNSUPPORTED_CR4' in c and 'write_msr(0xc0000080, efer & !1)' in c
assert 'write_msr(0x174, 0)' in c
macro=u.split('macro_rules! process_extra_fault',1)[1].split('process_extra_fault!(process_db',1)[0]
lines=['.intel_syntax noprefix','.text']
for name,v,e in rows:
 body=macro.split('$vector:expr, '+e,1)[1].split('naked_asm!(',1)[1].split('vector = const',1)[0]
 asm=[json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
 assert asm[0]==f'cmp qword ptr [rsp + {16 if e=="error" else 8}], 0x33'
 lines.extend([name+':',*(x.replace('{vector}',v).replace('{finish}','finish').replace('{fatal}','fatal') for x in asm)])
lines+=['finish:','ud2','fatal:','ud2']
with tempfile.TemporaryDirectory() as td:
 p=Path(td); (p/'g.s').write_text('\n'.join(lines)+'\n')
 for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
  subprocess.run(['clang','--target='+target,'-c',str(p/'g.s'),'-o',str(p/'g.o')],check=True)
 subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/'apps/abi_probe.S'),'-o',str(p/'p.o')],check=True)
 subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(r/'apps/hello.ld'),str(p/'p.o'),'-o',str(p/'p.elf')],check=True)
 assert (p/'p.elf').read_bytes()==(r/'apps/abi_probe.elf').read_bytes()
 (p/'g.s').write_text('.intel_syntax noprefix\n.text\npushfq\nor qword ptr [rsp], 0x100\npopfq\nnop\nint3\n')
 subprocess.run(['clang','-c',str(p/'g.s'),'-o',str(p/'g.o')],check=True)
 subprocess.run(['objcopy','-O','binary','-j','.text',str(p/'g.o'),str(p/'g.bin')],check=True)
 assert (p/'g.bin').read_bytes()==bytes.fromhex('9c 48 81 0c 24 00 01 00 00 9d 90 cc')
f=u.split('pub fn task_qualification_self_test',1)[1].split('// Diagnostic-only stress',1)[0]
assert 'table.spawn_elf' in f and 'table.dispatch()' in f and 'exit_status != Some(77)' in f
assert 'PROCESS_FAULT))[0] } != vector' in f and 'frames.audit_allocated() != Some(allocated)' in f
for m in ('TASK_QUAL_FAULT_CONTAINMENT_OK','TASK_QUAL_SYSCALL_BOUNDS_OK','TASK_QUAL_RECLAIM_OK'):
 assert m in f and m in (r/'smoke.py').read_text() and m in (r/'smoke.ps1').read_text().split('$forbidden = @(',1)[1].split(')',1)[0]
print('PASS: extra exception gate assembly, ABI probe ELF reproducibility, policy and gate wiring (not VM execution)')
