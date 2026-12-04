"""BSP controller, nonblocking service and ownership contract; model/static only."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'src/smp.rs').read_text().split('pub(crate) struct RuntimeProbe',1)[1].split('// Each directed IPI',1)[0]
t=(r/'src/terminal.rs').read_text()
assert 'while ' not in s and 'wait(rate,' not in s and 'spin_loop' not in s
assert 'ProbePhase::Failed' in s and 'self.rate.saturating_mul(2)' in s
assert s.index('self.spaces[i][j]=Some(space)')<s.index('self.published[i]+=1')
assert 'free.checked_sub(pages)==Some(frames.remaining())' in s
assert s.index('slot.completed.load(Ordering::Acquire)==seq')<s.index('self.spaces[i][j].take()')<s.index('ap_ring3::reclaim')<s.index('free.checked_add(pages)')
assert s.index('RUNTIME_RELEASE.store(self.seq')<s.index('self.arm(ProbePhase::Drain)')<s.index('self.polls=self.polls.saturating_add(1)')
assert 'return true; // one live publication per terminal iteration' in s
assert 'if self.active() || !self.owner_ok()' in s
assert t.index('let scheduled = tasks.auto_slice();')<t.index('smp_probe.poll(frames)')<t.index('keyboard::poll_byte()')
assert 'smp_probe.start()' in t and 'smp_probe.active()' in t
assert 'if !raw_input && !scheduled { idle.wait(); }' in t
for n in ('smoke.ps1','smoke.py'):
    h=(r/n).read_text(); assert 'SMP RUNTIME BSP POLLS:' in h and 'SMP_RUNTIME_AP_ASYNC_OK' in h
# Model lane readiness in reverse order, partial publication, another BSP allocation
# between iterations, and refusal to reclaim while any AP is unacknowledged.
for cpus in (1,2,4,16):
    n=cpus-1
    for initial in (3,1):
        published=[initial]*n; done=[False]*n; free=10000-6*initial*n
        owned=6*initial*n; polls=0; other=0
        for i in reversed(range(n)):
            while published[i]<3:
                polls+=1
                free-=1; other+=1  # unrelated BSP work
                before=free; free-=6; owned+=6; published[i]+=1
                assert before-free==6
            done[i]=True
            if not all(done): assert owned>0
        polls+=1
        assert all(done) and polls>=(3-initial)*n+1
        before=free; free+=owned; owned=0
        assert free==10000-other and free-before==18*n
print('PASS: nonblocking BSP phase controller, per-operation accounting, timeout and AP acknowledgement (static/model)')
