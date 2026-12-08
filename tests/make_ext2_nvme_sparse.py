"""Derive sparse read-only fixture; preserve all prior files and non-ext2 bytes."""
from pathlib import Path
import gzip,hashlib,struct
r=Path(__file__).resolve().parents[1]
B=4096;START=143872*512;END=145920*512;SIZE=1035*B+17
SLOTS=(0,11,12,140,1035)
OLD='cf25f836df8c8fc25ef5b15ebf3950132a9f5abb6ffb119a5dd168fbfff515f4'
def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9j.img.gz').read_bytes());assert hashlib.sha256(old).hexdigest()==OLD
    a=bytearray(old[START:END]);p16=lambda o,v:struct.pack_into('<H',a,o,v);p32=lambda o,v:struct.pack_into('<I',a,o,v)
    def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
    def bitmap(n):return (2 if n<128 else 130)*B+(n%128)//8,1<<(n%8)
    free=[n for n in range(256) if not a[bitmap(n)[0]]&bitmap(n)[1]];assert len(free)==17
    ptr,*data=free[:6];used=[ptr,*data]
    for n in used:
        off,mask=bitmap(n);assert not a[off]&mask;a[off]|=mask
    a[131*B]|=24
    for n,size in ((36,SIZE),(37,70001)):
        p=inode(n);assert not any(a[p:p+128]);a[p:p+128]=a[inode(35):inode(35)+128]
        p32(p+4,size);p32(p+28,48 if n==36 else 0);a[p+40:p+100]=bytes(60)
    p=inode(36);p32(p+88,ptr);a[ptr*B:(ptr+1)*B]=bytes(B)
    for k,n in zip(SLOTS,data):
        p32(p+40+k*4 if k<12 else ptr*B+(k-12)*4,n)
        content=bytes((j*37+j//B*11+19)&255 for j in range(k*B,min((k+1)*B,SIZE)))
        a[n*B:(n+1)*B]=content.ljust(B,b'\0')
    pos=38*B+20;assert struct.unpack_from('<IHBB',a,pos)==(35,4076,8,1)
    p16(pos+4,16);pos+=16
    struct.pack_into('<IHBB',a,pos,36,20,10,1);a[pos+8:pos+18]=b'sparse.bin';pos+=20
    struct.pack_into('<IHBB',a,pos,37,39*B-pos,8,1);a[pos+8:pos+16]=b'zero.bin'
    for sb in (1024,128*B):p32(sb+12,11);p32(sb+16,46)
    for gd in (B,129*B):
        for g in range(2):
            off=gd+32*g+12;p16(off,struct.unpack_from('<H',a,off)[0]-sum(n//128==g for n in used))
        p16(gd+32+14,27)
    return old[:START]+a+old[END:]
if __name__=='__main__':
    raw=build();pin=hashlib.sha256(raw).hexdigest();assert pin=='e0eca5b2a54aed9daa29c1c298ba52605cf11389073297dfd406ba073da44a3a'
    (r/'tests/nvme-ext2-p3.9k.img.gz').write_bytes(gzip.compress(raw,compresslevel=9,mtime=0))
    (r/'fixtures/ext2-nvme-sparse.img').write_bytes(raw[START:END]);print('PASS: exact sparse NVMe fixture',pin)
