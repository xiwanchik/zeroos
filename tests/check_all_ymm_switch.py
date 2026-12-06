"""Assemble the actual all-YMM cooperative probe and switch, not privileged execution."""
from pathlib import Path
import json,re,subprocess,tempfile
r=Path(__file__).resolve().parents[1]
s=(r/'src/thread.rs').read_text()
lines=['.intel_syntax noprefix','.text']
for name in ('switch','probe'):
    body=re.search(r'fn '+name+r'\([^)]*\)(?:\s*->\s*u32)?\s*\{\s*naked_asm!\((.*?)\n\s*\);',s,re.S)[1]
    code=[json.loads(x).replace('{switch}','switch') for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
    lines.extend([name+':',*code])
with tempfile.TemporaryDirectory() as td:
    p=Path(td)/'thread.S'
    p.write_text('\n'.join(lines)+'\n')
    for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(p.with_suffix('.o'))],check=True)
print('PASS: actual all-YMM cooperative probe and switch assemble (not runtime)')
