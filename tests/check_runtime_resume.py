"""Independent round-robin model and runtime integration contract (not guest execution)."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
u=(r/'src/user.rs').read_text(); c=(r/'src/cpu.rs').read_text(); t=(r/'src/terminal.rs').read_text()
class Queue:
 def __init__(self):self.ready={};self.last=0;self.next=1000
 def spawn(self,n):
  p=self.next;self.next+=1;self.ready[p]=n;return p
 def dispatch(self):
  p=min(self.ready,key=lambda p:(p<=self.last,p));self.last=p;self.ready[p]-=1
  if self.ready[p]==0:del self.ready[p];return p,'EXITED'
  return p,'YIELDED'
q=Queue();a=q.spawn(2);b=q.spawn(2)
assert [q.dispatch() for _ in range(4)]==[(a,'YIELDED'),(b,'YIELDED'),(a,'EXITED'),(b,'EXITED')]
a=q.spawn(3);b=q.spawn(1);assert q.dispatch()==(a,'YIELDED');del q.ready[a];assert q.dispatch()==(b,'EXITED')
assert 'last_pid: 0' in u and '(t.process.pid <= last, t.process.pid)' in u
assert 'context: Option<ResumeContext>' in u and 'cpu::reset_task_entry_stack(index)' in u
assert u.index('cpu::select_task_entry_stack(index)') < u.index('t.process.execute_inner(Some(c))') < u.index('cpu::restore_entry_stack();')
assert 'read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected' in u and 'f[5] == expected_sp' in u
assert 'lea rax, [rsp + 120]' in u and 'entry_sp = sym CONTEXT_ENTRY_SP' in u
assert 'TASK_ENTRY_STACK_COUNT: usize = 4' in c and 'STACK_BYTES: usize = 32 * 1024' in c
assert 'write_unaligned([task_entry_stack_top(slot), 0, 0])' in c and 'write_unaligned([default_entry_stack_top(), 0, 0])' in c
assert 'before + owned' in u and 'table.cancel(1002)' in u and 'table.reap(frames) != 0' in u
assert 'Command::SpawnResume' in t and 'tasks.spawn_resume(frames)' in t
for marker in ('TASK_RESUME_ROUND_ROBIN_OK','TASK_RESUME_STACKS_OK','TASK_RESUME_RECLAIM_OK'):
 assert marker in u and marker in (r/'smoke.ps1').read_text() and marker in (r/'smoke.py').read_text()
ps=(r/'qmp-input.ps1').read_text();py=(r/'tests/qmp_input.py').read_text()
assert 'Test-ResumeTasks 1001 1002 1' in ps and 'Test-ResumeTasks 1002 1003 2' in ps
assert "Wait-Guest 'TASK TABLE EMPTY' 2" in ps and "wait_guest('TASK TABLE EMPTY',2)" in py
print('PASS: round-robin model, per-slot TSS stacks and actual terminal scenario contract (static/model)')
