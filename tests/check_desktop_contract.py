"""Geometry/event fixtures and source integration; not Rust or QEMU execution."""
from pathlib import Path
import re
r=Path(__file__).resolve().parents[1]
d=(r/'src/desktop.rs').read_text(); t=(r/'src/terminal.rs').read_text(); s=(r/'src/screen.rs').read_text()
assert 'x-self.x < self.w && y-self.y < self.h' in d
assert 'w < 640 || h < 480' in d
assert 'pub(crate) fn rgb_at' in s and 'ptr::read_volatile' in s
assert d.count('f.rgb_at(')==4
assert 'desktop_active && old.2 & 1 == 0 && pointer.buttons & 1 != 0' in t
assert 'console.restore()' in t and 'if byte == 27' in t
assert 'l.draw(f,true,frames.remaining()/256)' in t
# Verify QMP coordinates and boundary clipping for supported display sizes.
for w,h in [(640,480),(800,600),(1024,768),(1280,800),(1920,1080),(641,481)]:
    cx,cy=w//2,h//2
    info=(cx-140,cy-30,280,64); terminal=(cx-140,cy+64,280,64)
    def contains(rect,x,y):
        a,b,c,d=rect; return a<=x<a+c and b<=y<b+d
    for a,b,c,e in (info,terminal):
        assert 0<=a<a+c<=w and 0<=b<b+e<=h-40
        assert contains((a,b,c,e),a,b)
        assert not contains((a,b,c,e),a+c,b)
        assert not contains((a,b,c,e),a,b+e)
    assert contains(info,cx+25,cy+15)
    assert not contains(terminal,cx+25,cy+15)
    assert contains(terminal,cx+25,cy+105)
    assert not contains(info,cx+25,cy+105)
markers=['DESKTOP_LAYOUT_SELF_TEST_OK','DESKTOP_FRAMEBUFFER_SELF_TEST_OK','DESKTOP_LIVE_OPEN_OK','DESKTOP_LIVE_INFO_OK','DESKTOP_LIVE_TERMINAL_OK','DESKTOP_LIVE_RESUME_OK']
for m in markers:
    assert m in d+t
    for n in ('smoke.py','smoke.ps1'): assert m in (r/n).read_text()
for n in ('tests/qmp_input.py','qmp-input.ps1'):
    a=(r/n).read_text()
    assert all(m in a for m in markers[2:])
    assert '90' in a and 'input-send-event' in a
print('PASS: desktop geometry, framebuffer readback and input integration contract (static/model)')
