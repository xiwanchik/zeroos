"""Rebuild the real ELF and exercise the new Linux host gate on synthetic evidence.
This verifies source/artifact and rejection logic, not kernel or QEMU execution.
"""
from pathlib import Path
import os,re,struct,subprocess,tempfile,textwrap
r=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as td:
    obj=Path(td)/'file_probe.o'; out=Path(td)/'file_probe.elf'
    subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/'apps/file_probe.S'),'-o',str(obj)],check=True)
    subprocess.run([('ld.lld.exe' if os.name=='nt' else 'ld.lld'),'-m','elf_x86_64','-z','max-page-size=4096','-T',str(r/'apps/hello.ld'),str(obj),'-o',str(out)],check=True)
    raw=out.read_bytes();assert raw==(r/'apps/file_probe.elf').read_bytes()
    assert raw[:9]==b'\x7fELF\x02\x01\x01\x00\x00'
    assert struct.unpack_from('<Q',raw,24)[0]==0x400000000000
    typ,flags,off,va,pa,size,mem,align=struct.unpack_from('<IIQQQQQQ',raw,64)
    assert (typ,flags,off,va,pa,align)==(1,5,4096,0x400000000000,0x400000000000,4096)
    assert 0<size<=mem<=4096 and raw[off:off+size].count(b'\xcd\x80')==5
u=(r/'src/user.rs').read_text();t=(r/'src/terminal.rs').read_text()
assert '0x5b02' in u and 'Some(Block::FileRead(lease.generation))' in u
assert 't.owner.is_none() && t.process.state==ProcessState::Blocked' in u
assert 'file_stack_alias(space,ptr,64)' in u and 'file_stack_alias(space,dst,len)' in u
assert 'file_stack_alias(space,ptr,40+path_len)' in u and 'path_len>40' in u
assert 'matches!(mount,"nvme"|"fat32"|"ntfs"|"exfat"|"ext2")' in u
assert 'let file_serviced=if storage.async_active() || smp_probe.active(){false}' in t and 'tasks.service_file_probe(storage)' in t
assert 'frames.remaining()!=free || tasks.list().next().is_some()' in t
# Run the actual new parser segment against synthetic rows and deliberate corruptions.
s=(r/'smoke.py').read_text();lo=s.index('        ub=list(re.finditer(');hi=s.index('        clocks=list(re.finditer(',lo)
code=compile(textwrap.dedent(s[lo:hi]),'user-file-host-gate','exec')
expected=[700, 200, 0, -2, -5, -14, -14, -22, -38, -22, 900, 144, 18, 12, 256, 5000, 256, 120, -5, -95, -14, 1, 2, 3, 4, -24, 0, 200, 0, 256, -5, 0, 256, -14, 256, 0, -9, 5, 0, 0, 0, 0, 0, -9, 4294967313, 6, 0, 17, 0, 0, 256, 0, -9, -2, -22]
rows=['ZEROOS_P3_EXFAT_API_DONE','ZEROOS_P3_USER_FILE_BEGIN PID=77 FREE=5000']
for i,res in enumerate(expected):
    if i<5 or 10<=i<19 or i in (21, 22, 23, 24, 27, 29, 30, 32, 34, 37, 44, 45, 47, 50, 53):rows.append('ZEROOS_P3_CACHE_DMA_CMDS: 12')
    rows.append(f'ZEROOS_P3_USER_FILE_RET PID=77 TOKEN={i+1} RESULT={res%(1<<64)}')
rows+=['TASK ELF EXIT: 77 STATUS: 77','ZEROOS_P3_USER_FILE_REAP PID=77 HANDLES=1','ZEROOS_P3_USER_FILE_CLEAN PID=77 FREE=5000']
rows+=['ZEROOS_P3_FILE_PAIR_BEGIN A=78 B=79 FREE=5000']
for i,res in enumerate(expected):
    for j,pid in enumerate((78,79)):
        if i<5 or 10<=i<19 or i in (21,22,23,24,27,29,30,32,34,37,44,45,47,50,53):rows.append('ZEROOS_P3_CACHE_DMA_CMDS: 12')
        rows.append(f'ZEROOS_P3_FILE_PAIR_RET PID={pid} TOKEN={len(expected)+1+i*2+j} RESULT={res%(1<<64)}')
rows+=['TASK ELF EXIT: 78 STATUS: 77','TASK ELF EXIT: 79 STATUS: 77','ZEROOS_P3_FILE_PAIR_REAP PID=78 HANDLES=1','ZEROOS_P3_FILE_PAIR_REAP PID=79 HANDLES=1','ZEROOS_P3_FILE_PAIR_CLEAN A=78 B=79 FREE=5000']
def valid(lines):
    result='\n'.join(lines)+'\n';dma=list(re.finditer(r'(?m)^ZEROOS_P3_CACHE_DMA_CMDS: (\d+)$',result))
    try:exec(code,{'re':re,'result':result,'dma':dma,'last':0});return True
    except RuntimeError:return False
assert valid(rows)
for old,new in [('RESULT=200','RESULT=201'),('TOKEN=2 ','TOKEN=1 '),('PID=77 TOKEN=2','PID=78 TOKEN=2'),('STATUS: 77','STATUS: 1'),('CLEAN PID=77 FREE=5000','CLEAN PID=77 FREE=4999')]:
    assert not valid([row.replace(old,new) for row in rows])
bad=rows.copy();bad.remove('ZEROOS_P3_CACHE_DMA_CMDS: 12');assert not valid(bad)
bad=rows.copy();bad.insert(-3,'ZEROOS_P3_CACHE_DMA_CMDS: 12');assert not valid(bad)
for old,new in [('RESULT=900','RESULT=901'),('RESULT=120','RESULT=121'),('RESULT=18446744073709551521','RESULT=0')]:
    assert not valid([row.replace(old,new) for row in rows])
assert 'file_handles:UserFiles' in u and 'file_handles:UserFiles::new()' in u
assert 'files.slots[slot].as_mut().unwrap().offset=next' in u
assert 'files.slots[slot]=None;return 0' in u
assert not valid([row.replace('HANDLES=1','HANDLES=0') for row in rows])
assert 'spawn_file_pair' in u and 'tasks.spawn_file_pair(frames)' in t
assert 'first.process.space.root==second.process.space.root' in u
assert 'frames.remaining()!=free-12' in t
for old,new in [('PAIR_RET PID=78 TOKEN=56','PAIR_RET PID=79 TOKEN=56'),
                ('PAIR_CLEAN A=78 B=79 FREE=5000','PAIR_CLEAN A=78 B=79 FREE=4999'),
                ('PAIR_REAP PID=79 HANDLES=1','PAIR_REAP PID=79 HANDLES=0'),
                ('PAIR_RET PID=79 TOKEN=57','PAIR_RET PID=79 TOKEN=56')]:
    assert not valid([row.replace(old,new) for row in rows])
# A sequential pair with otherwise valid results must not count as overlap.
begin=next(i for i,row in enumerate(rows) if 'FILE_PAIR_BEGIN' in row)
seq=rows[:begin+1];token=len(expected)
for pid in (78,79):
    for i,res in enumerate(expected):
        token+=1
        if i<5 or 10<=i<19 or i in (21,22,23,24,27,29,30,32,34,37,44,45,47,50,53):seq.append('ZEROOS_P3_CACHE_DMA_CMDS: 12')
        seq.append(f'ZEROOS_P3_FILE_PAIR_RET PID={pid} TOKEN={token} RESULT={res%(1<<64)}')
seq+=rows[-5:]
assert not valid(seq)
# The new 64-bit stat and tail must be exact, and the 5 new DMA-backed
# operations per task must not be accepted as no-I/O success.
for old,new in [('RESULT=4294967313','RESULT=17'),('RESULT=17','RESULT=16'),('RESULT=6','RESULT=7')]:
    assert not valid([row.replace(old,new) for row in rows])
for i in (44,45,47,50,53):
    index=next(j for j,row in enumerate(rows) if f'USER_FILE_RET PID=77 TOKEN={i+1} ' in row)
    assert rows[index-1].startswith('ZEROOS_P3_CACHE_DMA_CMDS: ')
    assert not valid(rows[:index-1]+rows[index:])
# Independent raw fixture check: logical tail starts at 2**32, 17 bytes.
image=(r/'fixtures/ext2-nvme-double.img').read_bytes()
assert image[253*4096:253*4096+17]==bytes((i*37+19)&255 for i in range(17))
assert struct.unpack_from('<I',image,132*4096+5*128+4)[0]==17
assert struct.unpack_from('<I',image,132*4096+5*128+108)[0]==1
v=(r/'src/vfs.rs').read_text();n=(r/'src/nvme.rs').read_text()
assert 'if path.starts_with("/ext2/"){split_internal(path)}else{split(path)}' in v
assert 'crate::vfs::split_user(path)' in u and 'crate::vfs::split_user(path)' in n
assert '"ext2"=>4' in n and 'access("ext2",&mut crate::ext2::Ext2::mount(&mut dev)?)' in n
print('PASS: independent ELF and single/pair host gate rejects synthetic corruption and non-overlap (not VM execution)')
