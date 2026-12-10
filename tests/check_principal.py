"""Independent principal probe rebuild and source contract (not VM execution)."""
from pathlib import Path
import subprocess,tempfile
r=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as d:
    obj=Path(d)/'app.o';raw=Path(d)/'app.bin'
    subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/'apps/principal_probe.S'),'-o',str(obj)],check=True)
    subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
    assert len(raw.read_bytes())==633 and raw.read_bytes()==(r/'apps/principal_probe.bin').read_bytes()
    assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
u=(r/'src/user.rs').read_text();p=(r/'src/user_principal.rs').read_text();a=(r/'apps/abi.rs').read_text();s=(r/'apps/sdk.rs').read_text();ap=(r/'src/ap_ring3.rs').read_text();t=(r/'src/terminal.rs').read_text()
assert 'GETUID: u64 = 0x5b05' in a and 'UID_GUEST: u64 = 1000' in a and 'UID_SERVICE: u64 = 2000' in a
assert 'if uid!=UID_GUEST && uid!=UID_SERVICE' in a and 'if arg!=0 || reserved!=0' in a
assert 'pub fn uid()->Result<u64>' in s
assert 'write_volatile(addr_of_mut!(ACTIVE_UID), self.uid)' in u and 'write_volatile(addr_of_mut!(ACTIVE_UID), 0)' in u
assert u.count('uid:abi::UID_GUEST,')==6 and 't.process.uid=if role==Role::Service' in u
assert 'if uid!=abi::UID_GUEST{return Some(-13);}' in u and 'dst.process.uid!=uid' in u
assert 't.process.uid==abi::UID_GUEST {Some(Block::FileRead' in u and 't.process.uid==abi::UID_GUEST && t.stdio.is_some()' in u
assert ap.index('paging::current_cr3()!=job.key.root')<ap.index('if number==crate::user::abi::GETUID')
assert 'abi::identity(crate::user::abi::UID_GUEST,ptr,len)' in ap
assert 'if t.service_stopping{return false;}' in u and u.index('q.push(Message{sender:0,value})')<u.index('if value==2{t.service_stopping=true;}')
assert 'tasks.service_stopping(pid)' in t and 'PACKAGE UID: ' in t and 'tasks.task_uid(pid)' in t
assert 'self.service_signal(23004,2) || self.service_stopping(23004)' in p
trace=(r/'tests/check_package_trace.py').read_text()
assert '[int(m[1]) for m in uids]==[2000,1000,1000]' in trace
assert 'self.spawn_package(frames,&FAULT,Role::Service)' in p and 'self.reap_for(frames,Some(23003))' in p
assert 'self.service_signal(23001,1)' in p and 'self.cancel(23004)' in p and 'frames.audit_allocated()!=Some(allocated)' in p
assert 'table.principal_self_test(frames)' in u
print('PASS: independently rebuilt principal probe, immutable UID admission, private IPC and service lifecycle contracts (static only)')
