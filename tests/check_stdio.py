"""Independent shell/stdio assembly and static integration; no VM claim."""
from pathlib import Path
import subprocess,tempfile
r=Path(__file__).resolve().parents[1]
with tempfile.TemporaryDirectory() as d:
    for name,size in [('shell',565),('stdio_probe',966)]:
        obj=Path(d)/'app.o';raw=Path(d)/'app.bin'
        subprocess.run(['clang','-c','-target','x86_64-unknown-linux-gnu',str(r/f'apps/{name}.S'),'-o',str(obj)],check=True)
        subprocess.run(['objcopy','-O','binary','-j','.text',str(obj),str(raw)],check=True)
        b=raw.read_bytes();assert len(b)==size and b==(r/f'apps/{name}.bin').read_bytes()
        assert b'\xb8\x04\x5b\x00\x00\xcd\x80' in b
        assert 'There are no relocations' in subprocess.check_output(['readelf','-r',str(obj)],text=True)
u=(r/'src/user.rs').read_text();s=(r/'src/user_stdio.rs').read_text();t=(r/'src/terminal.rs').read_text()
assert 'Some(Block::Stdio(lease.generation))' in u and 'self.service_stdio()' in u
assert 't.stdio.is_some()' in u and 't.stdio=None' in u
assert 'file_stack_alias(space,ptr,len)' in s and 'file_stack_alias(space,buf,count)' in s
assert 'if self.len==0{return None;}' in s and 'if self.output.is_some(){return None;}' in s
assert 'self.reap_for(frames,Some(22003))' in s and 'self.reap_for(frames,Some(22002))' in s
assert 'console_input(22001' in s and 'console_input(22004' in s
assert 'ZEROOS_P4_STDIO_SHELL_ISOLATION_OK' in s and 'table.stdio_self_test(frames,&mut raw)' in u
assert 'tasks.console_input(pid,byte)' in t and 'tasks.console_output(pid)' in t and 'tasks.reap_for(frames,Some(pid))' in t
assert 'if discard_input' in t and 'foreground=None;discard_input=true' in t
for p in ['smoke.ps1','smoke.py']:
    assert 'ZEROOS_P4_STDIO_SHELL_ISOLATION_OK' in (r/p).read_text()
print('PASS: independently rebuilt shell and stdio probes, blocking/foreground integration (static only)')

# Cache is a pinned installer only; no bypass of the existing digest/VM pins.
setup=(r/'setup.ps1').read_text(encoding='utf-8-sig');ci=(r/'.github/workflows/ci.yml').read_text()
assert 'ZEROOS_QEMU_INSTALLER_CACHE' in setup and 'ZEROOS_QEMU_INSTALLER_CACHE' in ci
assert setup.index('Copy-Item -LiteralPath $cached -Destination $installer')<setup.index('Get-FileHash -LiteralPath $installer -Algorithm SHA512')<setup.index('Start-Process -FilePath $installer')
assert 'if ($actual -ne $expected)' in setup and 'qemu-windows-x64-installer-' in ci
assert 'restore-keys:' not in ci and 'path: .zeroos-tool-cache/qemu-w64-setup-20260811.exe' in ci
