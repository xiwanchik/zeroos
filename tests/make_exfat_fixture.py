"""Append a bounded synthetic exFAT 1.00 volume to the private GPT fixture."""
import struct as s, uuid, zlib, sys
from pathlib import Path
START=111104; COUNT=32768; BLOCKS=START+COUNT+33; CL=4096; FAT=24; HEAP=56; N=(COUNT-HEAP)//8

def put(b,p,f,*v):s.pack_into('<'+f,b,p,*v)
def checksum(b,bits,skip=()):
 c=0
 for i,x in enumerate(b):
  if i not in skip:c=(((c>>1)|((c&1)<<(bits-1)))+x)&((1<<bits)-1)
 return c

def upcase():
 # Noncanonical but complete BMP map; only ASCII lookup is supported by kernel.
 a=[];i=0
 while i<65536:
  x=chr(i).upper();v=ord(x) if len(x)==1 and ord(x)<65536 else i
  if i>=128 and v==i and i<65535:
   j=i+1
   while j<65535:
    x=chr(j).upper();u=ord(x) if len(x)==1 and ord(x)<65536 else j
    if u!=j:break
    j+=1
   if j-i>=3:a.extend([65535,j-i]);i=j;continue
  a.append(v);i+=1
 return s.pack('<'+'H'*len(a),*a)

def fileset(name,first,size,flags):
 w=name.encode('utf-16le');n=(len(name)+14)//15;b=bytearray((2+n)*32);b[0]=0x85;b[1]=1+n;put(b,4,'H',0x20)
 b[32]=0xc0;b[33]=flags;b[35]=len(name);put(b,36,'H',checksum(name.upper().encode('utf-16le'),16));put(b,40,'Q',size);put(b,52,'I',first);put(b,56,'Q',size)
 for i in range(n):b[64+i*32]=0xc1;b[66+i*32:66+i*32+len(w[i*30:(i+1)*30])]=w[i*30:(i+1)*30]
 put(b,2,'H',checksum(b,16,(2,3)));return b

def volume():
 b=bytearray(COUNT*512); boot=bytearray(12*512);boot[:11]=b'\xeb\x76\x90EXFAT   ';put(boot,64,'QQIIIII',START,COUNT,FAT,32,HEAP,N,2);put(boot,100,'IHH',0x5a45524f,0x100,0);boot[108:113]=bytes([9,3,1,0x80,0]);boot[510:512]=b'\x55\xaa'
 for i in range(1,9):put(boot,i*512+508,'I',0xaa550000)
 c=checksum(boot[:11*512],32,(106,107,112));boot[11*512:]=s.pack('<I',c)*128;b[:len(boot)]=boot;b[len(boot):2*len(boot)]=boot
 def cluster(c):return (HEAP+(c-2)*8)*512
 def fat(c,n):put(b,FAT*512+c*4,'I',n)
 fat(0,0xfffffff8);fat(1,0xffffffff)
 for c in (2,3,4,12,15):fat(c,0xffffffff)
 fat(8,12);fat(14,14)
 used=(2,3,4,8,12,10,11,14,15);bitmap=bytearray((N+7)//8)
 for c in used:bitmap[(c-2)//8]|=1<<((c-2)%8)
 b[cluster(3):cluster(3)+len(bitmap)]=bitmap;up=upcase();assert len(up)<=CL;b[cluster(4):cluster(4)+len(up)]=up
 root=bytearray(64);root[0]=0x81;put(root,20,'IQ',3,len(bitmap));root[32]=0x82;put(root,36,'I',checksum(up,32));put(root,52,'IQ',4,len(up))
 for args in [('Fragmented data.bin',8,5000,1),('Contiguous file.bin',10,4200,3),('Empty.txt',0,0,1),('Broken.bin',14,5000,1),('Free.bin',16,64,3)]:root+=fileset(*args)
 b[cluster(2):cluster(2)+len(root)]=root
 for first,second,n,m,k in [(8,12,5000,31,9),(10,11,4200,17,5)]:
  data=bytes((i*m+k)&255 for i in range(n));b[cluster(first):cluster(first)+CL]=data[:CL];b[cluster(second):cluster(second)+n-CL]=data[CL:]
 return b

def append(old):
 assert len(old)==111009*512
 raw=bytearray(BLOCKS*512);raw[:110976*512]=old[:110976*512];raw[START*512:(START+COUNT)*512]=volume();put(raw,458,'I',BLOCKS-1)
 arr=bytearray(old[64*512:96*512]);p=384;arr[p:p+16]=arr[:16];arr[p+16:p+32]=uuid.UUID('bd7aac18-1b43-48d3-83ae-2f1e0a1c4425').bytes_le;put(arr,p+32,'QQ',START,START+COUNT-1);name='ZeroOS exFAT fixture'.encode('utf-16le');arr[p+56:p+56+len(name)]=name
 for here,other,table in [(1,BLOCKS-1,64),(BLOCKS-1,1,BLOCKS-33)]:
  h=bytearray(old[512:1024]);put(h,16,'I',0);put(h,24,'QQ',here,other);put(h,48,'Q',BLOCKS-34);put(h,72,'Q',table);put(h,88,'I',zlib.crc32(arr));put(h,16,'I',zlib.crc32(h[:92]));raw[here*512:(here+1)*512]=h;raw[table*512:(table+32)*512]=arr
 return raw
if __name__=='__main__':Path(sys.argv[2]).write_bytes(append(Path(sys.argv[1]).read_bytes()))
