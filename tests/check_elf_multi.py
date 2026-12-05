"""Rebuild real ELF; check segment permissions, BSS extent, symbol ABI and no relocs.
Does not execute the Rust loader or hardware permission tests."""
from pathlib import Path
import os, struct, subprocess, tempfile, re
root=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as td:
    obj=Path(td)/'multi.o'; exe=Path(td)/'multi.elf'
    subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(root/'apps/multi.S'),'-o',str(obj)],check=True)
    subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(root/'apps/multi.ld'),str(obj),'-o',str(exe)],check=True)
    raw=exe.read_bytes(); assert raw==(root/'apps/multi.elf').read_bytes()
    base=0x400000000000
    assert struct.unpack_from('<Q',raw,24)[0]==base+16
    assert struct.unpack_from('<H',raw,56)[0]==3
    segs=[struct.unpack_from('<IIQQQQQQ',raw,64+56*i) for i in range(3)]
    assert [(s[0],s[1],s[2],s[3]-base,s[5],s[6],s[7]) for s in segs]==[(1,5,4096,0,0xb7,0xb7,4096),(1,4,8192,0x10000,31,31,4096),(1,6,12288,0x11000,10,0x2008,4096)]
    assert raw[8192:8192+31]==b'Hello from multi-segment ELF!\r\n'
    assert raw[12288:12298]==struct.pack('<Q',0x12345678)+b'\x0f\x0b'
    symbols=subprocess.check_output(['nm','-n',str(exe)],text=True)
    for name,offset in [('multi_exit_return',0x95),('multi_ro_fault',0x97),('multi_nx_target',0x11008),('bss_first',0x12000),('bss_second',0x13000)]:
        assert int(re.search(r'^([0-9a-f]+) [A-Za-z] '+name+'$',symbols,re.M)[1],16)==base+offset
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(exe)],text=True)
print('PASS: multi ELF reproduced, RX/R/RW segments, three data pages, BSS and fault/exit symbols verified')
