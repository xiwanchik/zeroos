"""Static diagnostic contract. Does not execute a guest or claim FULL."""
from pathlib import Path
import re
root = Path(__file__).resolve().parents[1]
src = (root / "src/smp.rs").read_text()
probe = src.split("impl RuntimeProbe {",1)[1].split("// Each directed IPI",1)[0]
codes = [int(x) for x in re.findall(r"self\.failure\((\d+),",probe)]
expected = {1,2,10,11,12,20,21,22,23,24,25,30,31,40,41,42,43,44,45,46,47,48,49,50,51,52,53,99}
assert len(codes) == len(expected) and set(codes) == expected
assert 'wrapping_sub(self.since)>=self.rate.saturating_mul(2)' in probe
assert 'if !self.step(frames) { self.phase=ProbePhase::Failed; return false; }' in probe
helper = probe.split("fn failure(",1)[1].split("fn publish(",1)[0]
assert 'SMP_RUNTIME_PROBE_ERROR ROUND=' in helper
for field in (' PHASE=', ' SEQ=', ' CODE=', ' LANE=', ' JOB='):
    assert field in helper
assert 'serial::line("");' in helper
assert 'ProbePhase::Prepare => 1' in helper and 'ProbePhase::Arrive => 2' in helper and 'ProbePhase::Drain => 3' in helper
step = probe.split("fn step(",1)[1]
assert step.count("return false;") == 2  # both propagate already logged publish failures
assert step.count('serial::line("SMP_RUNTIME_PROBE_OK");') == 1
assert step.index("self.round=1;") < step.index('serial::line("SMP_RUNTIME_PROBE_OK");')
assert 'if self.round==0 { DEPTH } else { 1 }' in step
assert 'RUNTIME_RELEASE.store(self.seq,Ordering::Release)' in step
assert 'RUNTIME_SEQ.store(seq,Ordering::Release)' in step
smoke = (root / "smoke.ps1").read_text()
trace = smoke.split('if (Test-Path -LiteralPath "logs/$name.xstate.log") {',1)[1].split('$proc.Dispose()',1)[0]
assert '[string]::IsNullOrEmpty($trace)' in trace and "$trace = '<empty>'" in trace
assert trace.index("IsNullOrEmpty") < trace.index("$trace.Trim()")
assert '$pass = $false' in trace and 'if ($pass) { $reason =' in trace
assert "Test-RuntimeSmp $data $case.Cpu $expectedXstateMode" in smoke
assert "SMP_RUNTIME_.*FAILED" in smoke
assert "PERSISTENCE $persistenceStatus" in smoke
print("SMP diagnostic contract: 28 unique failure codes; existing gates retained; no VM claim")
