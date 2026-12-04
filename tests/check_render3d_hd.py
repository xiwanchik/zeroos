"""Independent 256x256 live reference; old 64x64 benchmark remains unchanged."""
from pathlib import Path
import hashlib, math, re
from fractions import Fraction
r=Path(__file__).resolve().parents[1]
from check_render3d_spin import corners, faces, trunc
rot=[(round(1024*math.cos(i*math.tau/32)),round(1024*math.sin(i*math.tau/32))) for i in range(32)]
def vertices(phase):
    c,s=rot[phase];v=[]
    for x,y,z in corners:
        a=x*c+z*s;b=z*c-x*s
        h=trunc(15360*y-5*b,16);d=4096+trunc(15*b+5120*y,16)
        assert 2400<d<5800
        v.append((256+trunc(352*a,d),256+trunc(352*h,d),-((1<<30)//d)))
    assert all(0<=x<=512 and 0<=y<=512 for x,y,_ in v)
    return v
assert len({tuple(vertices(i)) for i in range(32)})==32
# Conservative bound for cross multiplication of rational interpolated depth.
assert 512**2*2 * ((1<<30)//2400) * (512**2*2) < 2**63

def scene(phase):
    v=vertices(phase);ts=[]
    for (a,b,c,d),color in faces:
        for idx in ((a,b,c),(a,c,d)):
            p,q,t=(v[i] for i in idx)
            ax,ay=q[0]-p[0],q[1]-p[1];bx,by=t[0]-p[0],t[1]-p[1]
            det=ax*by-ay*bx
            if det:ts.append((p,ax,ay,bx,by,det,q[2],t[2],color))
    rgb=bytearray();covered=0
    for y in range(1,512,2):
        for x in range(1,512,2):
            hits=[]
            for p,ax,ay,bx,by,det,qz,tz,color in ts:
                dx,dy=x-p[0],y-p[1];u=dx*by-dy*bx;w=ax*dy-ay*dx
                if det<0:u,w,den=-u,-w,-det
                else:den=det
                if u>=0 and w>=0 and u+w<=den:
                    hits.append((Fraction((den-u-w)*p[2]+u*qz+w*tz,den),color))
            if hits:covered+=1
            rgb.extend((min(hits)[1] if hits else 0x101c2c).to_bytes(3,'big'))
    assert 4000<covered<48000
    return hashlib.sha256(rgb).hexdigest()
if __name__=='__main__':
    hashes=[scene(i) for i in (0,1)]
    print('HD HASHES',*hashes)
    assert hashes[0]!=hashes[1]
    for name in ('qmp-input.ps1','tests/qmp_input.py'):
        s=(r/name).read_text().lower()
        assert all(h in s for h in hashes) and '65536' in s and '196608' in s
    s=(r/'src/render3d.rs').read_text()
    assert 'LIVE_SIDE:u32=256' in s and 'LIVE_FPS:u64=32' in s
    assert ','.join(f'({a},{b})' for a,b in rot) in s
    g=(r/'src/virtio_gpu.rs').read_text();assert 'render3d::LIVE_SIDE' in g and 'render3d::render_live' in g
    for name in ('smoke.ps1','smoke.py'):assert 'GPU3D_LIVE_HD_OK' in (r/name).read_text()
    print('PASS: 32 distinct poses, two independently rasterized 256x256 RGB references, depth arithmetic and test contract')
