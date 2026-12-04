"""Independent ELF fixture, geometry and ABI contract; not a Rust/QEMU test."""
from pathlib import Path
import struct
root=Path(__file__).resolve().parents[1]
raw=(root/'apps/graphics.elf').read_bytes()
assert raw[:9]==b'\x7fELF\x02\x01\x01\0\0'
assert struct.unpack_from('<HHI',raw,16)==(2,62,1)
entry,ph=struct.unpack_from('<QQ',raw,24);assert entry==0x400000000000 and ph==64
kind,flags,off,va,pa,fs,ms,align=struct.unpack_from('<II6Q',raw,ph)
assert (kind,flags,off,va,pa,align)==(1,5,4096,entry,entry,4096) and 0<fs<=ms<=4096
code=raw[off:off+fs];assert code.count(b'\xcd\x80')==11
rects=[(0,0,320,200,0x192a40),(16,16,288,168,0x27445a),(32,32,120,100,0x65efbd),(168,32,120,100,0x315b91)]
assert code.endswith(b''.join(struct.pack('<5I',*r) for r in rects+[(0xffffffff,0,2,1,0xffffff)]))
queue=[]
def push(r):
    x,y,w,h,rgb=r
    if not w or not h or x+w>320 or y+h>200 or rgb>0xffffff:return -22
    if len(queue)==4:return -28
    queue.append(r);return 0
for r in [(0,0,0,1,0),(0xffffffff,0,2,1,0),(0,199,1,2,0),(0,0,1,1,0x1000000)]:assert push(r)==-22
for r in rects:assert push(r)==0
assert push(rects[0])==-28 and queue==rects
for w,h in [(640,480),(1280,800),(1920,1080)]:
    x,y=(w-320)//2,(h-200)//2
    def pixel(px,py):
        rgb=0x101c2c
        for a,b,c,d,color in queue:
            if x+a<=px<x+a+c and y+b<=py<y+b+d:rgb=color
        return rgb
    assert [pixel(x+a,y+b) for a,b in [(0,0),(20,20),(40,40),(180,40),(-1,0),(320,0)]]==[0x192a40,0x27445a,0x65efbd,0x315b91,0x101c2c,0x101c2c]
u=(root/'src/user.rs').read_text();g=(root/'src/graphics.rs').read_text();t=(root/'src/terminal.rs').read_text()
assert u.index('len != crate::graphics::REQUEST_SIZE')<u.index('!valid_user_read(base,ptr,len')<u.index('batch.push(raw)')
assert 'write_volatile(addr_of_mut!(GFX_BATCH),None)' in u and 'p.destroy(frames)' in u[u.index('pub unsafe fn graphics_demo'):]
assert 'f.clipped(Region::new' in g and 'r.x.checked_add(r.w)' in g and 'r.y.checked_add(r.h)' in g
assert t.index('crate::user::graphics_demo(frames)')<t.index('batch.present(f)')
for m in ('GFX_RING3_EXECUTION_OK','GFX_REQUEST_REJECTION_OK','GFX_PROCESS_RECLAIM_OK','GFX_FRAMEBUFFER_OK','GFX_LIVE_OPEN_OK','GFX_RETURN_OK'):
    assert m in u+g+t
    assert all(m in (root/n).read_text() for n in ('smoke.ps1','smoke.py'))
print('PASS: independently linked graphics ELF, bounded queue model, 6 framebuffer probes and ABI contract (static/model)')
