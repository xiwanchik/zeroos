"""Independent fixture verifier, not execution of Rust parser."""
from pathlib import Path
import struct
root=Path(__file__).resolve().parents[1]
raw=(root/'fixtures/read-test.img').read_bytes()[128*512:8128*512]
u16=lambda p:struct.unpack_from('<H',raw,p)[0]
u32=lambda p:struct.unpack_from('<I',raw,p)[0]
assert len(raw)==8000*512 and raw[510:512]==b'\x55\xaa'
assert (u16(11),raw[13],u16(14),raw[16],u16(17),u16(19),u16(22))==(512,1,1,2,32,8000,32)
assert raw[512:33*512]==raw[33*512:65*512]
assert 4085<=8000-67<65525
for i,name in enumerate((b'HELLO   TXT',b'EMPTY   TXT',b'BAD     BIN')):
    assert raw[65*512+i*32:65*512+i*32+11]==name
p=65*512; c=u16(p+26); size=u32(p+28); out=b''; chain=[]
while len(out)<size:
    assert c not in chain and 2<=c<0xfff0
    chain.append(c); out+=raw[(67+c-2)*512:(68+c-2)*512];c=u16(512+c*2)
assert chain==[2,5] and c>=0xfff8 and out[:size]==bytes((i*17+31)&255 for i in range(700))
assert u16(p+32+26)==u32(p+32+28)==0
assert u16(p+64+26)==6 and u16(512+6*2)==6
for marker in ('FAT16_MOUNT_SELF_TEST_OK','FAT16_LOOKUP_SELF_TEST_OK','FAT16_FRAGMENTED_READ_SELF_TEST_OK','FAT16_BOUNDS_CHAIN_SELF_TEST_OK','FAT16 FILE BYTES: 700','FAT16_SELF_TEST_OK'):
    for n in ('src/fat16.rs','smoke.py','smoke.ps1'): assert marker in (root/n).read_text()
print('PASS: independent FAT16 BPB, FAT copies, root entries, fragmented data and malformed chain (not Rust execution)')
