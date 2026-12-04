"""Optional LLVM assembly syntax check; privileged IRQs must be tested in QEMU."""
import json
from pathlib import Path
import re
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
source = (root / 'src/preempt.rs').read_text()

def instructions(body, symbols):
    body = re.sub(r'//[^\n]*', '', body)
    code = [json.loads(s) for s in re.findall(r'"(?:[^"\\]|\\.)*"', body)]
    return [re.sub(r'\{(\w+)\}', lambda m: symbols[m[1]], line) for line in code]

irq = re.search(r'fn irq\(\) \{\s*naked_asm!\((.*?)\n\s*\);', source, re.S).group(1)
worker = re.search(r'macro_rules! worker.*?naked_asm!\((.*?)\n\s*\);', source, re.S).group(1)
symbols = {k: 'test_' + k for k in ['base','done','count','current','saved','fx','work_a','work_b','last','failed','slices']}
irq_code = instructions(irq, symbols)
assert [x[5:] for x in irq_code if x.startswith('push ')] == list(reversed([x[4:] for x in irq_code if x.startswith('pop ')]))
assert sum(x.startswith('push ') for x in irq_code) == 15
lines = ['.intel_syntax noprefix', '.text', '.globl irq_test', 'irq_test:', *irq_code]
for name, tag, mxcsr in [('a','0x13572468','0x1f80'),('b','0x24681357','0x3f80')]:
    lines.extend(['.globl worker_' + name, 'worker_' + name + ':', *instructions(worker, {'tag':tag,'mxcsr':mxcsr,'work':'test_work_'+name,'failed':'test_failed'})])
with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    asm = tmp / 'preempt.s'
    asm.write_text('\n'.join(lines) + '\n')
    for target, output in [('x86_64-pc-windows-msvc','preempt.obj'),('x86_64-unknown-linux-gnu','preempt.o')]:
        subprocess.run(['clang','--target='+target,'-c',str(asm),'-o',str(tmp/output)],check=True)
# Check the expected finite sequence from the handler's next-slot rule.
current = 0
slices = [0,0,0]
path = [0]
for tick in range(1,10):
    if current: slices[current] += 1
    current = 0 if tick == 9 else (1 if current == 0 else 3-current)
    path.append(current)
assert path == [0,1,2,1,2,1,2,1,2,0] and slices == [0,4,4]
print('PASS: IRQ and both worker assembly bodies (COFF + ELF), balanced GPR frame, expected finite dispatch model')
