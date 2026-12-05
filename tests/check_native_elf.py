"""Validate the ELF layout. Without rustc, test only the linker script with a fixture.
With --image, validate the actual independently compiled native Rust ELF.
"""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--image', type=Path)
a = parser.parse_args()
base = 0x400000000000

def check(raw):
    assert raw[:7] == b'\x7fELF\x02\x01\x01' and raw[7] in (0,3) and raw[8] == 0
    assert struct.unpack_from('<HHI',raw,16) == (2,62,1)
    assert struct.unpack_from('<Q',raw,24)[0] == base
    phoff = struct.unpack_from('<Q',raw,32)[0]
    assert struct.unpack_from('<HH',raw,54) == (56,3)
    segs = [struct.unpack_from('<IIQQQQQQ',raw,phoff+56*i) for i in range(3)]
    assert [(s[0],s[1],s[3],s[7]) for s in segs] == [(1,5,base,4096),(1,4,base+0x10000,4096),(1,6,base+0x11000,4096)]
    for s in segs:
        assert s[2] % 4096 == 0 and 0 < s[5] <= s[6] and s[2]+s[5] <= len(raw)
    assert segs[0][6] <= 4096 and segs[1][6] <= 4096
    assert 0x1008 <= segs[2][6] <= 0x2000 and segs[2][5] <= 4096
    assert raw[segs[1][2]:segs[1][2]+25] == b'Hello from native Rust!\r\n'
    assert struct.unpack_from('<Q',raw,segs[2][2])[0] == 0x1234

if a.image:
    check(a.image.read_bytes())
    print('PASS: native Rust ELF headers, RX/R/RW mapping, data and BSS layout')
else:
    with tempfile.TemporaryDirectory() as tmp:
        d=Path(tmp)
        asm=d/'fixture.S'
        asm.write_text('''.section .text.entry,"ax",@progbits
.globl _start
_start: ud2
.section .rodata.message,"a",@progbits
.ascii "Hello from native Rust!\\r\\n"
.section .data.probe,"aw",@progbits
.quad 0x1234
.section .bss.probe,"aw",@nobits
.zero 8
.section .ltext.extra,"ax",@progbits
.byte 0x90
.section .lrodata.extra,"a",@progbits
.byte 0x5a
.section .ldata.extra,"aw",@progbits
.byte 0xa5
.section .lbss.extra,"aw",@nobits
.zero 8
''')
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(asm),'-o',str(d/'fixture.o')],check=True)
        subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-no-pie','--build-id=none','-z','max-page-size=4096','-T',str(root/'apps/native.ld'),str(d/'fixture.o'),'-o',str(d/'fixture.elf')],check=True)
        check((d/'fixture.elf').read_bytes())
    print('PASS: linker script layout with assembly fixture only; Rust compilation NOT tested')
