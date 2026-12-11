"""Independent lifecycle model and integration contract; real Ring 3 checks run in QEMU."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
class Model:
    def __init__(self):self.tasks={};self.pid=1000;self.pages=0;self.home=False
    def set_home(self,enabled):
        if self.tasks:return False
        self.home=enabled;return True
    def spawn(self,fault=False):
        if len(self.tasks)==(5 if self.home else 4):return None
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
assert m.set_home(True)
assert [m.spawn() for _ in range(5)]==list(range(1005,1010)) and m.spawn() is None and m.pages==30
assert not m.set_home(False) and not m.set_home(True)
for pid in range(1005,1010):assert m.cancel(pid)
assert m.reap()==5 and m.pages==0 and m.set_home(False)
assert [m.spawn() for _ in range(4)]==list(range(1010,1014)) and m.spawn() is None
u=(r/'src/user.rs').read_text();t=(r/'src/terminal.rs').read_text();main=(r/'src/main.rs').read_text()
a=(r/'src/alpha.rs').read_text();g=(r/'src/user_surface.rs').read_text();c=(r/'src/cpu.rs').read_text()
assert 'TASK_ENTRY_STACK_COUNT: usize = 5' in c and 'BASE_TASK_CAPACITY: usize = 4' in u
assert 'home_capacity: false' in u and u.count('let index = self.free_task_slot()?;')==2
assert 'self.slots[..limit].iter().position(Option::is_none)' in u
assert 'if self.slots.iter().any(Option::is_some) || self.ap_flight.iter().any(Option::is_some){return false;}' in u
assert 'data_mode && files_mode && !tasks.set_home_capacity(true)' in a and 'self.data_mode && self.files_mode && !tasks.set_home_capacity(false)' in a
assert 'self.spawn_alpha_document(frames,false,true)!=Some(first+3)' in g and 'self.spawn_alpha_file_data(frames,false,true)!=Some(first+4)' in g
assert 'self.reap(frames)!=5' in g and g.index('ZEROOS_P6_HOME_FIVE_TASKS_OK')<g.index('ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK')
assert 'Desktop launch refused before expected marker' in (r/'qmp-input.ps1').read_text()
ci=(r/'.github/workflows/ci.yml').read_text()
for script,receipt in [('check_task_table','task-table-model.txt'),('check_runtime_resume','task-resume-model.txt'),('check_task_lifecycle','task-lifecycle-model.txt')]:
    assert f'python3 tests/{script}.py | tee evidence/{receipt}' in ci and receipt in ci.split('  windows-full:',1)[1]
assert 'Independent task capacity evidence missing' in ci
assert 'pid.checked_add(1)?' in u and '.min_by_key(|(_,t)| (t.process.pid <= last, t.process.pid))' in u
assert 't.process.run()' in u and 't.process.destroy(frames)' in u and 'before + owned' in u
assert 'ProcessState::Cancelled' in u and 'flags & 0x200 != 0' in u
assert 'task_table_self_test(&mut frames)' in main and 'let mut tasks=crate::user::TaskTable::new();' in t
for marker in ('TASK_TABLE_CAPACITY_OK','TASK_TABLE_DISPATCH_OK','TASK_TABLE_RECLAIM_OK'):
    assert marker in u and all(marker in (r/p).read_text() for p in ('smoke.py','smoke.ps1'))
for marker in ('TASK SPAWN: 1000','TASK SPAWN: 1001','TASK 1000 READY','TASK 1001 READY','TASK 1000 EXITED','TASK 1001 CANCELLED','TASK REAPED: 2','TASK TABLE EMPTY'):
    assert all(marker in (r/p).read_text() for p in ('smoke.py','smoke.ps1','qmp-input.ps1','tests/qmp_input.py','tests/fast-skip-markers.txt'))
print('PASS: independent FIFO lifecycle model, capacity, fault, cancel/reap, PID monotonicity and QMP integration (not Rust execution)')
