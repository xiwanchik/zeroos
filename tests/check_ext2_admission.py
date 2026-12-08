"""Independent fixture and host gate checks, not Rust/QEMU execution."""
from pathlib import Path
import struct,re,textwrap
from make_ext2_fixture import build
r=Path(__file__).resolve().parents[1]
a=(r/'fixtures/ext2-admission.img').read_bytes();assert a==build() and len(a)==65536
u16=lambda p:struct.unpack_from('<H',a,p)[0]
u32=lambda p:struct.unpack_from('<I',a,p)[0]
assert (u16(1080),u16(1082),u32(1048),u32(1100),u32(1120),u32(1124))==(0xef53,1,2,1,2,2)
assert (u32(1024),u32(1028),u32(1036),u32(1040))==(32,16,8,21)
assert struct.unpack_from('<IIIHHH',a,4096)==(2,3,4,8,21,1)
assert a[8192:8194]==b'\xff\0' and a[12288:12292]==b'\xff\x07\0\0'
p=4*4096+128;assert (u16(p),u32(p+4),u16(p+26),u32(p+40))==(0x41ed,4096,2,5)
p=4*4096+10*128;assert (u16(p),u32(p+4),u16(p+26),u32(p+28),u32(p+40),u32(p+44))==(0x81a4,5000,1,16,7,6)
pos=5*4096;names=[]
while pos<6*4096:
    ino,rec,n,t=struct.unpack_from('<IHBB',a,pos);assert rec>=8 and rec%4==0 and pos+rec<=6*4096 and n<=rec-8
    names.append((ino,a[pos+8:pos+8+n],t));pos+=rec
assert pos==6*4096 and names==[(2,b'.',2),(2,b'..',2),(11,b'hello.bin',1)]
data=a[7*4096:8*4096]+a[6*4096:6*4096+904];assert data==bytes((i*37+19)&255 for i in range(5000))
assert len(data[4000:4256])==256 and len(data[4990:])==10
s=(r/'src/ext2.rs').read_text();assert 'impl<Bk:Backend> Filesystem' in s and 'impl WriteBackend' not in s
assert 'start..end' in s and 'blocks[..k].contains(&b)' in s and 'for fault in 1..=6' in s
assert 'crate::ext2::self_test()' in (r/'src/terminal.rs').read_text()
# Exercise exact Linux parser, both correct and malformed marker sequences.
x=(r/'smoke.py').read_text();lo=x.index('        e2range=');hi=x.index('        perf=list(',lo)
code=compile(textwrap.dedent(x[lo:hi]),'ext2-host-gate','exec')
base=['ZEROOS_P3_FILE_PAIR_CLEAN A=77 B=78 FREE=5000','ZEROOS_P3_EXT2_RANGE_OK OFFSET=4000 BYTES=256','ZEROOS_P3_EXT2_REJECT_OK CASES=6']
def valid(rows):
    result='\n'.join(rows)+'\n';pc=list(re.finditer('(?m)^ZEROOS_P3_FILE_PAIR_CLEAN.*$',result));dma=list(re.finditer('(?m)^ZEROOS_P3_CACHE_DMA_CMDS: (\\d+)$',result))
    try:exec(code,{'re':re,'result':result,'pc':pc,'dma':dma});return True
    except (RuntimeError,IndexError,ValueError):return False
nvme=['ZEROOS_P3_EXT2_NVME_BEGIN', 'ZEROOS_P3_EXT2_NVME_RANGE_OK OFFSET=4000 BYTES=256', 'ZEROOS_P3_EXT2_NVME_FULL_OK BYTES=5000 FNV32=3995708437', 'ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256', 'ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=3103856341', 'ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341', 'ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341', 'ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591', 'ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5', 'ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5', 'ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64', 'ZEROOS_P3_EXT2_NVME_METADATA_OK','ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45', 'ZEROOS_P3_EXT2_NVME_DONE']
indirect='ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341'
groups='ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341'
nested='ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341'
multi='ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341'
bulk='ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6'
sparse='ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6'
double='ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8'
ownership='ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4'
from check_ext2_lifecycle import MARK, SPEC
import json
life=[f"ZEROOS_P3_EXT2_LIFE_SECTOR LBA={p['lba']} HEX={p['hex']}" for p in json.loads(SPEC.read_text())['sectors']]+[MARK]
full=base+[indirect,groups,nested,multi,bulk,sparse,double,ownership,'ZEROOS_P3_EXT2_METADATA_OK CASES=6','ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1']+life+nvme[:-1]+['ZEROOS_P3_CACHE_DMA_CMDS: 312',nvme[-1]]
from check_ext2_disk_growth import EXPECTED
full+=['ZEROOS_P3_EXT2_COMMIT_FLUSH SECTORS=14','ZEROOS_P3_EXT2_COMMIT_DMA: 1106','ZEROOS_P3_EXT2_COMMIT_STOP_OK']+[f"ZEROOS_P3_EXT2_DISK_SECTOR LBA={p['lba']} HEX={p['hex']}" for p in EXPECTED['sectors']]+['ZEROOS_P3_EXT2_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_REOPEN_DMA: 1500','ZEROOS_P3_EXT2_REOPEN_STOP_OK','ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14']
from check_ext2_disk_lifecycle import synthetic_rows
full+=synthetic_rows()
assert valid(full)
# Every required marker must appear exactly once and in the original order.
for i in range(len(base),len(full)):
    assert not valid(full[:i]+full[i+1:])
    if not full[i].startswith('ZEROOS_P3_CACHE_DMA_CMDS'):
        assert not valid(full[:i]+[full[i]]+full[i:])
    if i+1<len(full):assert not valid(full[:i]+[full[i+1],full[i]]+full[i+2:])
for bad in (base[:2],base+[base[-1]], [base[0],base[2],base[1]],[base[0],'ZEROOS_P3_CACHE_DMA_CMDS: 1',*base[1:]], [base[0],base[1].replace('256','255'),base[2]]):assert not valid(bad+full[len(base):])
for i,m in enumerate(full):
    for old,new in (('LOGICAL=4294967313','LOGICAL=4294967312'),('LOGICAL=4239377','LOGICAL=4239376'),('DATA=5','DATA=4'),('BLOCKS=256','BLOCKS=255'),('INODES=64','INODES=63'),('INODES=45','INODES=44'),('BLOCKS=2 INODES=45','BLOCKS=3 INODES=45'),('CASES=4','CASES=3'),('CASES=6','CASES=5'),('3103856341','1'),('2950281591','1'),('782353','782354'),('BLOCKS=192','BLOCKS=191'),('3995708437','1'),('4077','4078'),('INODE=33','INODE=32'),('CMDS: 312','CMDS: 0'),('BYTES=8490','BYTES=8489'),('BLOCK=254','BLOCK=255'),('ROLLBACK=1','ROLLBACK=0')):
        if old in m:assert not valid(full[:i]+[m.replace(old,new)]+full[i+1:])
for name in ('smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
    assert base[2] in (r/name).read_text() and nvme[-1] in (r/name).read_text() and indirect in (r/name).read_text() and groups in (r/name).read_text() and nested in (r/name).read_text() and multi in (r/name).read_text() and sparse in (r/name).read_text() and bulk in (r/name).read_text() and double in (r/name).read_text() and ownership in (r/name).read_text() and all(m in (r/name).read_text() for m in nvme[-8:-1])
assert 'runtime_partition(disk,4)' in (r/'src/nvme.rs').read_text() and 'crate::ext2::nvme_test(&mut dev)' in (r/'src/nvme.rs').read_text()
assert 'storage.ext2_nvme_probe()' in (r/'src/terminal.rs').read_text()
assert 'dev.read_blocks(2048,1,&mut guard)!=Err(BlockError::Range)' in s
print('PASS: ext2 fixture layout, fragmented range, independent marker gate and negative cases (not VM execution)')
