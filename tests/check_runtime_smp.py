"""Source and bounded mailbox protocol model; no privileged execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'src/smp.rs').read_text(); t=(r/'src/terminal.rs').read_text(); h=(r/'smoke.ps1').read_text()
worker=s.split('fn runtime_worker(',1)[1].split('pub fn runtime_ready',1)[0]
assert worker.index('asm!("cli"')<worker.index('WAKE_HITS')<worker.index('asm!("sti", "hlt"')
assert 'seq.checked_add(1) != Some(cmd)' in worker and 'wakes != wake_seen + 1' in worker
assert 'RUNTIME_ARRIVED.fetch_add' in worker and 'RUNTIME_RELEASE.load(Ordering::Acquire)==cmd' in worker
assert worker.index('slot.result.store')<worker.index('slot.completed.store(cmd, Ordering::Release)')
for forbidden in ('serial::','paging::','user::','allocator::','nvme::','virtio_gpu::','pci::'):
    assert forbidden not in worker
assert 'slot.completed.store(STOP, Ordering::Release);\n            runtime_worker' in s
probe=s.split('pub(crate) struct RuntimeProbe',1)[1].split('// Each directed IPI',1)[0]
assert probe.index('RUNTIME_ARRIVED.store(0')<probe.index('post(slot,rate,base,seq)')<probe.index('RUNTIME_ARRIVED.load')<probe.index('RUNTIME_RELEASE.store(self.seq')<probe.index('slot.completed.load(Ordering::Acquire)==seq')<probe.index('RUNTIME_SEQ.store(seq')
assert 'paging::current_cr3()' in probe and 'BSP_ID.load' in probe and 'result!=expected(start,count)' in probe
assert t.index('crate::smp::runtime_ready()')<t.index('serial::line("TERMINAL_READY")')
assert 'Command::Smp =>' in t and 'SMP_RUNTIME_PROBE_FAILED' in t
assert h.count('(Test-RuntimeSmp $data $case.Cpu)')==3
for n in ('qmp-input.ps1','tests/qmp_input.py'):
    assert 'SMP_RUNTIME_PROBE_OK' in (r/n).read_text()
for cpus in (1,2,4):
    slots=[2**64-1]*(cpus-1); seq=2**63
    expected=[]
    for invocation in range(2):
        sums=[]
        for k in range(2):
            prev=seq;seq+=1
            assert all(x==(2**64-1 if prev==2**63 else prev) for x in slots)
            arrivals=len(slots);assert arrivals==cpus-1
            total=0
            for i in range(k*cpus,(k+1)*cpus):
                start=1000*(i+1);count=256+17*i
                total+=sum(x*x for x in range(start,start+count))
            sums.append(total)
            slots=[seq]*len(slots)
        expected.append(sums)
    assert expected[0]==expected[1]
    assert f"{cpus}='{','.join(map(str,expected[0]))}'" in h
print('PASS: runtime mailbox ownership, bounded barrier, IPI idle protocol, repeated epochs and independent host sums (static/model)')
