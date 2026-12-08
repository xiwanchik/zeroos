"""Per-VM append-only log snapshot model; no Windows or speed claim."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
class Poll:
    def __init__(self):self.key=None;self.data='';self.reads=0
    def poll(self,blob,marker,stamp=0,failed=False,legacy=False):
        if failed:self.key=None;self.data='';return False
        key=(len(blob),stamp)
        if legacy or key!=self.key:
            self.data=blob;self.key=key;self.reads+=1
        return marker in self.data
p=Poll();assert not p.poll('MAR','MARKER_OK');assert not p.poll('MAR','MARKER_OK');assert p.reads==1
assert p.poll('MARKER_OK\nOTHER_OK','MARKER_OK');assert p.poll('MARKER_OK\nOTHER_OK','OTHER_OK');assert p.reads==2
replacement='OTHER__NO\nMARKER_NO'[:len('MARKER_OK\nOTHER_OK')];assert len(replacement)==len('MARKER_OK\nOTHER_OK')
assert not p.poll(replacement,'MARKER_OK',stamp=1);assert p.reads==3
assert not p.poll('','MARKER_OK');assert not p.poll('MARKER_OK','MARKER_OK',failed=True);assert p.poll('MARKER_OK','MARKER_OK');assert p.reads==5
q=Poll();assert q.poll('MARKER_OK','MARKER_OK',legacy=True) and q.poll('MARKER_OK','MARKER_OK',legacy=True) and q.reads==2
ps=(r/'qmp-input.ps1').read_text();py=(r/'tests/qmp_input.py').read_text()
for code in (ps,py):
    assert 'ZEROOS_QMP_PREVIOUS_LOG_READ' in code and 'ZEROOS_QMP_PER_WAIT_LOG_CACHE' in code
assert '$length -ne $waitCache.Length' in ps and '$stamp -ne $waitCache.Stamp' in ps and 'info.st_mtime_ns' in py
assert "$waitCache.Data = ''; $waitCache.Length = -1; $waitCache.Stamp = -1" in ps and 'guest_log_reads=' in ps
assert '$timer.Elapsed.TotalSeconds -lt 10' in ps and 'deadline=time.monotonic()+10' in py
assert '$Occurrences -eq 1' in ps and 'occurrences==1' in py
assert 'ZEROOS_QMP_PREVIOUS_LOG_STAT' in ps and '$waitInfo.Refresh()' in ps and '$waitInfo.Exists' in ps and 'GetUnresolvedProviderPathFromPSPath($Log)' in ps
assert 'Get-Item -LiteralPath $Log -ErrorAction Stop' in ps
assert 'ZEROOS_QMP_PREVIOUS_LOG_STREAM' in ps and '[IO.FileShare]::ReadWrite' in ps and '$logReader.ReadToEnd()' in ps and '$stream.Dispose()' in ps
print('PASS: shared log snapshot model, cross-wait reuse, split marker, timestamp, reset/error and previous policy fallback')
