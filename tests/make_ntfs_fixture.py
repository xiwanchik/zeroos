"""Append a synthetic NTFS structure fixture to the 0.22.3 GPT disk (not a mountable Windows volume)."""
from pathlib import Path
import struct as s, uuid, zlib, sys
START=78208; COUNT=32768; BLOCKS=START+COUNT+33; CL=4096

def put(b,p,fmt,*v):s.pack_into('<'+fmt,b,p,*v)
def align(n):return (n+7)&~7

def resident(t,data,name=b''):
    w=name.decode().encode('utf-16le'); off=align(24+len(w)); b=bytearray(align(off+len(data)))
    put(b,0,'IIBBHHH',t,len(b),0,len(name),24 if name else 0,0,0)
    put(b,16,'IH',len(data),off);b[24:24+len(w)]=w;b[off:off+len(data)]=data;return b

def nonresident(pairs,clusters,size):
    b=bytearray(align(64+len(pairs)));put(b,0,'IIBBHHH',0x80,len(b),1,0,0,0,0)
    put(b,16,'QQHHIQQQ',0,clusters-1,64,0,0,clusters*CL,size,size);b[64:64+len(pairs)]=pairs;return b

def ref(n):return (1<<48)|n

def file_name(name,size,alloc):
    w=name.encode('utf-16le');b=bytearray(66+len(w));put(b,0,'Q',ref(5));put(b,40,'QQI',alloc,size,0x20);b[64]=len(name);b[65]=1;b[66:]=w;return b

def record(n,attrs,flags=1):
    b=bytearray(1024);b[:4]=b'FILE';put(b,4,'HH',48,3);put(b,16,'HHHH',1,1,56,flags);put(b,28,'I',1024);put(b,40,'H',len(attrs));put(b,44,'I',n)
    p=56
    for i,a in enumerate(attrs):
        a=bytearray(a);put(a,14,'H',i);b[p:p+len(a)]=a;p+=len(a)
    put(b,p,'I',0xffffffff);put(b,24,'I',align(p+4));assert p+8<=1024
    put(b,48,'H',0xa123)
    for i in (1,2):b[48+2*i:50+2*i]=b[i*512-2:i*512];put(b,i*512-2,'H',0xa123)
    return b

def index_entry(n,key):
    b=bytearray(align(16+len(key)));put(b,0,'QHHH',ref(n),len(b),len(key),0);b[16:16+len(key)]=key;return b

def volume():
    b=bytearray(COUNT*512);boot=bytearray(512);boot[:3]=b'\xeb\x52\x90';boot[3:11]=b'NTFS    ';put(boot,11,'HB',512,8);boot[21]=0xf8;put(boot,24,'HH',63,255);put(boot,28,'I',START);put(boot,40,'QQQ',COUNT-1,4,20);boot[64]=246;boot[68]=1;put(boot,72,'Q',0x1234abcd9876ef01);boot[510:]=b'\x55\xaa';b[:512]=boot;b[-512:]=boot
    small=b'Hello from NTFS!\r\n';frag=bytes((i*37+11)&255 for i in range(5000));a=file_name('FRAG.BIN',len(frag),8192);c=file_name('SMALL.TXT',len(small),len(small))
    end=bytearray(16);put(end,8,'HHH',16,0,2);entries=index_entry(24,a)+index_entry(25,c)+end
    idx=bytearray(32+len(entries));put(idx,0,'III',0x30,1,4096);idx[12]=1;put(idx,16,'III',16,16+len(entries),16+len(entries));idx[32:]=entries
    records={0:record(0,[nonresident(b'\x11\x08\x04\x00',8,32768)]),5:record(5,[resident(0x90,idx,b'$I30')],3),24:record(24,[resident(0x30,a),nonresident(b'\x11\x01\x64\x11\x01\xd8\x00',2,len(frag))]),25:record(25,[resident(0x30,c),resident(0x80,small)])}
    for n,r in records.items():b[4*CL+n*1024:4*CL+(n+1)*1024]=r
    b[20*CL:20*CL+1024]=records[0];b[100*CL:101*CL]=frag[:CL];b[60*CL:60*CL+len(frag)-CL]=frag[CL:];return b

def expanded_volume():
    b=volume()
    # Two extents: logical MFT clusters 0..3 at LCN 4, 4..7 at LCN 32.
    mft=bytes(b[4*CL:12*CL]);b[8*CL:12*CL]=bytes(4*CL);b[32*CL:36*CL]=mft[4*CL:]
    b[8*CL-16:8*CL]=bytes(range(16));b[32*CL:32*CL+16]=bytes(range(16,32))
    m=record(0,[nonresident(b'\x11\x04\x04\x11\x04\x1c\x00',8,32768)])
    b[4*CL:4*CL+1024]=m;b[20*CL:20*CL+1024]=m
    # Root has a terminal child pointer; leaf holds both real file entries.
    end=bytearray(24);put(end,8,'HHH',24,0,3);put(end,16,'Q',0)
    idx=bytearray(32+len(end));put(idx,0,'III',0x30,1,4096);idx[12]=1;put(idx,16,'III',16,16+len(end),16+len(end));idx[28]=1;idx[32:]=end
    a=nonresident(b'\x11\x01\x78\x00',1,4096)
    # Insert UTF-16 attribute name before mapping pairs, preserve header fields.
    w='$I30'.encode('utf-16le');named=bytearray(len(a)+len(w));named[:64]=a[:64];named[64:72]=w;named[72:]=a[64:];put(named,0,'II',0xa0,len(named));named[9]=4;put(named,10,'H',64);put(named,32,'H',72)
    root=record(5,[resident(0x90,idx,b'$I30'),named,resident(0xb0,b'\x01',b'$I30')],3);b[4*CL+5*1024:4*CL+6*1024]=root
    # Put leaf entries after update sequence array, with all eight sector tails protected.
    leaf=bytearray(CL);leaf[:4]=b'INDX';put(leaf,4,'HH',40,9);put(leaf,16,'Q',0)
    end=bytearray(16);put(end,8,'HHH',16,0,2)
    entries=index_entry(24,file_name('FRAG.BIN',5000,8192))+index_entry(25,file_name('SMALL.TXT',18,18))+end
    put(leaf,24,'III',40,40+len(entries),CL-24);leaf[64:64+len(entries)]=entries
    put(leaf,40,'H',0xb321)
    for i in range(1,9):leaf[40+i*2:42+i*2]=leaf[i*512-2:i*512];put(leaf,i*512-2,'H',0xb321)
    b[120*CL:121*CL]=leaf
    return b

def append(old):
    assert len(old)==78225*512
    raw=bytearray(BLOCKS*512);raw[:78192*512]=old[:78192*512];raw[START*512:(START+COUNT)*512 ]=expanded_volume()
    put(raw,458,'I',BLOCKS-1)
    arr=bytearray(old[64*512:96*512]);p=256;arr[p:p+16]=arr[:16];arr[p+16:p+32]=uuid.UUID('bd7aac18-1b43-48d3-83ae-2f1e0a1c4424').bytes_le;put(arr,p+32,'QQ',START,START+COUNT-1);name='ZeroOS NTFS fixture'.encode('utf-16le');arr[p+56:p+56+len(name)]=name
    for here,other,table in [(1,BLOCKS-1,64),(BLOCKS-1,1,BLOCKS-33)]:
        h=bytearray(old[512:1024]);put(h,16,'I',0);put(h,24,'QQ',here,other);put(h,48,'Q',BLOCKS-34);put(h,72,'Q',table);put(h,88,'I',zlib.crc32(arr));put(h,16,'I',zlib.crc32(h[:92]));raw[here*512:(here+1)*512]=h;raw[table*512:(table+32)*512]=arr
    return raw
if __name__=='__main__':
    old=Path(sys.argv[1]).read_bytes();Path(sys.argv[2]).write_bytes(append(old))
