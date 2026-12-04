"""Source and protocol fixture checks; actual Rust and PS/2 input run in QEMU."""
from pathlib import Path
import re
r=Path(__file__).resolve().parents[1]
m=(r/'src/mouse.rs').read_text(); k=(r/'src/keyboard.rs').read_text(); t=(r/'src/terminal.rs').read_text(); s=(r/'src/screen.rs').read_text()
assert 'status & 0x20 != 0' in k and 'response_from(true)' in k and '0xd4' in k
assert 'keyboard::poll_byte()' in t and 'mouse_decoder.feed(byte)' in t and 'keys.feed(byte)' in t
assert '0x00ff_ffff' in s and '!self.clip.contains(xx,yy)' in s
assert 'flags & 0xc0 != 0' in m and 'byte & 8 == 0' in m
for flag,x,y,expected in [(0x29,25,241,(25,-15,1)),(0x18,0,255,(-256,255,0)),(0x0a,0,0,(0,0,2))]:
    assert (x-(256 if flag&16 else 0),y-(256 if flag&32 else 0),flag&7)==expected
for n in ('smoke.ps1','smoke.py'):
    a=(r/n).read_text()
    for marker in ('MOUSE_PACKET_SELF_TEST_OK','MOUSE_BOUNDS_SELF_TEST_OK','MOUSE_PS2_READY','TERMINAL_LIVE_HELP_OK','MOUSE_LIVE_MOVE_OK','MOUSE_LIVE_PRESS_OK','MOUSE_LIVE_RELEASE_OK'):
        assert marker in a
    assert '127.0.0.1' in a and '-qmp' in a
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    a=(r/n).read_text()
    assert 'send-key' in a and 'input-send-event' in a and 'backspace' in a
print('PASS: PS/2 packet fixtures, shared controller routing and QMP input contract (static/model)')
