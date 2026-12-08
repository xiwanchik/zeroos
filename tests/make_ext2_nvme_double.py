"""Derive bounded sparse double-indirect test image without device writes."""
from pathlib import Path
import gzip,hashlib,struct
r=Path(__file__).resolve().parents[1]
B=4096;START=143872*512;END=145920*512;SIZE=2**32+17
SLOTS=(1036,2059,2060,1048575,1048576)
OLD='e0eca5b2a54aed9daa29c1c298ba52605cf11389073297dfd406ba073da44a3a'
def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9k.img.gz').read_bytes());assert hashlib.sha256(old).hexdigest()==OLD
    a=bytearray(old[START:END]);p16=lambda o,v:struct.pack_into('<H',a,o,v);p32=lambda o,v:struct.pack_into('<I',a,o,v)
    def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
    def bitmap(n):return (2 if n<128 else 130)*B+(n%128)//8,1<<(n%8)
    used=list(range(245,254));assert all(not a[bitmap(n)[0]]&bitmap(n)[1] for n in used)
    for n in used:
        off,mask=bitmap(n);a[off]|=mask;a[n*B:(n+1)*B]=bytes(B)
    assert not a[131*B]&32;a[131*B]|=32
    p=inode(38);assert not any(a[p:p+128]);a[p:p+128]=a[inode(37):inode(37)+128]
    p32(p+4,SIZE&0xffffffff);p32(p+108,SIZE>>32);p32(p+28,72);p32(p+92,245)
    for index,table in ((0,246),(1,247),(1022,248)):p32(245*B+index*4,table)
    for k,n in zip(SLOTS,range(249,254)):
        index,slot=divmod(k-1036,1024);table={0:246,1:247,1022:248}[index];p32(table*B+slot*4,n)
        content=bytes((j*37+j//B*11+19)&255 for j in range(k*B,min((k+1)*B,SIZE)))
        a[n*B:(n+1)*B]=content.ljust(B,b'\0')
    pos=38*B+56;assert struct.unpack_from('<IHBB',a,pos)==(37,4040,8,1)
    p16(pos+4,16);pos+=16;struct.pack_into('<IHBB',a,pos,38,39*B-pos,10,1);a[pos+8:pos+18]=b'double.bin'
    for sb in (1024,128*B):p32(sb+12,2);p32(sb+16,45)
    for gd in (B,129*B):
        p16(gd+32+12,struct.unpack_from('<H',a,gd+32+12)[0]-9);p16(gd+32+14,26)
    return old[:START]+a+old[END:]
if __name__=='__main__':
    raw=build();assert hashlib.sha256(raw).hexdigest()=='3963e92764ada02a02ba4e1a0a29ee1d145253d652632f2e0e49e54bb014a31a';(r/'tests/nvme-ext2-test.img.gz').write_bytes(gzip.compress(raw,compresslevel=9,mtime=0))
    (r/'fixtures/ext2-nvme-double.img').write_bytes(raw[START:END]);print('PASS: double NVMe',hashlib.sha256(raw).hexdigest())
