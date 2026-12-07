"""Derive a bounded large-file read-only fixture; preserve all previous files and GPT."""
from pathlib import Path
import gzip,hashlib,struct,json
r=Path(__file__).resolve().parents[1]
B=4096;START=143872*512;END=145920*512;COUNT=192;SIZE=(COUNT-1)*B+17
OLD='d603d943bb0504605e197a6d36cd00f293c3c5c59230f9e21a18ca7e9b430215'
def build():
    old=gzip.decompress((r/'tests/nvme-ext2-p3.9i.img.gz').read_bytes())
    assert hashlib.sha256(old).hexdigest()==OLD
    a=bytearray(old[START:END])
    def p16(off,v):struct.pack_into('<H',a,off,v)
    def p32(off,v):struct.pack_into('<I',a,off,v)
    def inode(n):return (4 if n<=32 else 132)*B+((n-1)%32)*128
    def bitmap(n):return (2 if n<128 else 130)*B+(n%128)//8,1<<(n%8)
    free=[n for n in range(256) if not a[bitmap(n)[0]]&bitmap(n)[1]]
    assert len(free)==210
    pointer=free[0];blocks=free[1:COUNT+1];assert len(blocks)==COUNT and blocks[0]<128<blocks[-1]
    used=[pointer,*blocks]
    for n in used:
        off,mask=bitmap(n);assert not a[off]&mask;a[off]|=mask
    a[131*B]|=4 # inode 35, group 1 local index 2
    p=inode(35);assert not any(a[p:p+128]);a[p:p+128]=a[inode(34):inode(34)+128]
    p32(p+4,SIZE);p32(p+28,(COUNT+1)*8);a[p+40:p+100]=bytes(60)
    for k,n in enumerate(blocks[:12]):p32(p+40+k*4,n)
    p32(p+88,pointer);a[pointer*B:(pointer+1)*B]=bytes(B)
    for k,n in enumerate(blocks[12:]):p32(pointer*B+k*4,n)
    for k,n in enumerate(blocks):
        data=bytes((j*37+(j//B)*11+19)&255 for j in range(k*B,min((k+1)*B,SIZE)))
        a[n*B:(n+1)*B]=data.ljust(B,b'\0')
    # Append a new entry to the second directory block; preserve groups.bin.
    pos=38*B;assert struct.unpack_from('<IHBB',a,pos)==(34,4096,10,1)
    p16(pos+4,20);pos+=20
    struct.pack_into('<IHBB',a,pos,35,B-20,8,1);a[pos+8:pos+16]=b'bulk.bin'
    for sb in (1024,128*B):p32(sb+12,210-len(used));p32(sb+16,48)
    for gd in (B,129*B):
        p16(gd+12,95-sum(n<128 for n in used));p16(gd+32+12,115-sum(n>=128 for n in used));p16(gd+32+14,29)
    return old[:START]+a+old[END:]
if __name__=='__main__':
    raw=build();pin='CF25F836DF8C8FC25EF5B15EBF3950132A9F5ABB6FFB119A5DD168FBFFF515F4'
    assert hashlib.sha256(raw).hexdigest().upper()==pin
    (r/'tests/nvme-ext2-p3.9j.img.gz').write_bytes(gzip.compress(raw,compresslevel=9,mtime=0))
    print('PASS: exact bulk NVMe fixture',pin)
