"""Independent routing/path contract and source integration (not Rust execution)."""
from pathlib import Path
import re
r=Path(__file__).resolve().parents[1]
def split(path):
    if not path.startswith('/') or '/' not in path[1:]: raise ValueError
    mount,name=path[1:].split('/',1)
    if not re.fullmatch(r'[a-z0-9-]{1,16}',mount) or not 1<=len(name.encode())<=255 or name in ('.','..') or any(ord(c)<32 or ord(c)==127 or c in '/\\:' for c in name): raise ValueError
    return mount,name
assert split('/nvme/hello.txt')==('nvme','hello.txt')
assert split('/probe/HELLO.TXT')==('probe','HELLO.TXT')
for p in ('nvme/HELLO.TXT','/nvme/../HELLO.TXT','/nvme/.','/nvme//HELLO.TXT','/nvme/','/nvme/A:B','/nvme/A\\B','/NVME/HELLO.TXT','/nvme/'+('x'*256)):
    try: split(p)
    except ValueError: pass
    else: raise AssertionError(p)
s=(r/'src/vfs.rs').read_text();f=(r/'src/fat16.rs').read_text();g=(r/'src/files.rs').read_text();n=(r/'src/nvme.rs').read_text()
assert 'pub trait Filesystem' in s and 'dyn Filesystem' in s and 'impl<B: Backend> Filesystem for Fat16' in f
assert 'm.fs.read_file(name, out)' in s and 'm.fs.root_entry(index)' in s
assert 'vfs.read("/nvme/DISKAPP.ELF", app)' in s and 'crate::files::snapshot(vfs' in s
assert 'vfs.root_entry(mount,i)' in g and 'vfs.read_root(mount,name,buffer)' in g
assert 'crate::vfs::boot_test(&mut dev,catalog,app)' in n and 'crate::fat16::read_app' not in n
for m in re.findall(r'"(VFS_[A-Z_]+_OK)"',s):
    assert all(m in (r/p).read_text() for p in ('smoke.py','smoke.ps1'))
assert len(re.findall(r'"(VFS_[A-Z_]+_OK)"',s))==7
print('PASS: VFS mount routing, path model, error contract, catalog/ELF integration (static/model)')
