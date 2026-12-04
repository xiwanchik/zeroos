"""CPU-local entry/context contracts and ownership model; not guest execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'src/runtime_context.rs').read_text(); c=(r/'src/cpu.rs').read_text(); m=(r/'src/smp.rs').read_text(); p=(r/'smoke.ps1').read_text(); y=(r/'smoke.py').read_text()
assert 'entry: Stack<STACK_BYTES>' in c and 'rsp).write_unaligned([entry, 0, 0])' in c
assert 'let gdtr = TablePtr { limit: 55, base: gdt as u64 }' in c
assert c.count('RUNTIME_ENTRY_VECTOR).write(Gate::with_ist(ap_ist_probe, 3))')==2
assert '"int 0x54"' in c and 'before == after && seen == top - 40' in c
assert 'cpu::configure_user_abi() || !init_ap_irq' in m
assert 'static LANES: [Lane; MAX_CPUS]' in s and 'UnsafeCell<Context>' in s and 'UnsafeCell<Stack>' in s
assert s.count('thread::probe(')==2 and 'thread::switch(lane.worker.get(), lane.dispatcher.get())' in s
assert s.index('lane.owner.compare_exchange')<s.index('thread::prepare')<s.index('lane.owner.store(0,Ordering::Release)')
assert 'paging::current_cr3()!=root' in s and 'stack_pointer()!=before' in s and 'read_volatile(ptr)' in s
assert 'for phase in 1..=2usize' in s and 'for phase in 1..=3usize' in s
assert s.count('cpu::runtime_entry_state(index)')==2
for token in ('serial::','allocator::','nvme::','virtio_gpu::','user::'):
    assert token not in s
worker=m.split('fn runtime_worker(',1)[1].split('pub fn runtime_ready',1)[0]
assert worker.index('RUNTIME_RELEASE.load')<worker.index('crate::runtime_context::run(index, id, cmd)')<worker.index('slot.completed.store(cmd, Ordering::Release)')
assert 'if user_ok { calculate(start,count) } else { u64::MAX }' in worker
assert 'crate::runtime_context::run(0,' in m
for text in (p,y):
    for key in ('SMP RUNTIME CONTEXT CPUS:', 'SMP RUNTIME CONTEXT SWITCHES:', 'SMP_RUNTIME_CONTEXT_OK'):
        assert key in text
for cpus in (1,2,4):
    for epoch in (1,2):
        owner=[None]*cpus; transitions=0
        for i in range(cpus):
            assert owner[i] is None; owner[i]=i
        for phase in (1,2,3):
            for i in range(cpus):
                assert owner[i]==i; transitions+=2
        for i in range(cpus): owner[i]=None
        assert transitions==6*cpus and all(x is None for x in owner)
print('PASS: CPU-local RSP0/IST3, context ownership, 3 dispatch/return pairs per CPU, host evidence (static/model)')
