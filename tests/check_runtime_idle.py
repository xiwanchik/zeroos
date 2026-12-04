"""Static source integration and instruction encoding, not actual LAPIC execution."""
from pathlib import Path
import subprocess, tempfile
r=Path(__file__).resolve().parents[1]
t=(r/'src/timer.rs').read_text(); c=(r/'src/terminal.rs').read_text(); idle=t.split('pub(crate) struct Idle')[1]
assert 'let reload = CAL_RELOAD' in idle and 'reload / 5' in idle
assert idle.count('asm!("sti", "hlt", "cli", options(nostack))') == 1
assert idle.index('cpu::install_irq(VECTOR, timer_irq)') < idle.index('apic.write(INITIAL, reload / 5)') < idle.index('asm!("sti", "hlt", "cli"')
post=idle.split('asm!("sti", "hlt", "cli"')[1]
assert post.index('apic.write(LVT_TIMER, MASK | VECTOR as u32)') < post.index('apic.write(INITIAL, 0)') < post.index('TICKS.load(Ordering::Relaxed) != before')
assert 'self.wakes == 1' in idle and 'elapsed != 0' in idle
assert 'raw_input = true;' in c and c.count('idle.wait();')==2
assert 'if !raw_input && !scheduled && incoming.is_none() { idle.wait(); }' in c
assert 'let Some(byte) = incoming else { if !raw_input && !scheduled { idle.wait(); } continue; };' in c
assert 'idle.wakes > 0 && idle.elapsed_tsc > 0' in c
assert 'Command::Idle' in c and 'b"idle"' in c
for p in ('qmp-input.ps1','tests/qmp_input.py'):
 s=(r/p).read_text(); assert s.index('IDLE_TIMER_WAKE_OK') < s.index("'i','d','l','e','ret'") < s.index('IDLE_STATS_OK')
for p in ('smoke.ps1','smoke.py'):
 s=(r/p).read_text(); assert all(x in s for x in ('IDLE_TIMER_WAKE_OK','IDLE_STATS_OK'))
assert not any('IDLE_' in x for x in (r/'tests/fast-skip-markers.txt').read_text().splitlines())
with tempfile.TemporaryDirectory() as d:
 p=Path(d); (p/'idle.S').write_text('.text\n.global idle\nidle:\n sti\n hlt\n cli\n ret\n')
 subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(p/'idle.S'),'-o',str(p/'idle.o')],check=True)
 assert b'\xfb\xf4\xfa\xc3' in (p/'idle.o').read_bytes()
print('PASS: idle instruction order, calibrated timer and IRQ-gated stats, input drain policy, QMP contract (static/assembly only)')
