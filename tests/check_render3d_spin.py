"""Independent fixed-point perspective raster model and scanout reference."""
from pathlib import Path
from fractions import Fraction
import hashlib, re
r=Path(__file__).resolve().parents[1]
# Ordered cube corners and face colors match the public demo scene.
corners=[(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]
faces=[((0,1,2,3),0x64d9ef),((4,5,6,7),0x315b91),((0,1,5,4),0x72efbd),((3,2,6,7),0x287a67),((0,3,7,4),0xe9a45b),((1,2,6,5),0xa95d45)]
rot=[(16,0),(11,11),(0,16),(-11,11),(-16,0),(-11,-11),(0,-16),(11,-11)]
def trunc(a,b):return abs(a)//b*(1 if a>=0 else -1)
def scene(phase):
    c,s=rot[phase];v=[]
    for x,y,z in corners:
        a=x*c+z*s;b=z*c-x*s
        h=trunc(240*y-5*b,16);d=64+trunc(15*b+80*y,16)
        assert 32<d<96
        v.append((64+trunc(88*a,d),64+trunc(88*h,d), (1<<24)//d))
    assert all(0<=x<=128 and 0<=y<=128 for x,y,_ in v)
    ts=[]
    for (a,b,c,d),color in faces:
        for indices in ((a,b,c),(a,c,d)):
            p,q,t=(v[i] for i in indices)
            # Barycentric coefficients via a 2x2 linear system, not the kernel's edge helper.
            ax,ay=q[0]-p[0],q[1]-p[1];bx,by=t[0]-p[0],t[1]-p[1]
            det=ax*by-ay*bx
            if not det:continue
            ts.append((p,q,t,ax,ay,bx,by,det,color))
    rgb=bytearray();covered=0
    for y in range(1,128,2):
        for x in range(1,128,2):
            hits=[]
            for p,q,t,ax,ay,bx,by,det,color in ts:
                dx,dy=x-p[0],y-p[1]
                u=dx*by-dy*bx;w=ax*dy-ay*dx
                if det<0: u,w,den=-u,-w,-det
                else:den=det
                if u>=0 and w>=0 and u+w<=den:
                    depth=Fraction((den-u-w)*p[2]+u*q[2]+w*t[2],den)
                    hits.append((-depth,color))
            color=min(hits)[1] if hits else 0x101c2c
            if hits:covered+=1
            rgb.extend(color.to_bytes(3,'big'))
    assert 400<covered<3000
    h=2166136261
    for b in rgb:h=((h^b)*16777619)&0xffffffff
    return h,hashlib.sha256(rgb).hexdigest()
frames=[scene(i%8) for i in range(1,9)]
assert len(set(frames))==8
if __name__=='__main__':
    print('FNV:',','.join(str(h) for h,_ in frames));print('SHA:',frames[-1][1])
    expected='313432413,1571631936,1877846077,3541966083,3907738321,1765578720,3036058081,1077044853'
    assert ','.join(str(h) for h,_ in frames)==expected
    assert frames[-1][1]=='8eaf2f3cbb05da564f94977212521560465feaa1efdcc78a79cffb184a9db978'
    for name in ('smoke.ps1','smoke.py'):
        text=(r/name).read_text()
        assert expected in text and 'GPU3D SPIN TOTAL TSC:' in text and 'GPU3D SPIN FPS MILLI:' in text
    for name in ('qmp-input.ps1','tests/qmp_input.py'):
        text=(r/name).read_text()
        assert frames[-1][1] in text.lower() and 'GPU3D_SPIN_STOP_OK' in text
    code=(r/'src/render3d.rs').read_text();gpu=(r/'src/virtio_gpu.rs').read_text()
    assert 'z:-(1i64<<24)/depth' in code and 'phase>=SPIN_FRAMES' in code
    assert 'self.start(side,side,true)' in gpu and 'self.transfer(Region::new(0,0,side as usize,side as usize),side,side,false)' in gpu
    print('PASS: eight distinct perspective frames, RGB FNV32 references, final QMP SHA256 and timing contract')
