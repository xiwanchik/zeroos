"""Static contracts for the optional Windows accelerator profile; no VM simulation."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'smoke.ps1').read_text(); q=(r/'qmp-input.ps1').read_text()
assert s.index('$cases = @($normalCases) + @($cases)') < s.index('$cases += @{Ram=512;Cpu=2;Normal=$true;Whpx=$true}')
assert 'status=SKIPPED_FAST' in s and 'status=SKIPPED_TCG_FAILURE' in s
assert 'status=SKIPPED_PREVIOUSLY_MEASURED' in s and 'ZEROOS_PROBE_WHPX' in s and '[switch]$ProbeWhpx' in s
assert 'status=NOT_BUILT_IN' in s and 'status=PROBE_ERROR' in s
assert "-accel help 2>&1" in s and "'(?m)^\s*whpx\s*$'" in s
assert "if ($case.Whpx) { $argsLine = $argsLine.Replace('-accel tcg','-accel whpx') }" in s
assert '-accel whpx:tcg' not in s and '-accel whpx,ssd=off' not in s
assert 'New-ZeroFlash -Pair $pair' in s and '$caseTimeout = if ($case.Whpx) { 30 } else { $Timeout }' in s
assert '-NormalOnly -VerifyWhpx' in s
assert "execute='query-accelerators'" in q and "$accel.enabled -cne 'whpx'" in q
assert "if ($request.execute -eq 'query-accelerators') { return $reply.return }" in q
assert q.index("$accel.enabled -cne 'whpx'") < q.index("Wait-Guest 'IDLE_TIMER_WAKE_OK'")
assert "'logs/whpx-result.txt'" in s and "'logs/ram512-cpu2-normal-whpx.serial.log.accelerator.json'" in s
assert s.count('$integrityOk = $false')+s.count('$integrityOk=$false')==4
assert 'if (-not $integrityOk) { $results += "$name FAIL ($log)" }' in s
assert "if (@($results | Where-Object { $_ -match ' FAIL ' }).Count -gt 0) { throw 'Smoke test failed." in s
assert "'accelerator=tcg'" in s and 'profiles=$($cases.Count)' in s
print('PASS: optional WHPX profile, strict active accelerator verification, separate results, mandatory disk and EFI integrity (static)')
