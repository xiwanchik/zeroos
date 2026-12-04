"""Bounded live publication protocol: source assertions and interleaving model, not guest execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
a=(r/'src/ap_ring3.rs').read_text(); s=(r/'src/smp.rs').read_text()
p=a.split('unsafe fn prepare(',1)[1].split('pub(crate) fn awaiting',1)[0]
q=a.split('pub(crate) fn awaiting(',1)[1].split('pub(crate) fn drained',1)[0]
w=a.split('fn wait_published(',1)[1].split('unsafe fn run_one',1)[0]
b=s.split('pub(crate) struct RuntimeProbe',1)[1].split('// Each directed IPI',1)[0]
assert 'queue.head.load(Ordering::Acquire)>position' in p
assert p.index('job.root.store') < p.index('queue.tail.store(position+1,Ordering::Release)')
assert 'queue.waiting.load(Ordering::Acquire)==position+1' in q and 'queue.head.load(Ordering::Acquire)==(if position==1 { 0 } else { position })' in q and 'queue.tail.load(Ordering::Acquire)==position' in q
assert w.index('queue.waiting.store(position+1,Ordering::Release)')<w.index('while queue.tail.load(Ordering::Acquire)<=position')<w.index('queue.waiting.store(0,Ordering::Release)')<w.index('run_one(index,id,&queue.jobs[position],state,true)')<w.index('queue.head.store(position+1,Ordering::Release)')
assert 'rate.saturating_mul(2)' in w and 'return false' in w
# Guard the two specific E0133 regressions in the safe helper (not a Rust type check).
assert 'let start=unsafe { crate::timer::tsc() };' in w
assert '(unsafe { crate::timer::tsc() }).wrapping_sub(start)' in w
assert b.index('RUNTIME_RELEASE.store(self.seq,Ordering::Release)')<b.index('crate::ap_ring3::awaiting(i,j)')<b.index('if !self.publish(frames,i,j)', b.index('crate::ap_ring3::awaiting(i,j)'))<b.index('slot.completed.load(Ordering::Acquire)==seq')<b.index('ap_ring3::reclaim')
assert 'self.live_enqueues!=(cpus-1)*(DEPTH-initial)' in b
for filename in ('smoke.ps1','smoke.py'):
    h=(r/filename).read_text()
    assert 'SMP RUNTIME AP LIVE ENQUEUES:' in h and 'SMP_RUNTIME_AP_LIVE_QUEUE_OK' in h
# Model both publication schedules, including B publication while A is suspended.
for initial in (1,3):
    head,tail=0,initial
    slices=[0,0]; done=[False,False]; trace=[]; live=0
    for quantum in range(3):
        for position in range(2):
            if tail<=position:
                assert position==1 and head==0 and slices==[1,0]
                tail+=1; live+=1
            assert slices[position]==quantum and not done[position]
            trace.append(position+1)
            if quantum<2:slices[position]+=1
            else:done[position]=True;head=position+1
    assert all(done) and head==2
    if tail==2:tail+=1;live+=1
    assert tail==3 and live==3-initial and trace==[1,2,1,2,1,2]
print('PASS: live AP publication while A is suspended, bounded wait and ordered final retirement (static/model)')
