"""Assemble the actual IPI stub; privileged delivery is checked only in QEMU."""
from pathlib import Path
import json, re, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
s = (root / 'src/smp.rs').read_text()
body = re.search(r'fn ipi_irq\(\) \{\s*naked_asm!\((.*?)\n\s*\);', s, re.S).group(1)
code = [json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"', body)]
code = [x.replace('{base}', 'test_base').replace('{hits}', 'test_hits') for x in code]
assert [x[5:] for x in code if x.startswith('push ')] == list(reversed([x[4:] for x in code if x.startswith('pop ')]))
assert code[-1] == 'iretq' and code.count('mov dword ptr [rax + 0xb0], 0') == 1
assert 'shr edx, 24' in code and 'lock inc qword ptr [rcx + rdx*8]' in code
with tempfile.TemporaryDirectory() as d:
    p = Path(d)/'ipi.s'
    p.write_text('\n'.join(['.intel_syntax noprefix','.text','.globl ipi_test','ipi_test:',*code,'spurious:','iretq'])+'\n')
    for target in ['x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu']:
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(Path(d)/'ipi.o')],check=True)
# Independent expected cardinalities, not a hardware test.
for cpus, expected in [(1,(3,0,3)),(2,(6,3,9)),(4,(12,9,21))]:
    received = [0]*cpus
    trips = 0
    for _ in range(3):
        received[0] += 1
        for ap in range(1,cpus):
            received[ap] += 1
            received[0] += 1
            trips += 1
    assert (received[0],trips,sum(received)) == expected
print('PASS: IPI stub COFF/ELF, balanced registers, EOI, expected counts model')
