"""Independent checks of exFAT image and corruption cases; not Rust execution."""
from pathlib import Path
import struct,re
from make_exfat_fixture import START,COUNT,BLOCKS,CL,HEAP,FAT,N,volume
r=Path(__file__).resolve().parents[1]; raw=(r/'fixtures/nvme-test.img').read_bytes();assert len(raw)==BLOCKS*512
b=raw[START*512:(START+COUNT)*512];assert b==volume()
def u16(x,i):return struct.unpack_from('<H',x,i)[0]
def u32(x,i):return struct.unpack_from('<I',x,i)[0]
def u64(x,i):return struct.unpack_from('<Q',x,i)[0]
def roll(data,bits,skip=()):
 c=0
 for i,x in enumerate(data):
  if i not in skip:c=((c>>1)+(c%2)*(2**(bits-1))+x)%2**bits
 return c
def boot(region):
 assert region[3:11]==b'EXFAT   ' and not any(region[11:64]) and region[510:512]==b'\x55\xaa'
 assert all(u32(region,i*512+508)==0xaa550000 for i in range(1,9))
 assert all(v==roll(region[:5632],32,(106,107,112)) for v in set(struct.unpack('<128I',region[5632:6144])))
 assert struct.unpack_from('<QQIIIII',region,64)==(START,COUNT,FAT,32,HEAP,N,2)
boot(b[:6144]);boot(b[6144:12288]);assert b[:6144]==b[6144:12288]
def rejects(fn,*args):
 try:fn(*args)
 except AssertionError:return
 raise AssertionError('malformed structure accepted')
bad=bytearray(b[:6144]);bad[200]^=1;rejects(boot,bad)
def cluster(c):assert 2<=c<N+2;off=(HEAP+(c-2)*8)*512;return b[off:off+CL]
def next_c(c):return u32(b,FAT*512+c*4)
root=cluster(2);bm=cluster(u32(root,20))[:u64(root,24)];up=cluster(u32(root,52))[:u64(root,56)]
assert root[0]==0x81 and root[32]==0x82 and len(bm)==(N+7)//8 and roll(up,32)==u32(root,36)
map_=[];i=0
while i<len(up):
 v=u16(up,i);i+=2
 if v==65535 and len(map_)<65535:
  n=u16(up,i);i+=2;assert n;map_.extend(range(len(map_),len(map_)+n))
 else:map_.append(v)
assert len(map_)==65536 and all(map_[i]==ord(chr(i).upper()) for i in range(128))
def allocated(c):return 2<=c<N+2 and bool(bm[(c-2)//8]&(1<<((c-2)%8)))
assert all(allocated(c) and next_c(c)==0xffffffff for c in (2,3,4))
def entry(e):
 assert e[0]==0x85 and e[32]==0xc0 and len(e)==32*(1+e[1]) and roll(e,16,(2,3))==u16(e,2)
 n=e[35];w=b''.join(e[i+2:i+32] for i in range(64,len(e),32))[:2*n];name=w.decode('utf-16le');assert roll(name.upper().encode('utf-16le'),16)==u16(e,36)
 assert u64(e,40)==u64(e,56);return name,u32(e,52),u64(e,56),e[33]&2
files=[];p=64
while root[p]:
 n=(root[p+1]+1)*32;e=root[p:p+n];files.append(entry(e));p+=n
assert [f[0] for f in files]==['Fragmented data.bin','Contiguous file.bin','Empty.txt','Broken.bin','Free.bin']
bad=bytearray(root[64:192]);bad[66]^=1;rejects(entry,bad)
def read(f):
 name,c,n,cont=f;chain=[]
 for i in range((n+CL-1)//CL):
  assert allocated(c) and c not in chain and c not in (2,3,4);chain.append(c);c=c+1 if cont else next_c(c)
 if n and not cont:assert c==0xffffffff
 return b''.join(cluster(c) for c in chain)[:n]
assert read(files[0])==bytes((i*31+9)&255 for i in range(5000));assert read(files[1])==bytes((i*17+5)&255 for i in range(4200));assert read(files[2])==b'';rejects(read,files[3]);rejects(read,files[4])
# Range expectations from the actual fixture, including both cluster layouts.
assert read(files[0])[4080:4336]==bytes((i*31+9)&255 for i in range(4080,4336))
assert read(files[1])[4080:4336]==bytes((i*17+5)&255 for i in range(4080,4200))
assert read(files[0])[4900:5156]==bytes((i*31+9)&255 for i in range(4900,5000))
assert read(files[0])[2**64-1:]==b''
s=(r/'src/exfat.rs').read_text();assert 'impl<B:Backend> Filesystem for Exfat' in s and 'crate::exfat::self_test' in (r/'src/gpt.rs').read_text()
for m in re.findall(r'"(EXFAT_[A-Z_]+_OK)"',s):assert all(m in (r/f).read_text() for f in ('smoke.py','smoke.ps1'))
print('PASS: exFAT primary/backup boot checksums, bitmap, upcase, long names, file sets, fragmented/contiguous reads, cycle/free-cluster rejection (fixture/model/static)')
