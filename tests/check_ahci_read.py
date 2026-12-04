"""Static check: fixture and descriptor/launcher agreement, not DMA execution."""
from pathlib import Path
import struct
root=Path(__file__).resolve().parents[1]
raw=(root/'fixtures/read-test.img').read_bytes()
assert len(raw)==8192*512
s=(root/'src/ahci.rs').read_text()
assert '0x0025_8027' in s and '0x4000_0000' in s and 'count * 512 - 1' in s
assert 'count > 2' in s and 'FIXTURE_SECTORS - lba' in s
assert 'p.stop()' in s and 'load(base, 4) == bytes' in s
assert 'wrapping_mul(16777619)' in s and 'FIXTURE_PORT: usize = PORT + 0x80' in s
for lba in range(8192):
    if 128 <= lba < 8128: continue  # separately verified FAT16 volume
    exp=bytes((lba*31+i*17+(i>>8)*13)&255 for i in range(512)) if lba in (7,23,24) else bytes(512)
    assert raw[lba*512:(lba+1)*512]==exp
for lba,count in [(7,1),(23,2),(7,1)]:
    fis=struct.pack('<IIIII',0x00258027,(lba&0xffffff)|0x40000000,(lba>>24)&0xffffff,count,0)
    assert fis[:4]==bytes([0x27,0x80,0x25,0]) and fis[7]==0x40 and fis[12]==count
    h=2166136261
    for b in raw[lba*512:(lba+count)*512]: h=((h^b)*16777619)&0xffffffff
    row=f'AHCI READ LBA: {lba} COUNT: {count} PRDBC: {count*512} FNV32: {h}'
    for script in ('smoke.py','smoke.ps1'): assert row in (root/script).read_text()
for script in ('run.sh','run.ps1','smoke.py','smoke.ps1'):
    assert 'ide-hd,drive=zero_fixture,bus=ide.1' in (root/script).read_text()
assert 'snapshot=on' in (root/'firmware.ps1').read_text()
print('PASS: raw fixture, FIS layout, bounds, FNV32 and launcher agreement (static only)')
