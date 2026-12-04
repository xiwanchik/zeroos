"""Compile actual IRQ assembly and worker, check scheduler contract. Not guest execution."""
from pathlib import Path
import json,re,subprocess,tempfile
r=Path(__file__).resolve().parents[1]
u=(r/'src/user.rs').read_text(); t=(r/'src/timer.rs').read_text(); term=(r/'src/terminal.rs').read_text()
body=re.search(r'fn user_timer_irq\(\) \{\s*naked_asm!\((.*?)\n\s*\);',u,re.S)[1]
code=[json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
for name in ('active','yielded','saved','entry_sp','base'): code=[x.replace('{'+name+'}',name) for x in code]
with tempfile.TemporaryDirectory() as td:
 d=Path(td); p=d/'irq.S';p.write_text('\n'.join(['.intel_syntax noprefix','.text','.globl user_timer_irq','user_timer_irq:',*code,'.data','.p2align 3',*(name+': .quad 0' for name in ('active','yielded','saved','entry_sp','base'))])+'\n')
 for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
  subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(d/'irq.o')],check=True)
 subprocess.run(['clang','-c',str(r/'src/timer_payload.S'),'-o',str(d/'payload.o')],check=True)
 subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'payload.o'),str(d/'payload.bin')],check=True)
 assert (d/'payload.bin').read_bytes()==(r/'src/timer_payload.bin').read_bytes()
 assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'payload.o')],text=True)
 dis=subprocess.check_output(['objdump','-d',str(d/'payload.o')],text=True)
 assert not re.search(r'\b(int|syscall|sysenter|hlt|cli|sti)\b',dis)
 assert 'ud2' in dis and 'fstl' in dis
assert sum(x.startswith('push ') for x in code)==15
assert 'mov qword ptr [rsp + 112], 0' not in code
assert 'fxsave64 [rdi + 160]' in code and 'rep movsq' in code and 'fxrstor64 [rsp]' in code
assert code.index('fxsave64 [rdi + 160]')<code.index('mov dword ptr [rax + 0xb0], 0')<code.index('mov rsp, [rip + saved]')
assert 'wrmsr' in code and 'cmp qword ptr [rsp + 8], 0x33' in code
one=t.split('fn start_user_slice')[1].split('fn stop_preempt')[0]
assert 'PERIODIC' not in one and 'apic.write(INITIAL, CAL_RELOAD)' in one
assert u.index('start_user_slice(user_timer_irq)')<u.index('resume_enter(ptr)')<u.index('if timed { crate::timer::stop_preempt(); }')
assert 'c.frame[17] |= 0x200' in u and 'if self.timed { 0x202 } else { 2 }' in u
assert 'let scheduled = tasks.auto_slice();' in term and 'if !raw_input && !scheduled { idle.wait(); }' in term
assert 't.progress_slices < 2' in u and 'for i in 0..8' in u
assert 'task_timer_self_test(&mut frames)' in (r/'src/main.rs').read_text()
for m in ('TASK_TIMER_PREEMPT_OK','TASK_TIMER_PROGRESS_OK','TASK_TIMER_RECLAIM_OK'):
 assert m in u and m in (r/'smoke.ps1').read_text() and m in (r/'smoke.py').read_text()
assert 'Test-TimedTasks 1003 1004 2' in (r/'qmp-input.ps1').read_text()
assert 'Test-TimedTasks 1004 1005 3' in (r/'qmp-input.ps1').read_text()
print('PASS: actual timer IRQ COFF/ELF assembly, relocation-free CPU-bound worker, save/EOI/restore order, one-shot scheduling contract (not runtime)')
