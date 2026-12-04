"""Independent fixture and expected request-plan check; does not execute Rust."""
from pathlib import Path
root=Path(__file__).resolve().parents[1]
raw=(root/'fixtures/read-test.img').read_bytes()
bs=512
assert len(raw)==8192*bs
pattern=lambda lba,i: (lba*31+i*17+(i>>8)*13)&255
expect=bytes(pattern(23+i//bs,i%bs) for i in range(1024))
assert raw[23*bs:25*bs]==expect
assert raw[23*bs:26*bs]==expect+bytes(bs)
assert raw[23*bs+500:23*bs+540]==expect[500:540]
assert raw[-16:]==bytes(16)
# 2 blocks; then 3 split 2+1; 40 unaligned across two; final sector.
commands=[(23,2),(23,2),(25,1),(23,1),(24,1),(8191,1)]
assert len(commands)==6 and sum(n*bs for _,n in commands)==4096
assert sum([1024,1536,40,16])==2616
for name in ['smoke.ps1','smoke.py','src/ahci.rs']:
    s=(root/name).read_text()
    for marker in ('BLOCK_GEOMETRY_SELF_TEST_OK','BLOCK_ALIGNED_SELF_TEST_OK','BLOCK_CHUNKING_SELF_TEST_OK','BLOCK_UNALIGNED_SELF_TEST_OK','BLOCK_LAST_SECTOR_SELF_TEST_OK','BLOCK_BOUNDS_SELF_TEST_OK','BLOCK_SELF_TEST_OK','BLOCK REJECTED REQUESTS: 9','BLOCK BACKEND READ COMMANDS: 6','BLOCK DELIVERED BYTES: 2616'):
        assert marker in s,(name,marker)
print('PASS: independent fixture contents, command counts, expected bytes and marker agreement (not Rust execution)')
