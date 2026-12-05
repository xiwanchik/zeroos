"""Rebuild the standalone executable; verify its ELF metadata and ABI.
This is not execution of the Rust parser or Ring 3.
"""
from pathlib import Path
import os, struct, subprocess, tempfile
root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as td:
    obj = Path(td)/'hello.o'; elf = Path(td)/'hello.elf'
    subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(root/'apps/hello.S'),'-o',str(obj)],check=True)
    subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(root/'apps/hello.ld'),str(obj),'-o',str(elf)],check=True)
    raw=elf.read_bytes()
    assert raw==(root/'apps/hello.elf').read_bytes()
    assert raw[:9]==b'\x7fELF\x02\x01\x01\x00\x00'
    kind,machine,version,entry,phoff,_,flags,ehsize,phsize,phnum,*_=struct.unpack_from('<HHIQQQIHHHHHH',raw,16)
    assert (kind,machine,version,entry,flags,ehsize,phsize,phnum)==(2,62,1,0x400000000010,0,64,56,1)
    pt,pflags,offset,va,pa,filesz,memsz,align=struct.unpack_from('<IIQQQQQQ',raw,phoff)
    assert (pt,pflags,offset,va,filesz,memsz,align)==(1,5,4096,0x400000000000,121,160,4096)
    payload=raw[offset:offset+filesz]
    assert payload[:16]==b'\x0f\x0b'*8 and payload[84:88]==b'\xcd\x80\x0f\x0b'
    assert payload.endswith(b'Hello from ELF64!\r\n') and payload.count(b'\xcd\x80')==4
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(elf)],text=True)
print('PASS: independently linked ELF64 matches committed binary, RX segment, nonzero entry, zero-fill tail, exit ABI and no relocations')
