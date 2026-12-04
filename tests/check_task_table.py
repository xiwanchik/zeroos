"""Independent lifecycle model and integration contract; real Ring 3 checks run in QEMU."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
class Model:
    def __init__(self):self.tasks={};self.pid=1000;self.pages=0
    def spawn(self,fault=False):
        if len(self.tasks)==4:return None
        p=self.pid;self.pid+=1;self.tasks[p]=('READY',fault);self.pages+=6;return p
    def dispatch(self):
        ready=[p for p,t in self.tasks.items() if t[0]=='READY']
        if not ready:return None
        p=min(ready);state='FAULTED' if self.tasks[p][1] else 'EXITED';self.tasks[p]=(state,False);return p,state
    def cancel(self,p):
        if p not in self.tasks or self.tasks[p][0]!='READY':return False
        self.tasks[p]=('CANCELLED',False);return True
    def reap(self):
        gone=[p for p,t in self.tasks.items() if t[0]!='READY'];self.pages-=6*len(gone)
        for p in gone:del self.tasks[p]
        return len(gone)
m=Model();assert [m.spawn(),m.spawn(True),m.spawn(),m.spawn()]==list(range(1000,1004));assert m.spawn() is None and m.pages==24
assert m.reap()==0 and not m.cancel(999)
assert m.dispatch()==(1000,'EXITED') and not m.cancel(1000)
assert m.dispatch()==(1001,'FAULTED') and m.cancel(1002) and not m.cancel(1002)
assert m.reap()==3 and m.pages==6 and m.spawn()==1004
assert m.dispatch()==(1003,'EXITED') and m.dispatch()==(1004,'EXITED') and m.dispatch() is None
assert m.reap()==2 and m.reap()==0 and m.pages==0 and not m.tasks
u=(r/'src/user.rs').read_text();t=(r/'src/terminal.rs').read_text();main=(r/'src/main.rs').read_text()
assert 'pid.checked_add(1)?' in u and '.min_by_key(|(_,t)| (t.process.pid <= last, t.process.pid))' in u
assert 't.process.run()' in u and 't.process.destroy(frames)' in u and 'before + owned' in u
assert 'ProcessState::Cancelled' in u and 'flags & 0x200 != 0' in u
assert 'task_table_self_test(&mut frames)' in main and 'let mut tasks=crate::user::TaskTable::new();' in t
for marker in ('TASK_TABLE_CAPACITY_OK','TASK_TABLE_DISPATCH_OK','TASK_TABLE_RECLAIM_OK'):
    assert marker in u and all(marker in (r/p).read_text() for p in ('smoke.py','smoke.ps1'))
for marker in ('TASK SPAWN: 1000','TASK SPAWN: 1001','TASK 1000 READY','TASK 1001 READY','TASK 1000 EXITED','TASK 1001 CANCELLED','TASK REAPED: 2','TASK TABLE EMPTY'):
    assert all(marker in (r/p).read_text() for p in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py','tests/fast-skip-markers.txt'))
print('PASS: independent FIFO lifecycle model, capacity, fault, cancel/reap, PID monotonicity and QMP integration (not Rust execution)')
