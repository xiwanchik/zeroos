"""Independent geometry / input trajectory model; actual Rust execution is a QEMU test."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
for w,h in [(640,480),(800,600),(1024,768),(1280,800),(1920,1080),(641,481)]:
    cx,cy=w//2,h//2
    a=[cx-140,cy-20]; b=[cx-60,cy-90]
    def contains(rect,x,y): return rect[0]<=x<rect[0]+260 and rect[1]<=y<rect[1]+140
    x,y=cx+25,cy+105
    assert contains(a,x,y) and not contains(b,x,y)
    x-=125;y-=110
    assert contains(a,x,y) and y-a[1]<30 and x-a[0]<204
    x+=30;y+=20;a[0]+=30;a[1]+=20
    x+=172;assert 204<=x-a[0]<228 and 0<=y-a[1]<30
    x-=222;y+=155;assert cx-140<=x<cx-4 and cy+160<=y<cy+194
    x+=254;y-=155;assert 232<=x-a[0]<256 and 0<=y-a[1]<30
    assert 0<=a[0]<=w-260 and 50<=a[1]<=h-140-48
    assert cy+194<=h-24
s=(r/'src/windows.rs').read_text(); t=(r/'src/terminal.rs').read_text()
assert 'self.order=[1-id,id]' in s and '.iter().rev()' in s and 'self.drag=None' in s
assert 'f.rgb_at(tx,ty)' in s and 'f.rgb_at(a.x+2,a.y+2)' in s
assert 'manager.input(pointer.x,pointer.y' in t and 'manager.draw(f.clipped(damage),frames.remaining()/256)' in t
markers='WM_STATE_SELF_TEST_OK WM_LIVE_OPEN_OK WM_LIVE_FOCUS_OK WM_LIVE_DRAG_OK WM_LIVE_MINIMIZE_OK WM_LIVE_RESTORE_OK WM_LIVE_CLOSE_OK WM_LIVE_RETURN_OK WM_LIVE_RESUME_OK'.split()
for m in markers:
    assert m in s+t
    for n in ('smoke.ps1','smoke.py'): assert m in (r/n).read_text()
    if m!=markers[0]:
        for n in ('qmp-input.ps1','tests/qmp_input.py'): assert m in (r/n).read_text()
print('PASS: window geometry, QMP trajectory, state and framebuffer contract (model/static)')
