"""Build extended disposable NVMe image with external ext2; preserve all old volume bytes."""
from pathlib import Path
import hashlib,struct,zlib,uuid,json,gzip
r=Path(__file__).resolve().parents[1]
source=(r/'fixtures/nvme-test.img').read_bytes()
assert hashlib.sha256(source).hexdigest()=='9a21ac9496db61e4d84239925e5fec2e0a248dfa8eb96c78260406fd553ff96e'
fixture=(r/'tests/ext2-external.img').read_bytes()
assert len(fixture)==2048*512
img=bytearray(145953*512);img[:143872*512]=source[:143872*512];img[143872*512:145920*512]=fixture
struct.pack_into('<I',img,458,145952)
entry=bytearray(128)
entry[:16]=uuid.UUID('0fc63daf-8483-4772-8e79-3d69d8477de4').bytes_le
entry[16:32]=uuid.UUID('5a45524f-4558-5432-8000-000000000005').bytes_le
struct.pack_into('<QQ',entry,32,143872,145919)
name='ZeroOS ext2 test'.encode('utf-16le');entry[56:56+len(name)]=name
table=bytearray(source[64*512:96*512]);assert not any(table[512:640]);table[512:640]=entry
for lba in (64,145920):img[lba*512:(lba+32)*512]=table
for here,other,table_lba,old in ((1,145952,64,1),(145952,1,145920,143904)):
 h=bytearray(source[old*512:(old+1)*512]);struct.pack_into('<QQ',h,24,here,other);struct.pack_into('<Q',h,48,145919);struct.pack_into('<Q',h,72,table_lba);struct.pack_into('<I',h,88,zlib.crc32(table));struct.pack_into('<I',h,16,0);struct.pack_into('<I',h,16,zlib.crc32(h[:92]));img[here*512:(here+1)*512]=h
pin=json.loads((r/'tests/p03-baseline.json').read_text())['fixtures']['nvme-ext2-test.img']
assert hashlib.sha256(img).hexdigest().upper()==pin
(r/'tests/nvme-ext2-test.img.gz').write_bytes(gzip.compress(img,compresslevel=9,mtime=0))
print('PASS: derived image reproduced; original untouched')
