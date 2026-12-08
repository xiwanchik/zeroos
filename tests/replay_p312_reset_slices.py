"""Replay the actual Python error/recovery gate against each diagnostic log.
The Windows pattern and equality contract are checked statically, not executed.
Usage: python tests/replay_p312_reset_slices.py <log ZIP>
"""
import re, sys, textwrap, zipfile
from pathlib import Path
root=Path(__file__).resolve().parents[1]
source=(root/'smoke.py').read_text()
start=source.index('        patterns=(',source.index('        bad,good=1026,1027'))
end=source.index('        begin=list(',start)
code=compile(textwrap.dedent(source[start:end]),'actual-reset-gate','exec')
ps=(root/'smoke.ps1').read_text(encoding='utf-8-sig')
assert ps.count('SLICES=(0|[1-9][0-9]{0,19})')==2
assert '$errRows[8].Groups[2].Value -cne $errRows[11].Groups[2].Value' in ps
assert '[uint64]::TryParse($errRows[8].Groups[2].Value,[ref]$resetSlices)' in ps

def check(data, bad, good):
    prev=list(re.finditer(r'(?m)^ZEROOS_P3_IO_CANCEL_CLEAN FREE=([1-9]\d*)$',data))
    complete=list(re.finditer(rf'(?m)^ZEROOS_P3_IO_COMPLETE PID={bad-1} TOKEN=([1-9]\d*) CID=(\d+) FNV32=86269381$',data))
    assert len(prev)==len(complete)==1
    rows=[None]*12; rows[8]=complete[0]; rows[11]=prev[0]
    try:
        exec(code,dict(re=re,result=data,bad=bad,good=good,rows=rows))
    except RuntimeError:
        return False
    return True

with zipfile.ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    for ram,cpu,good in [(256,1,1018),(512,2,1027),(2048,4,1031)]:
        name=f'ram{ram}-cpu{cpu}.serial.log'
        entry=next(n for n in z.namelist() if n.replace('\\','/').endswith('/'+name))
        data=z.read(entry).decode().replace('\r\n','\n')
        assert check(data,good-1,good),name
        block=re.search(rf'(?m)^ZEROOS_P3_IO_BLOCK PID={good} TOKEN=\d+ SLICES=(\d+)$',data)
        wake=re.search(rf'(?m)^ZEROOS_P3_IO_WAKE PID={good} TOKEN=\d+ RESULT=86269381 SLICES=(\d+)$',data)
        assert block and wake and block[1]==wake[1]
        def mutate(b,w):
            return data[:block.start(1)]+b+data[block.end(1):wake.start(1)]+w+data[wake.end(1):]
        assert check(mutate('0','0'),good-1,good)
        assert check(mutate('1','1'),good-1,good)
        for b,w in [('0','1'),('1','0'),('-1','-1'),('01','01'),('18446744073709551616','18446744073709551616')]:
            assert not check(mutate(b,w),good-1,good),(name,b,w)
        assert not check(data[:wake.start()]+data[wake.end():],good-1,good)
        assert not check(data+'\n'+wake[0]+'\n',good-1,good)
        print(f'PASS {name}: actual SLICES={block[1]}; 2 valid and 7 invalid variants')
