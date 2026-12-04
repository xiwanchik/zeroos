"""Static stress contract and independent accounting model, not a guest execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
u=(r/'src/user.rs').read_text(); main=(r/'src/main.rs').read_text(); a=(r/'src/allocator.rs').read_text()
f=u.split('pub fn task_lifecycle_self_test',1)[1].split('// First independently linked',1)[0]
assert 'for batch in 0..250u64' in f and 'cycles += 4' in f
assert 'table.spawn_elf(frames, disk)' in f and 'table.spawn_elf(frames, crate::elf::MULTI)' in f
assert 'table.dispatch()' in f and 'table.cancel(pid)' in f and 'table.reap(frames) != 4' in f
assert 'frames.remaining() != before' in f and 'frames.audit_allocated() != Some(allocated)' in f
assert 'bits.count_ones()' in a and 'used.checked_add(self.free) == Some(self.total)' in a
assert 'table.list().count() != 0' in f and 'table.next_pid != first + 4' in f
assert 'read_volatile(addr_of!(PROCESS_FAULT))[0]' in f and 'exit_status != Some(1)' in f
assert 'a.pages.iter().chain(a.extra.iter())' in f and 'b.extra.contains(p)' in f
assert next(l for l in main.splitlines() if 'user::task_lifecycle_self_test' in l).startswith('        ')
for m in ('TASK LIFECYCLE CYCLES: 1000','TASK LIFECYCLE RESULTS: EXIT 500 FAULT 250 CANCEL 250','TASK_LIFECYCLE_RECLAIM_OK'):
 for name in ('smoke.ps1','smoke.py'): assert m in (r/name).read_text()
 assert m in (r/'smoke.ps1').read_text().split('$forbidden = @(',1)[1].split(')',1)[0]
# Model accounting with four distinct allocations per batch and monotonic PIDs.
free=set(range(64)); live={}; results=[0,0,0]; created=0
for batch in range(250):
 for i,(size,outcome) in enumerate(((6,0),(10,0),(6,1),(6,2))):
  pid=10000+batch*4+i; pages=set(sorted(free)[:size]); assert len(pages)==size
  free-=pages; live[pid]=(pages,outcome); created+=1
 assert len(free)==36 and len(live)==4
 for pages,outcome in live.values():
  assert not free.intersection(pages); free|=pages; results[outcome]+=1
 live.clear(); assert len(free)==64
assert created==1000 and results==[500,250,250]
print('PASS: lifecycle stress source, host markers and independent allocation model (not guest execution)')
