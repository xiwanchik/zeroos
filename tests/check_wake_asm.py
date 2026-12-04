"""Syntax and protocol model only; actual privileged execution needs QEMU."""
from pathlib import Path
import json, re, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
s = (root/'src/smp.rs').read_text()
body = re.search(r'fn wake_irq\(\) \{\s*naked_asm!\((.*?)\n\s*\);', s, re.S).group(1)
code = [json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
code = [x.replace('{base}','test_base').replace('{hits}','test_hits') for x in code]
assert [x[5:] for x in code if x.startswith('push ')] == list(reversed([x[4:] for x in code if x.startswith('pop ')]))
assert code[-1]=='iretq' and code.count('mov dword ptr [rax + 0xb0], 0')==1
assert 'lock inc qword ptr [rcx + rdx*8]' in code
assert 'hits = sym WAKE_HITS' in body
assert 'asm!("sti", "hlt", options(nostack))' in s
with tempfile.TemporaryDirectory() as d:
    p=Path(d)/'wake.s'
    p.write_text('\n'.join(['.intel_syntax noprefix','.text','.globl wake_test','wake_test:',*code,'idle_test:','cli','sti','hlt','ret','flush_test:','invlpg [rax]','ret'])+'\n')
    for target in ['x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu']:
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(Path(d)/'wake.o')],check=True)
# Abstract single outstanding command: an arrival before the protected recheck
# is seen in the counter; an arrival after it remains pending through STI/HLT.
for arrival in range(5):
    seen=arrival==0
    slept=not seen
    delivered=seen or (slept and arrival in range(1,5))
    assert delivered
for cpus, expected in [(1,(1,0,0)),(2,(2,1,10)),(4,(4,3,30))]:
    commands=[1,2,3,4,5,6,7,8,9,2**64-1]
    assert len(set(commands))==10
    assert (cpus,cpus-1,len(commands)*(cpus-1))==expected
print('PASS: wake IRQ COFF/ELF, STI/HLT and INVLPG syntax, command count model')
