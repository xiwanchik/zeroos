"""Independent damage/clip raster model, not execution of kernel Rust."""
from pathlib import Path
import random
root=Path(__file__).resolve().parents[1]
W,H=640,480
TW,TH=260,140
full=(0,0,W,H)

def rect(x,y,w,h): return x,y,x+w,y+h
def union(a,b): return min(a[0],b[0]),min(a[1],b[1]),max(a[2],b[2]),max(a[3],b[3])
def intersection(a,b): return max(a[0],b[0]),max(a[1],b[1]),min(a[2],b[2]),min(a[3],b[3])
def task(i): return rect(W//2-140+i*144,H//2+160,136,34)
def active(scene):
    windows,order=scene
    return next((i for i in reversed(order) if windows[i][2]==0),None)
def damage(before,after):
    out=None
    def add(r):
        nonlocal out
        out=r if out is None else union(out,r)
    for i,(old,new) in enumerate(zip(before[0],after[0])):
        focus=(active(before)==i)!=(active(after)==i)
        if old!=new or focus:
            if old[2]==0: add(rect(*old[:2],TW,TH))
            if new[2]==0: add(rect(*new[:2],TW,TH))
        if old[2]!=new[2] or focus: add(task(i))
    return out

def draw(buf,scene,clip):
    def fill(r,c):
        x,y,X,Y=intersection(r,clip)
        if x>=X or y>=Y:return
        row=bytes([c])*(X-x)
        for yy in range(y,Y):buf[yy*W+x:yy*W+X]=row
    fill(full,1);fill(rect(0,0,W,48),2);fill(rect(16,H-24,234,7),3)
    for i in scene[1]:
        x,y,state=scene[0][i]
        if state:continue
        fill(rect(x,y,TW,TH),4+i);fill(rect(x,y,TW,30),6 if active(scene)==i else 2)
        fill(rect(x+10,y+8,72,14),9);fill(rect(x+TW-56,y+4,24,22),10);fill(rect(x+TW-28,y+4,24,22),11)
        fill(rect(x+12,y+48,120,7),12+i)
    for i in range(2):
        r=task(i);fill(r,6 if active(scene)==i else 2)
        fill(rect(r[0]+8,r[1]+24,42,7),14+scene[0][i][2])
    return buf

scene=(((180,220,0),(260,150,0)),(1,0))
next_scene=(((210,240,0),(260,150,0)),(1,0))
assert damage(scene,next_scene)==(180,220,470,380)
assert damage(scene,scene) is None
buf=draw(bytearray(W*H),scene,full)
rng=random.Random(20200)
for step in range(250):
    windows=list(scene[0]);order=scene[1];i=rng.randrange(2)
    x,y,state=windows[i];op=rng.randrange(4)
    if op==0: windows[i]=(rng.randrange(W-TW+1),rng.randrange(50,H-TH-48+1),state)
    elif op==1: windows[i]=(x,y,rng.randrange(3))
    elif op==2: order=(1-i,i)
    # fourth operation leaves the scene unchanged
    new=(tuple(windows),order);d=damage(scene,new)
    if d:draw(buf,new,d)
    assert buf==draw(bytearray(W*H),new,full), (step,d)
    scene=new
s=(root/'src/screen.rs').read_text();w=(root/'src/windows.rs').read_text();t=(root/'src/terminal.rs').read_text()
assert 'self.clip.intersect(Region::new(x,y,w,h))' in s and 'ptr::write_volatile(row.add(xx),color)' in s
assert 'if !self.clip.contains(xx,yy)' in s and 'pixels!=before' in s
assert 'manager.damage(&before)' in t and 'manager.draw(f.clipped(damage)' in t and 'manager.exposed_probe(&before,f,damage)' in t
assert 'old.state==State::Open' in w and 'new.state==State::Open' in w
for m in ('COMPOSITOR_CLIP_SELF_TEST_OK','COMPOSITOR_DAMAGE_SELF_TEST_OK','COMPOSITOR_LIVE_PARTIAL_SELF_TEST_OK'):
    assert m in s+w+t
    assert all(m in (root/n).read_text() for n in ('smoke.ps1','smoke.py'))
print('PASS: 250 incremental raster scenes equal full redraws (independent model); clip and live marker integration (static)')
