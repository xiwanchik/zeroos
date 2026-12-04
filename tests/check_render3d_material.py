"""Independent material reference: solve screen-space barycentrics, then divide by reciprocal depth."""
from pathlib import Path
from fractions import Fraction
import hashlib
from check_render3d_hd import vertices,rot,faces
r=Path(__file__).resolve().parents[1]

def material(phase):
    v=vertices(phase); c,s=rot[phase]; ts=[]
    for (a,b,d,e),color in faces:
        face=[a,b,d,e]
        from check_render3d_spin import corners
        nx,ny,nz=[sum(corners[j][i] for j in face)//4 for i in range(3)]
        gain=96+max(0,-(nx*c+nz*s)-1024*ny-2*(nz*c-nx*s))*144//3072
        for idx in ((0,1,2),(0,2,3)):
            p,q,t=[v[face[i]] for i in idx]; ux,uy=q[0]-p[0],q[1]-p[1];vx,vy=t[0]-p[0],t[1]-p[1];det=ux*vy-uy*vx
            if det:ts.append((p,q,t,ux,uy,vx,vy,det,color,gain,idx))
    rgb=bytearray(); tiles=set(); shades=set()
    for y in range(1,512,2):
        for x in range(1,512,2):
            hits=[]
            for i,(p,q,t,ux,uy,vx,vy,det,color,gain,idx) in enumerate(ts):
                dx,dy=x-p[0],y-p[1];a=dx*vy-dy*vx;b=ux*dy-uy*dx
                if det<0:a,b,den=-a,-b,-det
                else:den=det
                if a<0 or b<0 or a+b>den:continue
                weights=[-(den-a-b)*p[2],-a*q[2],-b*t[2]]
                hits.append((Fraction(-sum(weights),den),color,i,weights,gain,idx))
            if not hits:rgb.extend(bytes.fromhex('101c2c'));continue
            _,color,_,weights,gain,idx=min(hits);uv=[(0,0),(1,0),(1,1),(0,1)]
            tx,ty=[min(7,int(8*Fraction(sum(w*uv[j][axis] for w,j in zip(weights,idx)),sum(weights)))) for axis in (0,1)]
            tile=(tx+ty)%2; tiles.add(tile);shades.add(gain)
            tex=128 if tile else 256
            rgb.extend(((color>>shift)&255)*gain*tex//65536 for shift in (16,8,0))
    assert tiles=={0,1} and len(shades)>1
    return hashlib.sha256(rgb).hexdigest()
if __name__=='__main__':
    h=material(1);print('MATERIAL SHA256',h)
    assert h!='e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3'
    for p in ('qmp-input.ps1','tests/qmp_input.py'):
        t=(r/p).read_text().lower();assert h in t and 'gpu3d_material_on_ok' in t and 'gpu3d_material_off_ok' in t
    for p in ('smoke.ps1','smoke.py'):
        t=(r/p).read_text();assert 'GPU3D_MATERIAL_ON_OK' in t and 'GPU3D_MATERIAL_OFF_OK' in t
    s=(r/'src/render3d.rs').read_text();assert 'render_material' in s and '8*u/sum' in s and 'lights[i/2]*tex' in s
    print('PASS: checker UV, directional illumination, depth, real QMP acceptance contract (model/static)')
