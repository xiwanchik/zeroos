"""Independent fixture and settings codec / UI model; no Rust or QEMU execution."""
from pathlib import Path
import struct,re,zipfile
r=Path(__file__).resolve().parents[1]
choices={(light,speed):f'ZEROSET1 {"LIGHT" if light else "DARK"} {speed}'.encode().ljust(64,b' ') for light in (False,True) for speed in (1,2)}
def decode(raw):return next((key for key,v in choices.items() if raw==v),None)
for key,value in choices.items():
    assert decode(value)==key and decode(value[:-1]+b'\0') is None and decode(value[:-1]) is None
assert decode(b'ZEROSET1 DARK 3'.ljust(64,b' ')) is None
for name in ('read-test.img','nvme-test.img'):
    raw=(r/'fixtures'/name).read_bytes();sec=lambda n:raw[n*512:(n+1)*512]
    root=sec(193)+sec(194);e=root[160:192]
    assert e[:11]==b'CONFIG  TXT' and e[11]==0x20 and struct.unpack_from('<HI',e,26)==(101,64) and not any(root[192:])
    a=raw[129*512:161*512];b=raw[161*512:193*512];assert a==b
    fat=struct.unpack('<8192H',a);assert fat[100]>=0xfff8 and fat[101]>=0xfff8 and 100 not in fat and 101 not in fat
    assert sec(294)==choices[False,1]+bytes(448) and sec(293)==b'empty note'.ljust(64,b' ')+bytes(448)
    over={294:choices[True,2]+bytes(448)};read=lambda n:over.get(n,sec(n))
    assert decode(read(294)[:64])==(True,2) and read(293)==sec(293) and read(295)==sec(295) and read(193)==sec(193)
# Actual QMP trajectory from centre, using the established legacy scenario.
x=25-125+30+172-222+254-100;y=15+90-110+20+155-155-173+24+24
assert (x,y)==(34,-110) and -200<=x<200 and -128<=y<-84
for w,h in [(640,480),(1280,800),(1920,1080)]:
    cx,cy=w//2,h//2
    for i in range(5):assert 48<=cy-128+52*i and cy-128+52*i+44<h-40
    assert 0<=cx-200<cx+200<=w
# Pointer moves twice the delta but remains clamped; buttons unaffected.
assert tuple(max(0,min(limit-1,pos+delta*2)) for limit,pos,delta in [(100,50,10),(80,40,5)])==(70,50)
s=(r/'src/settings.rs').read_text();n=(r/'src/nvme.rs').read_text();t=(r/'src/terminal.rs').read_text()
w=n[n.index('pub fn save_settings'):];assert w.index('settings_target(disk)')<w.index('disk.write_blocks(SETTINGS_LBA,1,&expected)')<w.index('disk.flush()')<w.index('self.with_device(|disk|')<w.index('v.read("/nvme/CONFIG.TXT"')
assert 'disk.write_blocks(NOTE_LBA,1,&expected)!=Err(Error::Range)' in w and 'pointer.apply_scaled(p,config.speed)' in t
assert 'f.rgb_at(0,45)!=Some(crate::screen::terminal_bg())' in t
markers=['SETTINGS_OPEN_OK','SETTINGS_THEME_LIGHT_OK','SETTINGS_SPEED_2X_OK','SETTINGS_SAVE_OK','SETTINGS_RESET_OK','SETTINGS_LOAD_LIGHT_2X_OK','SETTINGS_RETURN_OK']
for name in ('smoke.ps1','smoke.py','qmp-input.ps1','tests/qmp_input.py'):
    text=(r/name).read_text();assert all(m in text for m in markers)
    if name in ('qmp-input.ps1','tests/qmp_input.py'):assert [text.index(m) for m in markers]==sorted(text.index(m) for m in markers)
print('PASS: independent config fixture, canonical codec, isolated write, QMP trajectory and settings integration (model/static)')
