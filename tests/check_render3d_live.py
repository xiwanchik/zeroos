"""Bounded raster model equivalence and interactive/QMP source contract."""
from pathlib import Path
from fractions import Fraction
import hashlib
from check_render3d_spin import corners, faces, rot, trunc, frames
r=Path(__file__).resolve().parents[1]
total=0; candidates=0
for phase,(c,s) in enumerate(rot):
    v=[]
    for x,y,z in corners:
        a=x*c+z*s;b=z*c-x*s
        h=trunc(240*y-5*b,16);d=64+trunc(15*b+80*y,16)
        v.append((64+trunc(88*a,d),64+trunc(88*h,d),-((1<<24)//d)))
    def edge(a,b,x,y):return (b[0]-a[0])*(y-a[1])-(b[1]-a[1])*(x-a[0])
    triangles=[]
    for (a,b,c,d),color in faces:
        for idx in ((a,b,c),(a,c,d)):
            p,q,t=(v[i] for i in idx);area=edge(p,q,t[0],t[1]);sign=1 if area>=0 else -1
            triangles.append((p,q,t,abs(area),sign,color,min(p[0],q[0],t[0]),max(p[0],q[0],t[0]),min(p[1],q[1],t[1]),max(p[1],q[1],t[1])))
    rgb=bytearray()
    for y in range(1,128,2):
        for x in range(1,128,2):
            hits=[]
            for p,q,t,area,sign,color,x0,x1,y0,y1 in triangles:
                total+=1
                if not area or not(x0<=x<=x1 and y0<=y<=y1):continue
                candidates+=1
                w=[sign*edge(a,b,x,y) for a,b in ((q,t),(t,p),(p,q))]
                if min(w)>=0:hits.append((Fraction(sum(a*b[2] for a,b in zip(w,(p,q,t))),area),color))
            rgb.extend((min(hits)[1] if hits else 0x101c2c).to_bytes(3,'big'))
    assert hashlib.sha256(rgb).hexdigest()==frames[(phase-1)%8][1]
assert candidates<total//2
for name in ('smoke.ps1','smoke.py','qmp-input.ps1','tests/qmp_input.py'):
    text=(r/name).read_text()
    for mark in ('START','CYCLE','RESET','STEP','RESUME','STOP','RETURN'):assert 'GPU3D_LIVE_'+mark+'_OK' in text,name
    if name in ('qmp-input.ps1','tests/qmp_input.py'):
        for expected in ('4e25984e0ad38a98a4485950e566a086e0e5edcb9d5d80a69750eeb758bcbefd','e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3'):assert expected in text.lower()
        assert 'screendump' in text and 'GPU3D_LIVE_QMP_PIXELS_OK' in text
render=(r/'src/render3d.rs').read_text();term=(r/'src/terminal.rs').read_text();gpu=(r/'src/virtio_gpu.rs').read_text()
assert 'let ts=triangles(&v)' in render and 'x<self.min_x||x>self.max_x' in render
assert 'hz/crate::render3d::LIVE_FPS,false,0' in term and 'now.wrapping_sub(last)>=period' in term
assert 'Some(b\'n\') if paused' in term and 'phase=0;paused=true' in term
assert 'self.live3d=false;self.poison=true' in gpu and 'if was_live{serial::line("GPU3D_LIVE_STOP_OK");}' in gpu
print(f'PASS: 8 exact RGB hashes; bounding rejection {total-candidates}/{total} ({(total-candidates)/total:.2%}); interactive/QMP contract (model/static)')
