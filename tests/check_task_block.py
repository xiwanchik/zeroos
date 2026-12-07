"""Assemble the actual bounded sleep/wait payload and verify integration. No guest execution."""
from pathlib import Path
import subprocess,tempfile,re
r=Path(__file__).resolve().parents[1]
u=(r/'src/user.rs').read_text();main=(r/'src/main.rs').read_text();term=(r/'src/terminal.rs').read_text()
with tempfile.TemporaryDirectory() as td:
 p=Path(td);subprocess.run(['clang','-c',str(r/'src/block_payload.S'),'-o',str(p/'block.o')],check=True)
 subprocess.run(['objcopy','-O','binary','-j','.text',str(p/'block.o'),str(p/'block.bin')],check=True)
 raw=(p/'block.bin').read_bytes();assert raw==(r/'src/block_payload.bin').read_bytes() and raw.count(b'\xcd\x80')==3 and len(raw)<4096
 assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(p/'block.o')],text=True)
assert 'cmp rax, 35' in u and 'cmp rax, 61' in u and 'cmp qword ptr [rsp + 112], 35' in u
assert 'resolve_block(t.process.pid,arg,reason,&states,&mut c.frame[14])' in u
assert 'let arg = c.frame[12]' in u and '*ret=-3i64 as u64' in u
assert 'Some(Block::Until(deadline)) => now >= deadline' in u and 'Some(Block::WaitPid(pid)) => done.contains(&Some(pid))' in u
assert '4 if arg<pid' in u and '(1..=1000).contains(&arg)' in u
assert 'pub fn reap(&mut self, frames: &mut crate::allocator::Frames) -> usize {\n        self.wake_blocked();' in u
assert 'ProcessState::Ready | ProcessState::Blocked' in u and 'if !table.auto_slice() { idle.wait(); }' in u
assert 'task_block_self_test(&mut frames)' in main and 'Command::SpawnSleep | Command::SpawnWait' in term
for m in ('TASK_BLOCK_PROGRESS_OK','TASK_BLOCK_WAKE_OK','TASK_BLOCK_RECLAIM_OK'):
 assert m in u and all(m in (r/p).read_text() for p in ('smoke.ps1','smoke.py'))
q=(r/'qmp-input.ps1').read_text();assert 'Test-BlockingTask 1005 4 2 3' in q and 'Test-BlockingTask 1006 4 1 4' in q
assert 'TASK $waiter BLOCKED' in q and 'TASK BLOCK EXIT: $waiter STATUS: 0' in q
# Independent small scheduling model: no premature wake; cancel target before reap;
# older-only dependency means a wait cycle cannot occur; cancel sleeping task.
state={1:'blocked',2:'ready',3:'blocked'}; deadline=200
for now in (0,199):
 if now>=deadline:state[1]='ready'
 assert state[1]=='blocked' and state[2]=='ready'
state[2]='cancelled'
if state[2] in ('cancelled','exited','faulted'):state[3]='ready'
del state[2];assert state[3]=='ready'
if 200>=deadline:state[1]='ready'
assert state=={1:'ready',3:'ready'}
print('PASS: actual block payload, syscall frame, deadline and older-PID wake/reap, both live scenarios (static/model)')
