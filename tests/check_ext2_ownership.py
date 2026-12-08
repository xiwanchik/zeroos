"""Independent raw fixture ownership audit (not guest execution or e2fsck)."""
from pathlib import Path
import struct
r=Path(__file__).resolve().parents[1]
B=4096
raw=(r/'fixtures/ext2-nvme-double.img').read_bytes()

def audit(a):
    u16=lambda p:struct.unpack_from('<H',a,p)[0]
    u32=lambda p:struct.unpack_from('<I',a,p)[0]
    blocks,bpg,ipg=u32(1028),u32(1056),u32(1064)
    assert (blocks,bpg,ipg)==(256,128,32)
    def require(ok):
        if not ok: raise ValueError('ownership mismatch')
    allocated=set(); live=set(); owners={}; groups=[]
    def claim(b,n):
        require(b in allocated and b not in owners);owners[b]=n
    for g in range(2):
        d=B+32*g;bb,ib,it=map(u32,(d,d+4,d+8));groups.append((d,it))
        gb={g*bpg+k for k in range(bpg) if a[bb*B+k//8]&(1<<(k%8))}
        gi={g*ipg+k+1 for k in range(ipg) if a[ib*B+k//8]&(1<<(k%8))}
        allocated|=gb;live|=gi
        require(len(gb)==bpg-u16(d+12) and len(gi)==ipg-u16(d+14))
        for b in (g*bpg,g*bpg+1,bb,ib,it):claim(b,0)
    def pos(n):return groups[(n-1)//ipg][1]*B+(n-1)%ipg*128
    reserved=set(range(1,11))-{2}
    for n in reserved:require(n in live and not any(a[pos(n):pos(n)+128]))
    parents={2:2};dirs=[0,0];queue=[2]
    for n in queue:
        require(n in live);p=pos(n);mode=u16(p)&0xf000;links=u16(p+26)
        size=u32(p+4)|(u32(p+108)<<32 if mode==0x8000 else 0)
        used=(size+B-1)//B;data=[];before=len(owners)
        def add(b,k):
            if b:require(k<used);claim(b,n);data.append(b)
        for k in range(12):add(u32(p+40+k*4),k)
        def indirect(b,base,depth):
            if not b:return
            require(base<used);claim(b,n)
            for k,child in enumerate(struct.unpack_from('<1024I',a,b*B)):
                if depth==1:add(child,base+k)
                elif child:indirect(child,base+k*1024,1)
        indirect(u32(p+88),12,1);indirect(u32(p+92),1036,2)
        require(not u32(p+96) and (len(owners)-before)*8==u32(p+28))
        if mode==0x8000:require(links==1);continue
        require(mode==0x4000 and len(data)==used);dirs[(n-1)//ipg]+=1
        dots=[];subdirs=0;names=set()
        for b in data:
            off=0
            while off<B:
                child,l,k,t=struct.unpack_from('<IHBB',a,b*B+off);require(l>=8 and l%4==0 and off+l<=B and k<=l-8)
                name=a[b*B+off+8:b*B+off+8+k];off+=l
                if not child:continue
                if name in (b'.',b'..'):
                    require(t==2 and child==(n if name==b'.' else parents[n]));dots.append(name);continue
                require(bytes(name) not in names);names.add(bytes(name))
                require(child in live and child>=11 and child not in parents and t in (1,2))
                require(u16(pos(child))&0xf000==(0x4000 if t==2 else 0x8000))
                parents[child]=n;queue.append(child);subdirs+=t==2
        require(sorted(dots)==[b'.',b'..'] and links==2+subdirs)
    require(set(owners)==allocated and set(parents)|reserved==live)
    require(dirs==[u16(d+16) for d,_ in groups])
    return len(owners),len(parents)

assert audit(raw)==(254,10)
for off,value in [(4*B+10*128+40,6),(38*B+56,0),(132*B+5*128+26,(72<<16)|2),(B+16,4)]:
    bad=bytearray(raw);struct.pack_into('<I',bad,off,value)
    try:audit(bad)
    except ValueError:pass
    else:raise AssertionError((off,value))
for f in ('smoke.py','smoke.ps1'):
    text=(r/f).read_text()
    for marker in ('ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4','ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64'):
        assert text.count(marker)==1
assert 'ZEROOS_QMP_PREVIOUS_POLL_TIMER' in (r/'qmp-input.ps1').read_text()
print('PASS: independent full allocation ownership map, 254 allocated blocks / 10 reachable inodes; four fault rejections; both marker gates')
