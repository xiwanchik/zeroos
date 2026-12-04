"""Independent Python geometry model; Rust/QEMU execution is separate."""
from fractions import Fraction as F
from pathlib import Path
import hashlib, re
r=Path(__file__).resolve().parents[1]
s=(r/'src/render3d.rs').read_text()
vertices=[(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]
v=[(2*(32+12*x+7*z),2*(32+12*y-5*z),-7*x+5*y+12*z) for x,y,z in vertices]
faces=[((0,1,2,3),0x64d9ef),((4,5,6,7),0x315b91),((0,1,5,4),0x72efbd),((3,2,6,7),0x287a67),((0,3,7,4),0xe9a45b),((1,2,6,5),0xa95d45)]
triangles=[(v[a],v[b],v[c],color) for (a,b,c,d),color in faces for a,b,c in [(a,b,c),(a,c,d)]]
def edge(a,b,x,y): return (b[0]-a[0])*(y-a[1])-(b[1]-a[1])*(x-a[0])
def pixel(x,y,ts):
    hits=[]
    for a,b,c,color in ts:
        area=edge(a,b,c[0],c[1]); sign=1 if area>0 else -1
        if area==0: continue
        w=[sign*edge(u,v,x,y) for u,v in [(b,c),(c,a),(a,b)]]
        if min(w)>=0: hits.append((F(sum(t*v[2] for t,v in zip(w,[a,b,c])),abs(area)),color))
    return min(hits)[1] if hits else 0x101c2c
rgb=bytearray();covered=0
for y in range(64):
    for x in range(64):
        actual=pixel(2*x+1,2*y+1,triangles)
        assert actual==pixel(2*x+1,2*y+1,reversed(triangles))
        u=F(2*x+1,2)-32;v0=F(2*y+1,2)-32
        lo=max(F(-1),(u-12)/7,(-12-v0)/5);hi=min(F(1),(u+12)/7,(12-v0)/5)
        expected=0x101c2c
        if lo<=hi:
            covered+=1;xx=(u-7*lo)/12;yy=(v0+5*lo)/12
            c=[]
            for val,a,b in [(lo,faces[0][1],faces[1][1]),(yy,faces[2][1],faces[3][1]),(xx,faces[4][1],faces[5][1])]:
                if val==-1:c.append(a)
                if val==1:c.append(b)
            expected=min(c)
        assert actual==expected,(x,y,actual,expected)
        rgb.extend(actual.to_bytes(3,'big'))
assert covered==1154 and 'count==1154' in s
assert hashlib.sha256(rgb).hexdigest()=='d33f146bb4d55737af3a59783c6083ce0e65f408f10a83ce60f3537ca460defc'
assert 'n*bd<bn*d' in s and 'pixel(&v,x,y,true)' in s and 'area==0' in s
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    assert 'd33f146bb4d55737af3a59783c6083ce0e65f408f10a83ce60f3537ca460defc' in (r/n).read_text().lower()
for marker in ('GPU3D_DEPTH_OK','GPU3D_SCANOUT_OK','GPU3D_STOP_OK'):
    for n in ('src/virtio_gpu.rs','smoke.ps1','smoke.py'): assert marker in (r/n).read_text()
assert 'scene3d=false' in (r/'src/virtio_gpu.rs').read_text()
print('PASS: independent triangle and ray-box models agree on all 4096 pixels, order-independent depth and QMP contract')
