"""Geometry and source integration check; actual application launch is tested in QEMU."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
a=(root/'src/applications.rs').read_text(); t=(root/'src/terminal.rs').read_text()
for w,h in [(640,480),(641,481),(800,600),(1281,800),(1920,1080)]:
    cx,cy=w//2,h//2
    x,y=cx+25,cy+105
    for dx,dy in [(-125,-110),(30,20),(172,0),(-222,155),(254,-155),(-100,0)]:x+=dx;y+=dy
    assert (x,y)==(cx+34,cy+15)
    assert cx-140<=x<cx+140 and cy-30<=y<cy+34
    assert cy+167<h-40
assert t.count('registry.launch(frames,app)')==3
assert 'user::disk_app_self_test(frames, app)' in a and 'frames.remaining()!=before' in a
assert a.index('frames.remaining()!=before')<a.index('self.completed=next')
assert 'Registry::contains(&line[4..])' in t
assert 'APPS_SELF_TEST_FAILED' in t
for marker in 'APPS_LAYOUT_SELF_TEST_OK APPS_REGISTRY_SELF_TEST_OK APPS_LIVE_TERMINAL_OK APPS_LIVE_OPEN_OK APPS_LIVE_GUI_OK APPS_LIVE_RECLAIM_OK APPS_LIVE_RETURN_OK APPS_LIVE_RESUME_OK'.split():
    assert marker in a+t
    assert all(marker in (root/n).read_text() for n in ('smoke.ps1','smoke.py'))
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    s=(root/n).read_text(); assert s.index('APPS_LIVE_TERMINAL_OK')<s.index('APPS_LIVE_GUI_OK')<s.index('APPS_LIVE_RESUME_OK')
assert len(re.findall(r"'([^']+)'",(root/'smoke.ps1').read_text().split('$markers = @(')[1].split(')\n')[0]))==420
print('PASS: application geometry, shared launcher and live test accounting (static/model)')
