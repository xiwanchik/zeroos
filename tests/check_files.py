"""Independent FAT16 snapshot and geometry contract; Rust/QEMU execution is not local."""
from pathlib import Path
import struct,re
r=Path(__file__).resolve().parents[1]
b=(r/'fixtures/read-test.img').read_bytes()[128*512:8128*512]
entries=[]
for i in range(32):
    p=65*512+i*32;e=b[p:p+32]
    if e[0]==0:break
    if e[0]==0xe5 or e[11]&0x18 or e[11]==0xf:continue
    size=struct.unpack_from('<I',e,28)[0];c=struct.unpack_from('<H',e,26)[0];out=b'';seen=set();ok=True
    if not size:ok=c==0
    while len(out)<size:
        if c<2 or c>=0xfff0 or c in seen or c-2>=8000-67:ok=False;break
        seen.add(c);out+=b[(67+c-2)*512:(68+c-2)*512];c=struct.unpack_from('<H',b,512+c*2)[0]
    if size and c<0xfff8:ok=False
    entries.append((e[:11],size,ok,out[:min(size,16)] if ok else b''))
assert [(e[0],e[1],e[2]) for e in entries]==[(b'HELLO   TXT',700,True),(b'EMPTY   TXT',0,True),(b'BAD     BIN',512,False),(b'DISKAPP ELF',4784,True),(b'SAVE    TXT',64,True),(b'CONFIG  TXT',64,True)]
assert entries[0][3]==bytes((i*17+31)&255 for i in range(16)) and entries[1][3]==entries[2][3]==b'' and entries[3][3][:4]==b'\x7fELF'
for w,h in [(640,480),(641,481),(800,600),(1280,800),(1920,1080)]:
    cx,cy=w//2,h//2;x,y=cx+34,cy+15-173
    left,top=cx-250,cy-170
    assert left<=x<left+500 and top>=70 and top+8*24<=h-148
    assert [(y+i*24-top)//24 for i in range(3)]==[0,1,2]
    assert h-148+94<h-40
s=(r/'src/fat16.rs').read_text();f=(r/'src/files.rs').read_text();t=(r/'src/terminal.rs').read_text();nv=(r/'src/nvme.rs').read_text()
assert 'vfs.read_root(mount,name,buffer)' in f and 'Err(Error::Chain)|Err(Error::Format)=>entry.status=Status::Corrupt' in f
assert f.index('entry.preview[..entry.preview_len].copy_from_slice')<f.index('Err(Error::Chain)|Err(Error::Format)=>entry.status=Status::Corrupt')
assert 'boot_test(&mut dev,catalog,app)' in nv and 'let passed=if diagnostic { run(regs,db,pages,app,app_len,catalog) }' in nv
assert 'f.rgb_at(r.x0+2,r.y0+2)' in f and 'catalog.entries()[i].marker()' in t
markers='FILES ROOT ENTRIES: 6|FILES_CATALOG_SELF_TEST_OK|FILES_PREVIEW_SELF_TEST_OK|FILES_LAYOUT_SELF_TEST_OK|FILES_LIVE_OPEN_OK|FILES_LIVE_PREVIEW_OK|FILES_LIVE_EMPTY_OK|FILES_LIVE_CORRUPT_OK|FILES_LIVE_RETURN_OK|FILES_LIVE_RESUME_OK'.split('|')
for m in markers:
    assert m in s+f+t
    assert all(m in (r/n).read_text() for n in ('smoke.py','smoke.ps1'))
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    script=(r/n).read_text();
    if n=='qmp-input.ps1': script=script.split('if ($BenchmarkOnly)',1)[1]
    positions=[script.index(m) for m in markers[4:]];assert positions==sorted(positions)
print('PASS: independent FAT16 catalog, guarded previews, 8-row layout and live mouse contract (fixture/model/static)')
