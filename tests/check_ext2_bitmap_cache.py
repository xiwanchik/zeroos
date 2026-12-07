"""Bounded per-group bitmap cache model and static invalidation contract."""
from pathlib import Path
class Cache:
    def __init__(self):self.slots=[(None,None),(None,None)];self.reads=0
    def allocated(self,group,local,read):
        sector=local//4096
        key,data=self.slots[group]
        if key!=sector:
            self.slots[group]=(None,None)
            self.reads+=1
            data=read(group,sector)
            self.slots[group]=(sector,data)
        return bool(data[(local%4096)//8]&(1<<(local%8)))
c=Cache();read=lambda g,s: bytes([1 if (g,s)==(0,0) else 0xff])*512
assert c.allocated(0,0,read) and not c.allocated(0,1,read)
assert c.allocated(1,1,read) and c.allocated(0,8,read) and c.reads==2
assert c.allocated(0,4097,read) and c.reads==3
try:c.allocated(0,8192,lambda *_: (_ for _ in ()).throw(IOError()))
except IOError:pass
else:raise AssertionError('failed refill')
assert c.slots[0]==(None,None) and c.allocated(0,8192,read) and c.reads==5
assert Cache().slots==[(None,None),(None,None)]
s=(Path(__file__).resolve().parents[1]/'src/ext2.rs').read_text()
assert 'block_cache:[BitmapSector::EMPTY;MAX_GROUPS]' in s
assert s.index('cached.sector=u32::MAX;') < s.index('read(self.dev,u64::from(group.bb)*B+u64::from(sector)*512') < s.index('cached.sector=sector;')
assert 'n>=group.end || group.metadata(n)' in s and 'local/4096' in s and 'local%4096' in s
print('PASS: bitmap cache isolation, sector boundaries, failed refill invalidation and new mount reset (model/static)')
