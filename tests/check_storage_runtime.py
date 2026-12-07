"""Fixture-derived checksums and runtime lifetime/test contracts; not execution of Rust."""
from pathlib import Path
import ast, re, struct
r=Path(__file__).resolve().parents[1]
raw=(r/'fixtures/nvme-test.img').read_bytes()
part=lambda a,b:raw[a*512:(b+1)*512]
u16=lambda b,i:struct.unpack_from('<H',b,i)[0]
u32=lambda b,i:struct.unpack_from('<I',b,i)[0]
u64=lambda b,i:struct.unpack_from('<Q',b,i)[0]
# Actual file bytes, obtained independently from the existing images.
b=part(128,8127); root=(u16(b,14)+b[16]*u16(b,22))*512; data=root+((u16(b,17)*32+511)//512)*512
entry=b[root:root+32];assert entry[:11]==b'HELLO   TXT'
c=u16(entry,26); chain=[]
while c<0xfff8:
    assert 2<=c and c not in chain;chain.append(c);c=u16(b,u16(b,14)*512+c*2)
f16=b''.join(b[data+(c-2)*512:data+(c-1)*512] for c in chain)[:u32(entry,28)]
b=part(8192,78191);fat=u16(b,14)*512; data=(u16(b,14)+b[16]*u32(b,36))*512
c=65537;chain=[]
while c<0xffffff8:
    assert 2<=c and c not in chain;chain.append(c);c=u32(b,fat+c*4)&0xfffffff
f32=b''.join(b[data+(c-2)*512:data+(c-1)*512] for c in chain)[:900]
b=part(78208,110975);mft=32*4096+(25*1024-4*4096);rec=bytearray(b[mft:mft+1024]);assert rec[:4]==b'FILE' and u32(rec,44)==25
usa=u16(rec,4)
for i in (1,2):
    p=i*512-2;assert rec[p:p+2]==rec[usa:usa+2];rec[p:p+2]=rec[usa+i*2:usa+i*2+2]
p=u16(rec,20)
while u32(rec,p)!=0x80:
    assert u32(rec,p)!=0xffffffff and u32(rec,p+4)>0;p+=u32(rec,p+4)
assert rec[p+8]==0;off=p+u16(rec,p+20);ntfs=rec[off:off+u32(rec,p+16)]
b=part(111104,143871);heap=u32(b,88)*512;exfat=b[heap+8*4096:heap+8*4096+4200]
assert (len(f16),len(f32),len(ntfs),len(exfat))==(700,900,18,4200)
def fnv(data):
    h=2166136261
    for v in data:h=((h^v)*16777619)&0xffffffff
    return h
names=('/nvme/hello.txt','/fat32/hello.txt','/ntfs/small.txt','/exfat/contiguous file.bin')
expected=[f'STORAGE LIVE READ: {p} BYTES: {len(b)} FNV32: {fnv(b)}' for p,b in zip(names,(f16,f32,ntfs,exfat))]
assert [fnv(b) for b in (f16,f32,ntfs,exfat)]==[3835500681,451357409,1363038642,1533960653]
for path in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
    s=(r/path).read_text();assert all(m in s for m in expected),path
    assert 'STORAGE LIVE ERROR: MISSING' in s and 'STORAGE_LIVE_REFRESH_OK' in s
# QMP key sequences really encode the command string in both launchers.
q=(r/'tests/qmp_input.py').read_text();ps=(r/'qmp-input.ps1').read_text();mapping={'spc':' ','dot':'.','slash':'/','ret':'\n'}
for cmd in ['cat '+p for p in names]+['cat /nvme/missing.txt','refresh']:
    keys=tuple({' ':'spc','.':'dot','/':'slash'}.get(c,c) for c in cmd)+('ret',)
    assert repr(keys) in q and '@('+','.join(repr(k) for k in keys)+')' in ps
    assert ''.join(mapping.get(c,c) for c in keys)==cmd+'\n'
s=(r/'src/nvme.rs').read_text();g=(r/'src/gpt.rs').read_text();t=(r/'src/terminal.rs').read_text();main=(r/'src/main.rs').read_text();smp=(r/'src/smp.rs').read_text()
assert main.index('nvme::self_test')<main.index('smp::self_test')<main.index('terminal::run') and 'slot.completed.load(Ordering::Acquire) == STOP' in smp
live=s[s.index('pub struct Runtime'):]
# Current ownership predicate, scoped MMIO, cache accounting and stop path.
owner=live[live.index('fn owns_controller('):live.index('fn valid_read_queue(')]
assert 'allocator.reserve' not in live and 'flags&0x200==0' in owner and 'paging::current_cr3()}==self.root' in owner and '==self.owner' in owner
session=live[live.index('fn with_session<T>'):live.index('pub(crate) fn quiesce(')]
assert '!self.owns_controller()' in session and 'self.async_active()' in session and 'self.quiesced' in session
assert session.index('pci::nvme_enable_dma(true)')<session.index('paging::with_nvme_mmio')<session.index('open(regs,db,self.pages)')<session.index('operation(&mut dev)')<session.index('stop_controller(regs)')<session.index('let disabled=pci::nvme_enable_dma(false)')<session.index('STORAGE_LIVE_STOP_OK')
assert 'regs.write32(0x14,0) && ready(regs,false)' in s[s.index('unsafe fn stop_controller'):s.index('unsafe fn reg64')]
assert 'self.failed=true;return Err(E::Io)' in session and 'transport_ok=!backend.failed && accounted && backend.io.quiescent()' in session
assert 'backend.logical_reads==backend.commands+backend.cache_hits' in session and 'backend.commands>0' in session
assert 'let t=discover(disk).ok()?' in g[g.index('pub fn runtime_partition'):]
assert all(f'v.mount("{m}", &mut fs)' in live or f'v.mount("{m}",&mut fs)' in live for m in ('nvme','fat32','ntfs','exfat'))
assert 'storage.read(path,&mut read_buffer[..8192])' in t and '*catalog=new' in t and 'registry.launch(frames,app)' in t
# Six explicit stopped sessions in diagnostic mode; zero in normal mode. Persistent reads have separate queue evidence.
assert 'STORAGE_LIVE_STOP_OK' in (r/'smoke.ps1').read_text() and 'Count -eq 6' in (r/'smoke.ps1').read_text() and 'STORAGE_LIVE_STOP_OK\\r?$",result))!=6' in (r/'smoke.py').read_text()
print('PASS: four runtime checksums from actual disk fixture, input sequences, cleanup/poison and routing contract (fixture/static only)')
