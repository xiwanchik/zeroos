"""AP CPL3 timer frame, actual assembled payload and host evidence (static only)."""
from pathlib import Path
import re, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
a=(r/'src/ap_ring3.rs').read_text(); t=(r/'src/timer.rs').read_text(); s=(r/'src/smp.rs').read_text()
payload='''
.intel_syntax noprefix
.text
mov r10,r9
movq xmm0,r9
movq xmm15,r9
loop_start:
cmp r9,r10
jne fail
movq rax,xmm0
cmp rax,r9
jne fail
movq rax,xmm15
cmp rax,r9
jne fail
inc qword ptr [rsp-24]
cmp qword ptr [rsp-16],0
je loop_start
inc qword ptr [rsp-24]
mov rax,r9
xor rax,0x12345678
mov [rsp-8],rax
int 0x80
fail:
ud2
'''
with tempfile.TemporaryDirectory() as d:
    p=Path(d)/'probe.S'; p.write_text(payload)
    subprocess.run(['clang','-c',str(p),'-o',str(Path(d)/'probe.o')],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(Path(d)/'probe.o'),str(Path(d)/'probe.bin')],check=True)
    b=bytes(int(v,16) for v in re.search(r'const SLICE_PAYLOAD: &\[u8\] = &\[(.*?)\]',a)[1].split(','))
    assert b==(Path(d)/'probe.bin').read_bytes()
    offset=int(re.search(r'const SLICE_EXIT_OFFSET: u64 = (0x[0-9a-f]+)',a)[1],16)
    assert b[offset-2:]==b'\xcd\x80\x0f\x0b'
irq=a.split('fn slice_irq()',1)[1].split('fn resume(',1)[0]
resume=a.split('fn resume(',1)[1].split('pub(crate) unsafe fn run(',1)[0]
pushes=re.findall(r'"push (r\w+)"',irq.split('"sub rsp, 512"')[0]); pops=re.findall(r'"pop (r\w+)"',resume.split('"mov rsp, rdx"')[1]); assert len(pushes)==15 and pops==pushes[::-1]
assert '512 + 15*8 + 5*8' in a and 'fxsave64 [rsp]' in irq and 'fxrstor64 [rsp]' in resume
assert irq.index('cmp qword ptr [rsp + 8], 0x33')<irq.index('fxsave64')<irq.index('mov [r11 + 8], rsp')<irq.index('mov rsp, [r11]')
assert 'mov dword ptr [r11 + 0xb0], 0' in irq and 'pop rax", "iretq"' in irq
assert 'mov r10, [rsp + 40]' in a and 'push r10' in a
one=a.split('unsafe fn run_one(',1)[1]
assert one.index('start_ap_user_slice')<one.index('enter(entry,stack,record,seed,flags)')<one.index('resume(record,state.frame.0.as_ptr() as u64)')<one.index('copy_nonoverlapping')<one.index('paging::switch_test_root(old)')<one.index('job.slices.store(state.slices,Ordering::Release)')
assert 'saved!=top-SLICE_FRAME_BYTES' in one and 'count<=state.count' in one and 'write_volatile((stack-16)' in one
assert 'apic.write(LVT_TIMER,VECTOR as u32)' in t.split('fn start_ap_user_slice',1)[1].split('fn stop_smp_preempt',1)[0]
assert 'preemptions!=4*(cpus-1)' in s and s.index('ap_ring3::preemptions(i)')<s.index('ap_ring3::reclaim')
for name in ('smoke.ps1','smoke.py'):
    text=(r/name).read_text();assert 'SMP RUNTIME AP PREEMPTIONS:' in text and 'SMP_RUNTIME_AP_PREEMPT_OK' in text
print('PASS: AP timer suspend/resume frame, SSE payload, bounded lifetime and exact host evidence (static only)')
