"""Static test: do not claim host execution or measured speedup."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'smoke.ps1').read_text(); q=(r/'qmp-input.ps1').read_text(); py=(r/'tests/qmp_input.py').read_text()
assert 'Start-Sleep -Milliseconds $bootPollMs' in s and '250 } else { 50 }' in s
assert 'Start-Sleep -Milliseconds $pollMs' in q and '100 } elseif' in q and '20 } else { 10 }' in q and 'ZEROOS_QMP_PREVIOUS_POLL' in q and 'ZEROOS_QMP_PREVIOUS_POLL' in py
assert 'guest_wait_calls=' in q and 'guest_wait_ms=' in q and 'guest_wait_polls=' in q
assert '$timer.Elapsed.TotalSeconds -lt 10' in q and 'Guest marker timeout:' in q
start=q.index("Send-Keys @('h','e','l','x'")
assert start < q.index("Wait-Guest 'MOUSE_LIVE_MOVE_OK'",start) < q.index("Wait-Guest 'MOUSE_LIVE_PRESS_OK'",start) < q.index("Wait-Guest 'MOUSE_LIVE_RELEASE_OK'",start)
assert py.index("wait_guest('MOUSE_LIVE_MOVE_OK')") < py.index("wait_guest('MOUSE_LIVE_PRESS_OK')") < py.index("wait_guest('MOUSE_LIVE_RELEASE_OK')")
assert '$keyHold = 30; $keyGap = 60' in q and 'Start-Sleep -Milliseconds 250' in q
assert 'status=SKIPPED_PREVIOUSLY_MEASURED' in s and '$ProbeWhpx' in s
print('PASS: bounded readiness polling, first mouse event acknowledgements, bounded key pacing, optional accelerator replay (static)')
