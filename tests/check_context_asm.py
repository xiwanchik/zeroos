"""Optional Linux x86-64 developer test; requires clang, Python 3, not needed by Windows Developer."""
import json
from pathlib import Path
import re
import subprocess
import tempfile
root = Path(__file__).resolve().parents[1]
source = (root / 'src/thread.rs').read_text()
with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    lines = ['.intel_syntax noprefix', '.text']
    for name in ('switch', 'probe'):
        body = re.search(r'fn ' + name + r'\([^\n]*\n\s*naked_asm!\((.*?)\n\s*\);', source, re.S).group(1)
        asm = [json.loads(s) for s in re.findall(r'"(?:[^"\\]|\\.)*"', body)]
        lines += ['.globl context_' + name, 'context_' + name + ':']
        lines += [s.replace('{switch}', 'context_switch') for s in asm]
    coff = tmp / 'context_coff.s'
    coff.write_text('\n'.join(lines) + '\n')
    subprocess.run(['clang', '--target=x86_64-pc-windows-msvc', '-c', str(coff), '-o', str(tmp / 'context.obj')], check=True)
    elf = tmp / 'context_elf.s'
    elf.write_text('\n'.join(lines + ['.section .note.GNU-stack,"",@progbits']) + '\n')
    exe = tmp / 'context_test'
    subprocess.run(['clang', '-O2', '-mno-red-zone', str(root / 'tests/context_host.c'), str(elf), '-o', str(exe)], check=True)
    subprocess.run([str(exe)], check=True)
    migration = tmp / 'migration_test'
    subprocess.run(['clang', '-O2', '-mno-red-zone', '-pthread', str(root / 'tests/migration_host.c'), str(elf), '-o', str(migration)], check=True)
    subprocess.run([str(migration)], check=True, timeout=15)
