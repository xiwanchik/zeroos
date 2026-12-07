"""Deterministic small ext2 rev1 fixture, 4KiB blocks, one block group.
This is a hand-built fixture, not an image produced/checked by e2fsprogs.
"""
from pathlib import Path
import struct
B=4096

def build():
    a=bytearray(16*B)
    def u16(p,v):struct.pack_into('<H',a,p,v)
    def u32(p,v):struct.pack_into('<I',a,p,v)
    s=1024
    for p,v in [(0,32),(4,16),(8,0),(12,8),(16,21),(20,0),(24,2),(28,2),(32,32768),(36,32768),(40,32),(76,1),(84,11),(92,0),(96,2),(100,2)]:u32(s+p,v)
    for p,v in [(54,20),(56,0xef53),(58,1),(60,1),(88,128)]:u16(s+p,v)
    a[s+104:s+120]=bytes(range(1,17));a[s+120:s+126]=b'ZEROOS'
    for p,v in [(0,2),(4,3),(8,4)]:u32(B+p,v)
    for p,v in [(12,8),(14,21),(16,1)]:u16(B+p,v)
    a[2*B:4*B]=b'\xff'*(2*B)
    a[2*B+1]=0 # blocks 0..7 allocated; 8..15 free
    a[3*B+1]=0x07; a[3*B+2:3*B+4]=b'\0\0' # inodes 1..11 allocated
    def inode(n,mode,size,links,blocks):
        p=4*B+(n-1)*128
        u16(p,mode);u32(p+4,size);u16(p+26,links);u32(p+28,len(blocks)*8)
        for i,b in enumerate(blocks):u32(p+40+i*4,b)
    inode(2,0x41ed,B,2,[5]);inode(11,0x81a4,5000,1,[7,6])
    def dent(p,ino,rec,name,typ):
        struct.pack_into('<IHBB',a,p,ino,rec,len(name),typ);a[p+8:p+8+len(name)]=name
    dent(5*B,2,12,b'.',2);dent(5*B+12,2,12,b'..',2);dent(5*B+24,11,B-24,b'hello.bin',1)
    data=bytes((i*37+19)&255 for i in range(5000));a[7*B:8*B]=data[:B];a[6*B:6*B+904]=data[B:]
    return bytes(a)
if __name__=='__main__':
    (Path(__file__).resolve().parents[1]/'fixtures/ext2-admission.img').write_bytes(build())
