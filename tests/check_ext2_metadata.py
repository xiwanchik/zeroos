"""Independent fixture checks, not guest execution or e2fsck."""
from check_ext2_ownership import audit,raw,B,r
import struct

def require(ok):
    if not ok: raise ValueError('metadata mismatch')

def metadata(a):
    primary=a[1024:1144]
    require(struct.unpack_from('<H',primary,90)[0]==0)
    backup=a[128*B:128*B+120]
    require(struct.unpack_from('<H',backup,90)[0]==1)
    for lo,hi in ((0,8),(20,44),(56,58),(76,80),(84,90),(92,120)):
        require(primary[lo:hi]==backup[lo:hi])
    for offset in (0,32):
        require(a[B+offset:B+offset+12]==a[129*B+offset:129*B+offset+12])
    for block,offset in ((2,16),(3,4),(130,16),(131,4)):
        require(all(x==255 for x in a[block*B+offset:(block+1)*B]))

metadata(raw);assert audit(raw)==(254,10)
for off,value in [(38*B+64,int.from_bytes(b'bulk','little')),(128*B+56,0),(129*B,7),(2*B+16,0),(3*B+4,0),(128*B+104,0)]:
    bad=bytearray(raw);struct.pack_into('<I',bad,off,value)
    try:
        (audit if off==38*B+64 else metadata)(bad)
    except ValueError:pass
    else:raise AssertionError(off)
# Backup counters/state are not authoritative; do not reject legitimate lag.
lag=bytearray(raw);struct.pack_into('<I',lag,128*B+12,42);struct.pack_into('<H',lag,129*B+12,42);metadata(lag)
for f in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py'):
    text=(r/f).read_text()
    for marker in ('ZEROOS_P3_EXT2_METADATA_OK CASES=6','ZEROOS_P3_EXT2_NVME_METADATA_OK'):
        assert text.count(marker)==1
assert 'ZEROOS_QMP_PREVIOUS_POLL_10MS' in (r/'qmp-input.ps1').read_text()
print('PASS: independent duplicate-name, backup layout and bitmap padding checks; six corruptions; four host gates')
