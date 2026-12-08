"""Independent staged-image model and gate contracts; not Rust/VM execution.
Optional output path writes the expected disposable image for the C reader.
"""
from pathlib import Path
import struct,sys
r=Path(__file__).resolve().parents[1];B=4096
original=(r/'fixtures/ext2-nvme-double.img').read_bytes()
assert len(original)==256*B
ino=4*B+10*128
u32=lambda b,p:struct.unpack_from('<I',b,p)[0]
u16=lambda b,p:struct.unpack_from('<H',b,p)[0]
assert (u32(original,ino+4),u32(original,ino+28),u32(original,ino+40),u32(original,ino+44))==(5000,16,7,9)
payload=bytes((i*17+3)&255 for i in range(3500))
expected=bytes((i*37+19)&255 for i in range(4990))+payload
# Separate cross-block overwrite model preserves size and allocation.
rewrite=bytearray(original)
rewrite[7*B+4090:8*B]=payload[:6]
rewrite[9*B:9*B+18]=payload[6:24]
assert (rewrite[7*B:8*B]+rewrite[9*B:10*B])[4089:4115]==bytes([(4089*37+19)&255])+payload[:24]+bytes([(4114*37+19)&255])
assert rewrite[ino:ino+128]==original[ino:ino+128]
# Independently derive final full image, with both summary copies updated.
new=bytearray(original)
new[254*B:255*B]=bytes(B)
new[130*B+15]|=1<<6
for off in (1024,128*B):struct.pack_into('<I',new,off+12,1)
for off in (B,129*B):struct.pack_into('<H',new,off+32+12,1)
struct.pack_into('<I',new,ino+4,len(expected));struct.pack_into('<I',new,ino+28,24);struct.pack_into('<I',new,ino+48,254)
for k,n in enumerate((7,9,254)):
    chunk=expected[k*B:(k+1)*B]
    new[n*B:n*B+len(chunk)]=chunk
assert (new[7*B:8*B]+new[9*B:10*B]+new[254*B:255*B])[:8490]==expected
assert not any(new[254*B+298:255*B])
for base,bb in ((0,2),(128,130)):
    allocated=sum(bool(new[bb*B+k//8]&(1<<(k%8))) for k in range(128))
    assert 128-allocated==u16(new,B+32*(base//128)+12)
assert {i for i in range(256) if original[i*B:(i+1)*B]!=new[i*B:(i+1)*B]}=={0,1,4,9,128,129,130,254}
# Model an interrupted sector overlay and rollback. Staged data never touches source.
changed={i:bytes(new[i*512:(i+1)*512]) for i in range(len(new)//512) if new[i*512:(i+1)*512]!=original[i*512:(i+1)*512]}
assert len(changed)<=32
scratch=dict(list(changed.items())[:2]);assert scratch;scratch.clear()
assert b''.join(scratch.get(i,original[i*512:(i+1)*512]) for i in range(len(original)//512))==original
assert (r/'fixtures/ext2-nvme-double.img').read_bytes()==original
s=(r/'src/ext2.rs').read_text();assert 'if result.is_err(){self.len=0;}' in s and 'impl Backend for &mut Scratch' in s and 'impl WriteBackend' not in s
assert 'fs.audit_ownership()?;fs.audit_backup_metadata()?;' in s and 'scratch.limit=2;' in s
m='ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1'
for name in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py','src/ext2.rs'):
    assert (r/name).read_text().count(m)==1,name
if len(sys.argv)>1:Path(sys.argv[1]).write_bytes(new)
print('PASS: independent staged image, exact payload and metadata, free counts, rollback model and gate contracts')
