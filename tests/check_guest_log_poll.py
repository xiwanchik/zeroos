"""Append-only poll policy model, not an actual Windows/QEMU speed measurement."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
# Model successive reads including a marker split across writes, an unchanged
# poll, a truncation and a transient read failure. No skipped markers.
class Poll:
    def __init__(self):self.length=-1;self.data='';self.reads=0
    def poll(self,blob,failed=False,legacy=False):
        if failed:self.length=-1;self.data='';return False
        if legacy or len(blob)!=self.length:
            self.data=blob;self.length=len(blob);self.reads+=1
        return 'MARKER_OK' in self.data
p=Poll();assert not p.poll('MAR');assert not p.poll('MAR');assert p.reads==1
assert p.poll('MARKER_OK');assert p.poll('MARKER_OK');assert p.reads==2
assert not p.poll('');assert not p.poll('MARKER_OK',failed=True);assert p.poll('MARKER_OK');assert p.reads==4
q=Poll();assert q.poll('MARKER_OK',legacy=True) and q.poll('MARKER_OK',legacy=True) and q.reads==2
ps=(r/'qmp-input.ps1').read_text();py=(r/'tests/qmp_input.py').read_text()
assert 'ZEROOS_QMP_PREVIOUS_LOG_READ' in ps and 'ZEROOS_QMP_PREVIOUS_LOG_READ' in py
assert '$length -ne $lastLength' in ps and 'length!=last_length' in py
assert "$data = ''; $lastLength = -1" in ps and 'guest_log_reads=' in ps
assert '$timer.Elapsed.TotalSeconds -lt 10' in ps and 'deadline=time.monotonic()+10' in py
assert '$Occurrences -eq 1' in ps and 'occurrences==1' in py
print('PASS: unchanged-log read suppression model, split marker, reset/error and previous policy fallback')
