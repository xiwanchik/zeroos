"""Rebuild the embedded SIPI binary and verify its relocation-free layout."""
from pathlib import Path
import subprocess, tempfile, struct
root = Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as d:
    obj = Path(d)/'ap.o'
    blob = Path(d)/'ap.bin'
    subprocess.run(['clang','-target','x86_64-unknown-linux-gnu','-c',str(root/'src/ap_trampoline.S'),'-o',str(obj)],check=True)
    rel = subprocess.check_output(['readelf','-r',str(obj)],text=True)
    assert 'There are no relocations' in rel, rel
    subprocess.run(['llvm-objcopy','-O','binary','--only-section=.text',str(obj),str(blob)],check=True)
    b = blob.read_bytes()
    assert b == (root/'src/ap_trampoline.bin').read_bytes()
    assert len(b)==0x23e and b[0:2]==b'\xfa\xfc'
    assert b[0x5d:0x62]==bytes.fromhex('0f22c066ea')
    assert b[0x62:0x68]==b'\0\0\0\0\x08\0'
    assert b[0x70:0x74]==bytes.fromhex('66b81000')
    assert struct.unpack_from('<H',b,0x108)[0]==23
    assert b[0x10a:0x130]==bytes(0x26)
    assert struct.unpack_from('<QQQ',b,0x130)==(0,0x00af9b000000ffff,0x00cf93000000ffff)
    # RIP-relative references must land on the fixed patch locations.
    for insn,target in [(0x7d,0x118),(0x84,0x120),(0x8b,0x128)]:
        assert insn+7+struct.unpack_from('<i',b,insn+3)[0]==target
    assert b[0xdc]==0xe8 and 0xe1+struct.unpack_from('<i',b,0xdd)[0]==0x208
    assert b[0xe1]==0xe8 and 0xe6+struct.unpack_from('<i',b,0xe2)[0]==0x148
    assert b[0x200:0x208]==bytes(8)
    assert b[0x233:0x235]==bytes.fromhex('ff15') and 0x239+struct.unpack_from('<i',b,0x235)[0]==0x200
    assert bytes.fromhex('4883ec28') in b[0x208:] and bytes.fromhex('4883c428c3') in b[0x208:]
    assert bytes.fromhex('f048ff4608') in b # lock inc shared counter
print('PASS: AP trampoline rebuild, relocation-free binary, GDT, far jump and mailbox offsets')
