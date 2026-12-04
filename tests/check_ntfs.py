"""Independent checks of old and extended synthetic NTFS structures (not Rust execution)."""
from pathlib import Path
import struct,re
from make_ntfs_fixture import START,COUNT,BLOCKS,volume,expanded_volume
p=Path(__file__).resolve().parents[1]; raw=(p/'fixtures/nvme-test.img').read_bytes(); assert len(raw)>=BLOCKS*512
image=raw[START*512:(START+COUNT)*512];assert image==expanded_volume()
u16=lambda x,o:struct.unpack_from('<H',x,o)[0];u32=lambda x,o:struct.unpack_from('<I',x,o)[0];u64=lambda x,o:struct.unpack_from('<Q',x,o)[0]

def rejects(fn,*args):
 try:fn(*args)
 except AssertionError:return
 raise AssertionError('malformed structure accepted')

def fix(r,magic):
 r=bytearray(r);assert r[:4]==magic and len(r)%512==0 and u16(r,6)==len(r)//512+1
 o=u16(r,4);seq=r[o:o+2];assert seq!=b'\0\0'
 for i in range(1,len(r)//512+1):
  e=i*512-2;assert r[e:e+2]==seq;r[e:e+2]=r[o+2*i:o+2*i+2]
 return r

def attrs(r):
 o=u16(r,20);end=u32(r,24)
 while u32(r,o)!=0xffffffff:
  n=u32(r,o+4);assert n>=24 and n%8==0 and o+n<=end;a=r[o:o+n];yield u32(a,0),a;o+=n

def res(a):assert a[8]==0;off=u16(a,20);return a[off:off+u32(a,16)]

def verify(b,external):
 assert b[3:11]==b'NTFS    ' and b[:512]==b[-512:] and u16(b,11)==512 and b[13]==8 and b[64]==246 and u64(b,40)==COUNT-1
 cl=512*b[13];mft=u64(b,48)*cl
 def runs(a):
  assert a[8]==1 and u64(a,16)==0;off=u16(a,32);lcn=0;out=[]
  while a[off]:
   t=a[off];off+=1;n,d=t&15,t>>4;assert 1<=n<=8 and 1<=d<=8 and off+n+d<=len(a)
   count=int.from_bytes(a[off:off+n],'little');off+=n;lcn+=int.from_bytes(a[off:off+d],'little',signed=True);off+=d
   assert count>0 and 0<=lcn<u64(b,40)//8 and lcn+count<=u64(b,40)//8
   assert all(lcn+count<=l or l+q<=lcn for l,q in out);out.append((lcn,count))
  assert sum(n for _,n in out)*cl==u64(a,40) and sum(n for _,n in out)==u64(a,24)+1
  return out
 def stream(a):return b''.join(b[l*cl:(l+c)*cl] for l,c in runs(a))[:u64(a,48)]
 m=fix(b[mft:mft+1024],b'FILE');ma=dict(attrs(m))[0x80];assert runs(ma)==([(4,4),(32,4)] if external else [(4,8)]) and u64(ma,48)==32768
 assert b[mft:mft+1024]==b[u64(b,56)*cl:u64(b,56)*cl+1024]
 mbytes=stream(ma)
 if external:assert mbytes[4*cl-16:4*cl+16]==bytes(range(32))
 def record(n):return fix(mbytes[1024*n:1024*(n+1)],b'FILE')
 root=record(5);assert u16(root,22)==3;ra=dict(attrs(root));idx=res(ra[0x90]);assert u32(idx,0)==0x30 and u32(idx,4)==1 and idx[28]==int(external)
 seen=set();entries=[]
 def walk(h,internal,bitmap=b'\0'):
  assert h[12]==internal;pos=u32(h,0);end=u32(h,4);assert 16<=pos<=end<=u32(h,8)<=len(h)
  while pos<end:
   n=u16(h,pos+8);k=u16(h,pos+10);flags=u16(h,pos+12);child=flags&1;last=flags&2;assert child==internal and n>=16+8*child and n%8==0 and pos+n<=end and k<=n-16-8*child
   if child:
    vcn=u64(h,pos+n-8);assert vcn<64 and vcn not in seen and vcn<len(alloc)//cl and bitmap[vcn//8]&(1<<(vcn%8));seen.add(vcn)
    leaf=fix(alloc[vcn*cl:(vcn+1)*cl],b'INDX');assert u64(leaf,16)==vcn;walk(leaf[24:],0)
   if last:assert pos+n==end and k==0;return
   key=h[pos+16:pos+16+k];name=key[66:66+key[64]*2].decode('utf-16le');ref=u64(h,pos);assert u64(key,0)==(1<<48)|5
   r=record(ref&((1<<48)-1));assert u16(r,16)==ref>>48
   a=dict(attrs(r));assert res(a[0x30])==key;data=a[0x80];size=u64(key,48)
   if data[8]==0:content=res(data)
   else:assert runs(data)==[(100,1),(60,1)];content=stream(data)
   assert len(content)==size;entries.append((name,content));pos+=n
  raise AssertionError('missing end entry')
 alloc=stream(ra[0xa0]) if external else b''
 if external:
  bitmap=res(ra[0xb0]);assert bitmap==b'\x01';walk(idx[16:],1,bitmap);assert seen=={0}
  rejects(walk,idx[16:],1,bitmap) # repeated child
  seen.clear();rejects(walk,idx[16:],1,b'\0')
  bad=bytearray(alloc);bad[1022]^=1;rejects(fix,bad,b'INDX')
 else:walk(idx[16:],0)
 assert entries==[('FRAG.BIN',bytes((i*37+11)&255 for i in range(5000))),('SMALL.TXT',b'Hello from NTFS!\r\n')]
 bad=bytearray(b[mft:mft+1024]);bad[510]^=1;rejects(fix,bad,b'FILE')
 bad=bytearray(dict(attrs(record(24)))[0x80]);bad[66]=255;bad[69]=128;rejects(runs,bad)
verify(volume(),False);verify(image,True)
s=(p/'src/ntfs.rs').read_text();g=(p/'src/gpt.rs').read_text();assert 'crate::ntfs::self_test(&mut dev)' in g and 'Filesystem for Ntfs' in s and 'vfs.read("/ntfs/FRAG.BIN"' in s
for marker in re.findall(r'"(NTFS_[A-Z_]+_OK)"',s):assert all(marker in (p/x).read_text() for x in ('smoke.py','smoke.ps1'))
print('PASS: both synthetic NTFS profiles, split MFT, INDX fixups, bitmap/repeated child rejection, resident/fragmented files (fixture/model/static)')
