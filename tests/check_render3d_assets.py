"""Independent bounded binary asset decoder and perspective RGB reference."""
from pathlib import Path
from fractions import Fraction
import hashlib, struct
from check_render3d_hd import rot, trunc
r=Path(__file__).resolve().parents[1]
model=(r/'apps/assets/pyramid.zm').read_bytes(); texture=(r/'apps/assets/pyramid.zt').read_bytes()
def mesh(data):
    if len(data)<6 or data[:4]!=b'ZM01':raise ValueError('header')
    n,t=data[4:6]
    if not 3<=n<=16 or not 1<=t<=24 or len(data)!=6+3*n+6*t:raise ValueError('size')
    v=[tuple(x-1 for x in data[i:i+3]) for i in range(6,6+3*n,3)]
    if any(abs(x)>1 for p in v for x in p):raise ValueError('coordinate')
    f=[]
    for i in range(6+3*n,len(data),6):
        a,b,c,*rgb=data[i:i+6]
        if max(a,b,c)>=n or len({a,b,c})!=3:raise ValueError('index')
        u=[x-y for x,y in zip(v[b],v[a])];w=[x-y for x,y in zip(v[c],v[a])]
        if all(u[i]*w[j]==u[j]*w[i] for i,j in [(0,1),(0,2),(1,2)]):raise ValueError('degenerate')
        f.append((a,b,c,tuple(rgb)))
    return v,f
def tex(data):
    if len(data)<6 or data[:4]!=b'ZT01':raise ValueError('header')
    w,h=data[4:6]
    if not 1<=w<=32 or not 1<=h<=32 or len(data)!=6+3*w*h:raise ValueError('size')
    return w,h,data[6:]
def rejected(fn,blob):
    try:fn(blob)
    except ValueError:return
    raise AssertionError('accepted invalid asset')
def scene(phase):
    verts,faces=mesh(model);w,h,pixels=tex(texture);c,s=rot[phase];v=[]
    for x,y,z in verts:
        a=x*c+z*s;b=z*c-x*s;cy=trunc(15360*y-5*b,16);d=4096+trunc(15*b+5120*y,16)
        v.append((256+trunc(352*a,d),256+trunc(352*cy,d),-((1<<30)//d)))
    ts=[]
    for a,b,c,tint in faces:
        p,q,t=v[a],v[b],v[c];ux,uy=q[0]-p[0],q[1]-p[1];vx,vy=t[0]-p[0],t[1]-p[1];det=ux*vy-uy*vx
        if det:ts.append((p,q,t,ux,uy,vx,vy,det,tint))
    rgb=bytearray();colors=set();covered=0
    for y in range(1,512,2):
        for x in range(1,512,2):
            hits=[]
            for i,(p,q,t,ux,uy,vx,vy,det,tint) in enumerate(ts):
                dx,dy=x-p[0],y-p[1];a=dx*vy-dy*vx;b=ux*dy-uy*dx
                if det<0:a,b,den=-a,-b,-det
                else:den=det
                if a<0 or b<0 or a+b>den:continue
                weights=[-(den-a-b)*p[2],-a*q[2],-b*t[2]]
                hits.append((Fraction(-sum(weights),den),tint,i,weights))
            if not hits:rgb.extend(bytes.fromhex('101c2c'));continue
            _,tint,_,weights=min(hits);total=sum(weights);tx=min(w-1,w*weights[1]//total);ty=min(h-1,h*weights[2]//total)
            col=tuple(a*b//255 for a,b in zip(pixels[3*(ty*w+tx):3*(ty*w+tx)+3],tint));rgb.extend(col);colors.add(col);covered+=1
    assert covered>3000 and len(colors)>8
    return hashlib.sha256(rgb).hexdigest()
if __name__=='__main__':
    for fn,data in ((mesh,model),(tex,texture)):
        for i in range(len(data)):rejected(fn,data[:i])
        rejected(fn,data+b'\x00');rejected(fn,b'FAIL'+data[4:])
    for idx,value in ((4,17),(5,25),(6,3),(21,255),(22,model[21])):
        b=bytearray(model);b[idx]=value;rejected(mesh,b)
    b=bytearray(texture);b[4]=0;rejected(tex,b)
    h=scene(1);print('ASSET SHA256',h)
    for name in ('qmp-input.ps1','tests/qmp_input.py'):
        s=(r/name).read_text().lower();assert h in s and 'gpu3d_asset_load_ok' in s and 'gpu3d_asset_return_ok' in s
    for name in ('smoke.ps1','smoke.py'):
        s=(r/name).read_text();assert 'GPU3D_ASSET_LOAD_OK' in s and 'GPU3D_ASSET_RETURN_OK' in s
    print('PASS: independent asset parsing, malformed data, perspective texture sampling and QMP contract (model/static)')
