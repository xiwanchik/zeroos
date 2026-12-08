"""Independent bitmap and scratch allocation model; not kernel execution."""
from pathlib import Path
import struct
r=Path(__file__).resolve().parents[1]; raw=(r/'fixtures/ext2-nvme-double.img').read_bytes(); B=4096
u32=lambda p:struct.unpack_from('<I',raw,p)[0]
blocks,inodes=set(),set()
for g in range(2):
    bb,ib,it=struct.unpack_from('<III',raw,B+32*g)
    blocks.update(g*128+k for k in range(128) if not raw[bb*B+k//8] & (1<<(k%8)))
    inodes.update(g*32+k+1 for k in range(32) if not raw[ib*B+k//8] & (1<<(k%8)))
assert blocks=={254,255} and len(inodes)==45 and min(inodes)==14
assert (len(blocks),len(inodes),u32(1032))==(u32(1036),u32(1040),0)
class Plan:
    def __init__(self): self.b=blocks.copy();self.i=inodes.copy();self.r=0
    def reserve(self,n,inode):
        if n>8 or n==0 and not inode:raise ValueError('unsupported')
        if n and len(self.b)<n+self.r or inode and not self.i:raise ValueError('full')
        b=sorted(self.b)[:n];i=min(self.i) if inode else None
        self.b.difference_update(b)
        if i is not None:self.i.remove(i)
        return b,i
    def reject(self,n,inode,reason):
        before=self.b.copy(),self.i.copy(),self.r
        try:self.reserve(n,inode)
        except ValueError as e:assert str(e)==reason
        else:raise AssertionError('unexpected reservation')
        assert (self.b,self.i,self.r)==before
p=Plan();p.reject(3,True,'full');p.reject(9,True,'unsupported');p.reject(0,False,'unsupported')
assert p.reserve(1,True)==([254],14) and p.reserve(1,True)==([255],15)
p.reject(1,True,'full')
for _ in range(43):p.reserve(0,True)
p.reject(0,True,'full');p=Plan();p.r=1;p.reject(2,True,'full');assert p.reserve(1,False)==([254],None)
p=Plan();p.i.clear();p.reject(1,True,'full');assert (r/'fixtures/ext2-nvme-double.img').read_bytes()==raw
for f in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
    s=(r/f).read_text()
    for m in ('ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45'):assert s.count(m)==1
s=(r/'src/ext2.rs').read_text();assert 'if fs.free_plan()?!=original' in s and 'impl WriteBackend' not in s
assert 'ZEROOS_QMP_PREVIOUS_POLL_8MS' in (r/'qmp-input.ps1').read_text()
print('PASS: independent free bitmap, scratch reservations, ENOSPC, reserved blocks, rollback, unchanged image and four host gate contracts')
