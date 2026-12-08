"""Offline replay of actual P3.12a serial logs; not a new VM qualification.
Usage: python tests/replay_p312_dma.py <FULL log ZIP>
"""
import re, sys, textwrap, zipfile
from pathlib import Path
root = Path(__file__).resolve().parents[1]
ps = (root / 'smoke.ps1').read_text(encoding='utf-8-sig')
assert '$cacheDma.Count -ne 101' in ps
line = next(x for x in ps.splitlines() if "$marker -ceq 'ZEROOS_P3_EXT2_NVME_DONE'" in x)
assert line.count('$cacheDma[-1]') == 3 and '$cacheDma[85]' not in line
s = (root / 'smoke.py').read_text()
lo = s.index('        ub=list(re.finditer(')
hi = s.index('        from check_ext2_lifecycle', lo)
code = compile(textwrap.dedent(s[lo:hi]), 'actual-user-ext2-gate', 'exec')
pat = r'(?m)^ZEROOS_P3_CACHE_DMA_CMDS: (\d+)$'
alloc = 'ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45'
done = 'ZEROOS_P3_EXT2_NVME_DONE'
def valid(data, index=-1):
    rows = list(re.finditer(pat, data))
    if len(rows) != 101 or data.count(alloc) != 1 or data.count(done) != 1:
        return False
    return data.index(alloc) < rows[index].start() < data.index(done) and int(rows[index][1]) > 0
with zipfile.ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    profiles = {f'ram{ram}-cpu{cpu}{suffix}.serial.log' for ram,cpu in [(256,1),(512,2),(2048,4)] for suffix in ('','-normal')}
    found = set()
    for name in z.namelist():
        base = name.replace('\\','/').rsplit('/',1)[-1]
        if base not in profiles: continue
        assert base not in found
        found.add(base)
        data = z.read(name).decode().replace('\r\n','\n')
        rows = list(re.finditer(pat,data))
        assert not valid(data,85) and valid(data)
        exec(code, dict(re=re,result=data,dma=rows,last=data.index('ZEROOS_P3_EXFAT_API_DONE')))
        row=rows[-1]
        assert not valid(data[:row.start()]+data[row.end():])
        assert not valid(data[:row.start()]+'ZEROOS_P3_CACHE_DMA_CMDS: 0'+data[row.end():])
        moved=data[:row.start()]+data[row.end():]
        assert not valid(moved+'\n'+row.group()+'\n')
        print('PASS:',base,'old index rejected, corrected position and user gate accepted; 3 malformed cases rejected')
    assert found == profiles
