"""Independent assembly rebuild and source checks, not a VM emulator."""
from pathlib import Path
import subprocess, tempfile
r=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as td:
    for role, size in (('sender',975),('receiver',376)):
        obj=Path(td)/'probe.o'; raw=Path(td)/'probe.bin'
        args=['clang','-c','-target','x86_64-unknown-linux-gnu']
        if role=='receiver':args+=['-Wa,-defsym,RECEIVER=1']
        subprocess.run(args+[str(r/'apps/ipc_probe.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        data=raw.read_bytes()
        assert len(data)==size and data==(r/f'apps/ipc_{role}.bin').read_bytes()
        assert b'\xb8\x03\x5b\x00\x00\xcd\x80' in data
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
u=(r/'src/user.rs').read_text();t=(r/'src/terminal.rs').read_text()
a=(r/'apps/abi.rs').read_text();sdk=(r/'apps/sdk.rs').read_text()
assert 'IPC: u64 = 0x5b03' in a and 'IPC_BYTES: u64 = 32' in a
assert 'mailbox:None' in u and 'mailbox=Some(Mailbox::new())' in u
assert 'Some(Block::Ipc(lease.generation))' in u and 't.elf_task && !t.ap_runtime && t.mailbox.is_some()' in u
assert 't.owner.is_some() || t.ap_runtime || t.mailbox.is_none()' in u
assert 'c.frame[12],c.frame[7]' in u and 'c.frame[14]!=0' in u
assert 'file_stack_alias(&t.process.space,ptr,len)' in u and 'if reserved!=0{return Some(-22);}' in u
assert 'Message{sender:pid,value}' in u and 'dst.mailbox.as_mut()' in u
source=(r/'apps/ipc_probe.S').read_text()
assert 'request 1, 21002, 99, -13' in source and 'request 1, 21000, 99, -38' in source
assert 'mov eax, 61\n    mov edx, 21000\n    int 0x80' in source
assert 't.mailbox=None' in u and 'table.reap(frames)!=3' in u
assert 'ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK' in u
assert 'Command::ExecIpc' in t and 'tasks.spawn_ipc_elf(frames,&read_buffer[..n])' in t
assert 'pub fn send(peer:u64,value:u64)' in sdk and 'pub fn receive()' in sdk
print('PASS: independent IPC probe bytes, bounded admission/record/cleanup source contracts (static only)')
