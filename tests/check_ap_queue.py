"""AP FIFO publication, ownership and reclaim contract; static/model, not a VM run."""
from pathlib import Path
import re
r=Path(__file__).resolve().parents[1]
s=(r/'src/ap_ring3.rs').read_text(); smp=(r/'src/smp.rs').read_text()
depth=int(re.search(r'QUEUE_DEPTH: usize = (\d+)',s)[1]); assert depth==3
prepare=s.split('unsafe fn prepare(',1)[1].split('pub(crate) fn drained',1)[0]
run=s.split('unsafe fn run(',1)[1].split('unsafe fn run_one',1)[0]
reclaim=s.split('unsafe fn reclaim(',1)[1].split('#[unsafe(naked)]',1)[0]
probe=smp.split('pub(crate) struct RuntimeProbe',1)[1].split('// Each directed IPI',1)[0]
assert 'queue.jobs.get(position)?' in prepare and 'queue.tail.load(Ordering::Acquire)!=position' in prepare
assert prepare.index('job.root.store')<prepare.index('queue.tail.store(position+1,Ordering::Release)')
assert run.index('queue.tail.load(Ordering::Acquire)')<run.index('run_one(index,id,&queue.jobs[position],state,true)')<run.index('queue.head.store(position+1,Ordering::Release)')
assert 'drained(slot)!=Some(QUEUE_DEPTH)' in reclaim
assert reclaim.index('frames.release')<reclaim.index('job.root.store(0')<reclaim.index('queue.head.store(0')<reclaim.index('queue.tail.store(0')
assert probe.index('ap_ring3::prepare')<probe.index('post(slot,rate,base,seq)')<probe.index('slot.completed.load(Ordering::Acquire)==seq')<probe.index('ap_ring3::drained(i) else')<probe.index('ap_ring3::reclaim')<probe.index('free.checked_add(pages)!=Some(frames.remaining())')
assert 'exits!=(cpus-1)*DEPTH' in probe
assert 'SMP RUNTIME AP QUEUE LANE:' in probe
for cpus in (1,2,4,16):
    queues=[[] for _ in range(cpus-1)]; live=set()
    for round in range(2):
        for lane,q in enumerate(queues):
            for i in range(depth):
                assert len(q)==i and len(q)<depth
                root=(round*16+lane)*depth+i+1
                assert root not in live
                live.add(root); q.append(root)
            assert len(q)==depth
        heads=[0]*len(queues); done=[[] for _ in queues]
        for i in range(depth):
            for lane in reversed(range(len(queues))):
                root=queues[lane][heads[lane]]; assert root in live
                done[lane].append(root); heads[lane]+=1
                if i+1<depth: assert heads[lane]<depth
        assert all(x==depth for x in heads) and done==queues
        for q in queues:
            for root in q: live.remove(root)
            q.clear()
        assert not live
        assert sum(heads)==depth*(cpus-1)
for name in ('smoke.ps1','smoke.py'):
    h=(r/name).read_text(); assert 'SMP_RUNTIME_AP_QUEUE_OK' in h and 'SMP RUNTIME AP QUEUE LANE:' in h
print('PASS: bounded AP FIFO ownership/publication, ordered drain, acknowledgement before reclaim, reuse and host evidence (static/model)')
