"""Static source layout/encoding checks only. Does not execute Rust or DMA."""
from pathlib import Path
import re
s=(Path(__file__).resolve().parents[1]/'src/ahci.rs').read_text()
get=lambda name: int(re.search(rf'const {name}: u64 = (\d+);',s)[1])
fb, table, data = map(get, ('FB','TABLE','DATA'))
assert fb%256 == 0 and table%128 == 0 and data%2 == 0
regions=[(0,1024),(fb,fb+256),(table,table+144),(data,data+512),(data+512,4096)]
assert all(a<b<=4096 for a,b in regions)
assert all(b<=c for (a,b),(c,d) in zip(regions,regions[1:]))
assert 'store(base, 0, 5 | (1 << 16))' in s
assert 'store(base, TABLE, 0x00ec_8027)' in s
assert int('00ec8027',16).to_bytes(4,'little') == bytes([0x27,0x80,0xec,0])
assert 'store(base, TABLE + 140, 511)' in s
assert 'p.stop()' in s and 'port.write(0x38, 1)' in s
assert 'load(base, 4) == bytes' in s
print('PASS: static AHCI DMA page layout, read-only ATA IDENTIFY FIS encoding, descriptor sizes')
