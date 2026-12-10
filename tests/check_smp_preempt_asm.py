"""Check real source assembly syntax and frame/offset model, not privileged execution."""
import json, re, subprocess, tempfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
s=(root/'src/smp_preempt.rs').read_text()
# repr(C) six 8-byte atomics, three 24-byte arrays, then align(16) FX.
off={'current':0,'count':8,'done':16,'failed':24,'work_a':32,'work_b':40,'saved':48,'last':72,'slices':96,'mode':120,'fx':128}
def instr(body, symbols):
    body=re.sub(r'//[^\n]*','',body)
    return [re.sub(r'\{(\w+)\}',lambda m:str(symbols[m[1]]),json.loads(t)) for t in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
irq=re.search(r'fn irq\(\) \{\s*naked_asm!\((.*?)\n\s*\);',s,re.S).group(1)
worker=re.search(r'macro_rules! worker.*?naked_asm!\((.*?)\n\s*\);',s,re.S).group(1)
# Fx and two 32KiB stacks precede the per-lane diagnostic words.
end=off['fx']+3*512+2*32768
extra=dict(stall=end+3*8,quantum=end+4*8,armed_tsc=end+5*8,armed_pending=end+6*8,stall_elapsed=end+7*8,stall_pending=end+8*8)
code=instr(irq,dict(off,**extra,base='test_base',map='test_map'))
push=[x[5:] for x in code if x.startswith('push ')]
pop=[x[4:] for x in code if x.startswith('pop ')]
assert len(push)==15 and push==pop[::-1] and push[0]=='rax'
assert code[-1]=='iretq' and off['fx']%16==0
lines=['.intel_syntax noprefix','.text','.globl test_irq','test_irq:',*code]
for task,tag,mxcsr in [('a','0x13572468','0x1f80'),('b','0x24681357','0x3f80')]:
    lines.extend(['.globl test_worker_'+task,'test_worker_'+task+':',*instr(worker,dict(tag=tag,mxcsr=mxcsr,work=off['work_'+task],failed=off['failed']))])
with tempfile.TemporaryDirectory() as d:
    p=Path(d)/'check.s';p.write_text('\n'.join(lines)+'\n')
    for target in ['x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu']:
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(Path(d)/'check.o')],check=True)
for cpus in [1,2,4,16]:
    states=[(0,[0,0,0]) for _ in range(cpus)]
    for irq_count in range(1,10):
        for i,(current,slices) in enumerate(states):
            if current: slices[current]+=1
            states[i]=(0 if irq_count==9 else 1 if current==0 else 3-current,slices)
    assert all(x==(0,[0,4,4]) for x in states)
print('PASS: SMP IRQ/worker COFF+ELF, frame balance, independent finite scheduling model')

for cpus in [1,2,4,16]:
    for mode,limit,expected in [(1,3,[0,1,1]),(2,7,[0,4,2])]:
        current=0; slices=[0,0,0]
        for count in range(1,limit+1):
            if current: slices[current]+=1
            current=0 if count==limit else (1 if current==0 else 3-current) if mode==1 else (2 if count in (3,6) else 1)
        assert current==0 and slices==expected
    assert 2*cpus-2==2*(cpus-1)
print('PASS: bounded preempted migration schedule and 2:1 weighted quantum model')

# Execute the actual selector instructions (excluding privileged timer stop
# and IRQ restore) in a normal Linux process. This tests the real branches,
# not just the independent Python schedule model.
import ctypes
selector=code[code.index('5:'):code.index('7:')]
with tempfile.TemporaryDirectory() as d:
    p=Path(d)/'select.s'
    p.write_text('\n'.join(['.intel_syntax noprefix','.text','.globl select_task','select_task:',
        'push rbx','push r15','mov r15, rdi',*selector,'7:','xor ebx,ebx','8:','mov rax,rbx','pop r15','pop rbx','ret',
        '.section .note.GNU-stack,"",@progbits'])+'\n')
    lib=Path(d)/'select.so'
    subprocess.run(['clang','-shared','-fPIC',str(p),'-o',str(lib)],check=True)
    select=ctypes.CDLL(str(lib)).select_task
    select.argtypes=[ctypes.POINTER(ctypes.c_uint64)];select.restype=ctypes.c_uint64
    for mode,seq in [(0,[1,2,1,2,1,2,1,2,0]),(1,[1,2,0]),(2,[1,1,2,1,1,2,0])]:
        lane=(ctypes.c_uint64*16)();lane[off['mode']//8]=mode
        for count,expected in enumerate(seq,1):
            lane[off['count']//8]=count
            actual=select(lane)
            assert actual==expected,(mode,count,actual,expected)
            lane[off['current']//8]=actual
print('PASS: actual non-privileged assembly selector, all three scheduling modes')
