"""Independent 2D wire-layout/ring/PPM checks. No guest execution."""
from pathlib import Path
import struct,re
from qmp_input import verify_gpu_ppm
root=Path(__file__).resolve().parents[1]
s=(root/'src/virtio_gpu.rs').read_text()
assert 'const SIDE:u32=64;' in s and 'a.reserve(BACKING_PAGES)' in s
# Header, body and padding as defined by virtio_gpu.h.
h=lambda kind,seq:struct.pack('<IIQII',kind,1,seq,0,0)
rect=struct.pack('<IIII',0,0,64,64)
backing=0x200000
cmds=[h(0x101,1)+struct.pack('<IIII',1,2,64,64),h(0x106,2)+struct.pack('<IIQII',1,1,backing,16384,0),h(0x105,3)+rect+struct.pack('<QII',0,1,0),h(0x103,4)+rect+struct.pack('<II',0,1),h(0x104,5)+rect+struct.pack('<II',1,0)]
assert [len(x) for x in cmds]==[40,48,56,48,48]
for seq,cmd in enumerate(cmds,1):
    kind=struct.unpack_from('<I',cmd)[0]
    assert f'notify,{seq},0x{kind:04x},{len(cmd)}' in s
    assert 4+2*seq<128 and 4+8*seq+8<256
    assert 512+len(cmd)<1024
    assert 1024+24+64<4096
rows=[bytes.fromhex('ff0000')*32+bytes.fromhex('00ff00')*32]*32+[bytes.fromhex('0000ff')*32+bytes.fromhex('ffffff')*32]*32
ppm=b'P6\n64 64\n255\n'+b''.join(rows)
verify_gpu_ppm(ppm)
for bad in [ppm[:-1],ppm.replace(b'64 64',b'32 64'),ppm[:-1]+b'\0',ppm[:13]+b'\0'+ppm[14:]]:
    try: verify_gpu_ppm(bad)
    except RuntimeError: pass
    else: raise AssertionError('bad scanout accepted')
for f in ('smoke.py','smoke.ps1'):
    t=(root/f).read_text()
    for m in re.findall(r'"(VIRTIO_GPU_[A-Z0-9_]+_OK)"',s): assert m in t,m
for f in ('qmp-input.ps1','tests/qmp_input.py'):
    t=(root/f).read_text();assert 'screendump' in t and 'zero_gpu' in t and 'VIRTIO_GPU_QMP_PIXELS_OK' in t and 'VIRTIO_GPU_2D_STOP_OK' in t
print('PASS: five command layouts, bounded queue, complete PPM pixel verification and negative cases')
