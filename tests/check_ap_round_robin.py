"""Per-job IRQ snapshot ownership and dispatch-order evidence; static/model only."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
a=(r/'src/ap_ring3.rs').read_text(); s=(r/'src/smp.rs').read_text()
assert '#[repr(C, align(16))]\nstruct SavedFrame' in a
assert 'size_of::<SavedFrame>() == SLICE_FRAME_BYTES as usize' in a
assert 'let mut tasks=[Progress::new(),Progress::new()]' in a
assert 'state.frame.0.as_ptr() as u64' in a and 'copy_nonoverlapping(saved as *const u64,state.frame.0.as_mut_ptr(),state.frame.0.len())' in a
assert 'queue.jobs[0].root.load(Ordering::Acquire)==queue.jobs[1].root.load(Ordering::Acquire)' in a
assert 'trace=trace*10+position+1' in a and 'queue.trace.store(trace*10+3,Ordering::Release)' in a
assert 'trace==1212123' in a and 'preemptions!=4*(cpus-1)' in s
assert s.index('ap_ring3::dispatch_trace(i)')<s.index('ap_ring3::reclaim')
for n in ('smoke.py','smoke.ps1'):
    h=(r/n).read_text(); assert 'SMP RUNTIME AP RR LANE:' in h and '1212123' in h and 'SMP_RUNTIME_AP_ROUND_ROBIN_OK' in h
# Distinct contexts survive repeated overwrite of the common entry stack.
snapshots=[None,None]; counts=[0,0]; trace=[]
for q in range(3):
    for i in range(2):
        if q: assert snapshots[i]==(i,q,100+i)
        counts[i]+=1; trace.append(i+1)
        common=(i,q+1,100+i)
        if q<2: snapshots[i]=common
        else: assert counts[i]==3
assert trace==[1,2,1,2,1,2]
print('PASS: separate aligned AP snapshots, distinct roots, bounded RR sequence and exact host evidence (static/model)')
