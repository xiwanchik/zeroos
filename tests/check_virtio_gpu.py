"""Independent split-ring layout and modeled response; not kernel execution."""
from pathlib import Path
import struct,re
r=Path(__file__).resolve().parents[1]
s=(r/'src/virtio_gpu.rs').read_text()
vals={name:int(re.search(rf'const {name}:u(?:16|64)=(\d+);',s)[1]) for name in ('DESC','AVAIL','USED','REQ','RESP','RESPONSE','QSIZE')}
d,a,u,q,p,n,k=[vals[i] for i in ('DESC','AVAIL','USED','REQ','RESP','RESPONSE','QSIZE')]
assert d%16==a%2==u%4==0 and k==8 and n==24+16*24
ranges=[(d,d+16*k),(a,a+6+2*k),(u,u+6+8*k),(q,q+24),(p,p+n+64)]
assert all(0<=x<y<=4096 for x,y in ranges) and all(x[1]<=y[0] for x,y in zip(ranges,ranges[1:]))
page=bytearray(4096);base=0x200000
struct.pack_into('<QIHH',page,d,base+q,24,1,1)
struct.pack_into('<QIHH',page,d+16,base+p,n,2,0)
struct.pack_into('<I',page,q,0x100);struct.pack_into('<HHH',page,a,1,1,0)
page[p+n:p+n+64]=b'\xa5'*64
struct.pack_into('<I',page,p,0x1101);struct.pack_into('<IIIIII',page,p+24,0,0,1024,768,1,0)
struct.pack_into('<HHII',page,u,0,1,0,n)
assert struct.unpack_from('<HHII',page,u)==(0,1,0,408) and page[p+n:p+n+64]==b'\xa5'*64
assert 'reset(c); // always reset' in s and 'pci::virtio_gpu_dma(false' in s
for f in ('run.sh','run.ps1','smoke.py','smoke.ps1'):
    assert 'virtio-gpu-pci,disable-legacy=on,addr=06.0' in (r/f).read_text()
for marker in re.findall(r'"(VIRTIO_GPU_[A-Z_]+_OK)"',s):
    assert all(marker in (r/f).read_text() for f in ('smoke.py','smoke.ps1'))
print('PASS: split-ring layout, modeled display completion, launcher integration')
