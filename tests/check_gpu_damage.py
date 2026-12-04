"""Host model for clipped partial VirtIO GPU transfers, not Rust execution."""
from pathlib import Path
import struct
r=Path(__file__).resolve().parents[1]
s=(r/'src/virtio_gpu.rs').read_text()
assert 'w64(p,REQ+40,offset)' in s
assert s.count('damage_rect(p,x,y,rw,rh)')==2
assert 'if x==0&&y==0&&rw==w{rh=h;}' in s
assert 'end>stride*u64::from(h)||end>BACKING_BYTES as u64' in s
def region(d,w,h):
    if not (0<w<=1280 and 0<h<=800):return None
    x,y,x1,y1=d
    x,y,x1,y1=min(x,w),min(y,h),min(x1,w),min(y1,h)
    rw,rh=x1-x,y1-y
    if rw<=0 or rh<=0:return None
    if x==0 and y==0 and rw==w:rh=h
    offset=(y*w+x)*4
    end=offset+(rh-1)*w*4+rw*4
    assert end<=w*h*4<=4096000
    return x,y,rw,rh,offset,rw*rh*4
assert region((0,0,0,1),1280,800) is None
assert region((1280,800,9999,9999),1280,800) is None
assert region((1279,799,9999,9999),1280,800)==(1279,799,1,1,4095996,4)
assert region((0,0,1280,1),1280,800)==(0,0,1280,800,0,4096000)
assert region((50,100,340,260),1280,800)[-1]==185600
# Independent row-copy model with distinct source pixels and untouched guards.
w,h=13,9
src=bytes((i%251 for i in range(w*h*4)))
for d in ((3,2,9,7),(0,1,w,3),(0,0,w,1),(12,8,50,50),(0,0,4,3)):
    x,y,rw,rh,off,n=region(d,w,h)
    req=struct.pack('<IIIIQII',x,y,rw,rh,off,1,0)
    assert len(req)==32 and struct.unpack_from('<Q',req,16)[0]==off
    dst=bytearray(b'\xff'*(w*h*4))
    for row in range(rh):
        o=off+row*w*4
        dst[o:o+rw*4]=src[o:o+rw*4]
    for yy in range(h):
        for xx in range(w):
            i=(yy*w+xx)*4
            assert dst[i:i+4]==(src[i:i+4] if x<=xx<x+rw and y<=yy<y+rh else b'\xff'*4)
for f in ('smoke.ps1','smoke.py'):
    t=(r/f).read_text()
    assert 'VIRTIO_GPU_PARTIAL_TRANSFER_OK' in t and '185600' in t and 'VIRTIO GPU UPDATE TSC:' in t
print('PASS: clipped damage, stride/offset, guarded row copies, QEMU full-width fallback and smoke metrics')
