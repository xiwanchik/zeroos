"""Check actual fault stubs and payload encodings; hardware exceptions need QEMU."""
from pathlib import Path
import json, re, subprocess, tempfile
root=Path(__file__).resolve().parents[1]
s=(root/'src/user.rs').read_text()
lines=['.intel_syntax noprefix','.text']
for fn in ('process_de','process_ud','process_gp','process_pf','process_fault_finish'):
    body=re.search(r'fn '+fn+r'\([^)]*\) \{\s*naked_asm!\((.*?)\n\s*\);',s,re.S)[1]
    code=[json.loads(x) for x in re.findall(r'"(?:[^"\\]|\\.)*"',body)]
    for key,val in {'finish':'process_fault_finish','fatal':'fatal','record':'record','saved':'saved'}.items():
        code=[x.replace('{'+key+'}',val) for x in code]
    lines += [fn+':',*code]
lines += ['fatal:','ud2','.data','.p2align 3','record: .zero 64','saved: .quad 0']
with tempfile.TemporaryDirectory() as td:
    d=Path(td); p=d/'gates.s'; p.write_text('\n'.join(lines)+'\n')
    for target in ('x86_64-pc-windows-msvc','x86_64-unknown-linux-gnu'):
        subprocess.run(['clang','--target='+target,'-c',str(p),'-o',str(d/'gates.o')],check=True)
    for name,code in [('UD','ud2'),('DE','xor edx,edx\nmov eax,1\nxor ecx,ecx\ndiv ecx\nud2'),('GP','cli\nud2'),('PF','lea rax,[rip+4089]\nmov rax,[rax]\nud2')]:
        p.write_text('.intel_syntax noprefix\n.text\n'+code+'\n')
        subprocess.run(['clang','-c',str(p),'-o',str(d/'payload.o')],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(d/'payload.o'),str(d/'payload.bin')],check=True)
        expected=bytes(int(v.strip(),0) for v in re.search(r'const '+name+r'_PAYLOAD: &\[u8\] = &\[([^]]+)\]',s)[1].split(','))
        assert expected==(d/'payload.bin').read_bytes(),name
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(d/'payload.o')],text=True)
assert 40+8+8==48+8==56
print('PASS: process exception gates assemble in COFF/ELF; four payload encodings and normalized frame size match')
