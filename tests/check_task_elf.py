"""Independent ELF assembly and static integration; no Rust or VM execution."""
from pathlib import Path
import os, struct, subprocess, tempfile
r=Path(__file__).resolve().parents[1]
images=[]
with tempfile.TemporaryDirectory() as td:
    for name in ('worker_a','worker_b'):
        obj=Path(td)/f'{name}.o'; out=Path(td)/f'{name}.elf'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/f'apps/{name}.S'),'-o',str(obj)],check=True)
        subprocess.run([('ld.lld.exe' if os.name == 'nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(r/'apps/hello.ld'),str(obj),'-o',str(out)],check=True)
        raw=out.read_bytes();assert raw==(r/f'apps/{name}.elf').read_bytes()
        assert raw[:9]==b'\x7fELF\x02\x01\x01\x00\x00'
        assert struct.unpack_from('<Q',raw,24)[0]==0x400000000000
        typ,flags,off,va,pa,size,mem,align=struct.unpack_from('<IIQQQQQQ',raw,64)
        assert (typ,flags,off,va,pa,align)==(1,5,4096,0x400000000000,0x400000000000,4096)
        assert 0<size<=mem<=4096 and off+size<=len(raw)<8192
        images.append(raw[off:off+size])
assert images[0]!=images[1] and b'\xcd\x80' not in images[0] and images[1].count(b'\xcd\x80')==1
u=(r/'src/user.rs').read_text();v=(r/'src/vfs.rs').read_text();t=(r/'src/terminal.rs').read_text();q=(r/'qmp-input.ps1').read_text()
assert 'vfs.mount("apps", &mut fs)?; vfs.read(path, out)' in v
assert 'crate::elf::parse(raw)' in u and 'crate::elf::parse_multi(raw)?' in u
assert 'before + owned' in u and 'progressed_while_blocked' in u and 'a.space.root == b.space.root' in u
assert 'Command::Exec' in t and 'tasks.spawn_runtime_elf(frames,&read_buffer[..n])' in t and 'tasks.spawn_scheduled_elf(frames,&read_buffer[..n]' in t and 'storage.read(path, &mut read_buffer)' in t
assert 'Test-ElfTasks 1008 1009 4' in q and 'Test-ElfTasks 1009 1010 5' in q
assert 'TASK ELF EXIT: 1010 STATUS: 1' in q and 'Wait-Guest \'TASK TABLE EMPTY\' 7' in q
for m in ('TASK_ELF_VFS_PREEMPT_OK','TASK_ELF_VFS_BLOCK_OK','TASK_ELF_VFS_RECLAIM_OK'):
    assert m in u and all(m in (r/p).read_text() for p in ('smoke.ps1','smoke.py'))
print('PASS: independently linked distinct ELF files, VFS routes, actual guest test wiring, variable frame ownership (static)')
