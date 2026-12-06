//! Bounded, read-only virtual filesystem; independent of the on-disk format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Io, Format, Missing, Buffer, Chain, Path, Mount, Full }
#[derive(Clone, Copy)]
pub struct DirEntry { pub name: [u8; 64], pub len: usize, pub size: u64 }
impl DirEntry {
    pub fn name(&self) -> Result<&str, Error> {
        core::str::from_utf8(self.name.get(..self.len).ok_or(Error::Format)?).map_err(|_| Error::Format)
    }
}
pub trait Filesystem {
    fn root_entry(&mut self, index: usize) -> Result<Option<DirEntry>, Error>;
    fn read_file(&mut self, name: &str, out: &mut [u8]) -> Result<usize, Error>;
}
struct Mount<'a> { name: &'static str, fs: &'a mut dyn Filesystem }
pub struct Vfs<'a> { mounts: [Option<Mount<'a>>; 4] }
fn valid_mount(name: &str) -> bool {
    !name.is_empty() && name.len() <= 16 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn valid_component(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255 && name != "." && name != ".."
        && !name.bytes().any(|b| b < 32 || b == 127 || b == b'\\' || b == b':' || b == b'/')
}
pub(crate) fn split(path: &str) -> Result<(&str, &str), Error> {
    let (mount, name) = path.strip_prefix('/').and_then(|p| p.split_once('/')).ok_or(Error::Path)?;
    if !valid_mount(mount) || !valid_component(name) { return Err(Error::Path); }
    Ok((mount, name))
}
impl<'a> Vfs<'a> {
    pub fn new() -> Self { Self { mounts: [None, None, None, None] } }
    pub fn mount(&mut self, name: &'static str, fs: &'a mut dyn Filesystem) -> Result<(), Error> {
        if !valid_mount(name) || self.mounts.iter().flatten().any(|m| m.name == name) { return Err(Error::Mount); }
        let slot = self.mounts.iter_mut().find(|s| s.is_none()).ok_or(Error::Full)?;
        *slot = Some(Mount { name, fs }); Ok(())
    }
    pub fn read(&mut self, path: &str, out: &mut [u8]) -> Result<usize, Error> {
        let (mount, name) = split(path)?;
        self.read_root(mount, name, out)
    }
    pub fn read_root(&mut self, mount: &str, name: &str, out: &mut [u8]) -> Result<usize, Error> {
        if !valid_mount(mount) || !valid_component(name) { return Err(Error::Path); }
        for m in self.mounts.iter_mut().flatten() {
            if m.name == mount { return m.fs.read_file(name, out); }
        }
        Err(Error::Mount)
    }
    pub fn root_entry(&mut self, mount: &str, index: usize) -> Result<Option<DirEntry>, Error> {
        if !valid_mount(mount) { return Err(Error::Path); }
        for m in self.mounts.iter_mut().flatten() {
            if m.name == mount { return m.fs.root_entry(index); }
        }
        Err(Error::Mount)
    }
}
// A second independent backend verifies dispatch of identical filenames.
struct Probe;
impl Filesystem for Probe {
    fn root_entry(&mut self, index: usize) -> Result<Option<DirEntry>, Error> {
        if index != 0 { return Ok(None); }
        let mut name = [0; 64]; name[..9].copy_from_slice(b"HELLO.TXT");
        Ok(Some(DirEntry { name, len: 9, size: 5 }))
    }
    fn read_file(&mut self, name: &str, out: &mut [u8]) -> Result<usize, Error> {
        if name != "HELLO.TXT" { return Err(Error::Missing); }
        if out.len() < 5 { return Err(Error::Buffer); }
        out[..5].copy_from_slice(b"PROBE"); Ok(5)
    }
}
pub fn boot_test<B: crate::block::Backend>(dev: &mut crate::block::Device<B>, catalog: &mut crate::files::Catalog, app: &mut [u8]) -> Option<usize> {
    use crate::serial;
    let mut fs = crate::fat16::Fat16::mount_at(dev,0).ok()?;
    let mut probe = Probe;
    let mut duplicate = Probe;
    let mut vfs = Vfs::new();
    vfs.mount("nvme", &mut fs).ok()?;
    vfs.mount("probe", &mut probe).ok()?;
    if vfs.mount("nvme", &mut duplicate) != Err(Error::Mount) { return None; }
    serial::line("VFS_MOUNT_SELF_TEST_OK");
    if vfs.read("/nvme/hello.txt", app) != Ok(700) || !app[..700].iter().enumerate().all(|(i,&b)| b == ((i*17+31)&255) as u8) { return None; }
    if vfs.read("/probe/HELLO.TXT", app) != Ok(5) || &app[..5] != b"PROBE" { return None; }
    let entry = vfs.root_entry("probe", 0).ok()??;
    if entry.name().ok()? != "HELLO.TXT" || entry.size != 5 || vfs.root_entry("probe", 1).ok()?.is_some() { return None; }
    serial::line("VFS_ROUTING_SELF_TEST_OK");
    let mut guard = [0xa5; 16];
    for path in ["nvme/HELLO.TXT", "/nvme/../HELLO.TXT", "/nvme/.", "/nvme//HELLO.TXT", "/nvme/", "/nvme/A:B", "/nvme/A\\B"] {
        if vfs.read(path, &mut guard) != Err(Error::Path) { return None; }
    }
    if vfs.read("/missing/HELLO.TXT", &mut guard) != Err(Error::Mount)
        || vfs.read("/nvme/MISSING.TXT", &mut guard) != Err(Error::Missing)
        || vfs.read("/nvme/HELLO.TXT", &mut guard) != Err(Error::Buffer)
        || guard != [0xa5; 16] { return None; }
    serial::line("VFS_PATH_SELF_TEST_OK");
    serial::line("VFS_ERRORS_SELF_TEST_OK");
    let n = load_catalog_app(&mut vfs, catalog, app)?;
    serial::line("VFS_CATALOG_SELF_TEST_OK");
    serial::line("VFS_EXEC_READ_SELF_TEST_OK");
    serial::line("VFS_SELF_TEST_OK");
    Some(n)
}

// Required boot data, not a synthetic workload. The fixture is read-only here.
pub fn load_catalog_app(vfs: &mut Vfs<'_>, catalog: &mut crate::files::Catalog, app: &mut [u8]) -> Option<usize> {
    if !crate::files::snapshot(vfs, "nvme", catalog, app) { return None; }
    let n = vfs.read("/nvme/DISKAPP.ELF", app).ok()?;
    if n != 4784 || app.get(..4)? != b"\x7fELF" { return None; }
    Some(n)
}

// Read-only boot application volume; linked files, not raw process payloads.
struct BootApps;

// Independently assembled lifecycle fixtures, admitted by the normal ELF parser.
const WAIT_CODE:[u8;86]=[
    0xb8,0x27,0x00,0x00,0x00,0xcd,0x80,0x48,0x89,0xc3,0x48,0x89,0xda,0xb8,0x3d,0x00,0x00,0x00,0xcd,0x80,
    0x48,0x83,0xf8,0xea,0x75,0x3a,0xba,0xe7,0x03,0x00,0x00,0xb8,0x3d,0x00,0x00,0x00,0xcd,0x80,0x48,0x83,
    0xf8,0xfd,0x75,0x28,0xb8,0x18,0x00,0x00,0x00,0xcd,0x80,0x48,0x85,0xc0,0x75,0x1c,0x48,0x8d,0x53,0xff,
    0xb8,0x3d,0x00,0x00,0x00,0xcd,0x80,0x48,0x85,0xc0,0x75,0x0c,0xba,0x4d,0x00,0x00,0x00,0xb8,0x3c,0x00,
    0x00,0x00,0xcd,0x80,0x0f,0x0b,
];
const FAULT_CODE:[u8;2]=[0x0f,0x0b];
const fn lifecycle_elf<const N:usize>(code:&[u8])->[u8;N] {
    assert!(N==4096+code.len());
    let mut raw=[0u8;N];
    let mut i=0;
    while i<120 {raw[i]=crate::elf::HELLO[i];i+=1;}
    let entry=crate::elf::BASE.to_le_bytes();
    let size=(code.len() as u64).to_le_bytes();
    i=0;
    while i<8 {
        raw[24+i]=entry[i];raw[40+i]=0;
        raw[96+i]=size[i];raw[104+i]=size[i];i+=1;
    }
    i=58;
    while i<64 {raw[i]=0;i+=1;}
    i=0;
    while i<code.len() {raw[4096+i]=code[i];i+=1;}
    raw
}
static WAIT_ELF:[u8;4182]=lifecycle_elf(&WAIT_CODE);
static FAULT_ELF:[u8;4098]=lifecycle_elf(&FAULT_CODE);
const BOOT_APPS: [(&str, &[u8]); 5] = [
    ("wait.elf", &WAIT_ELF),
    ("fault.elf", &FAULT_ELF),
    ("hello.elf", crate::elf::HELLO),
    ("a.elf", include_bytes!("../apps/worker_a.elf")),
    ("b.elf", include_bytes!("../apps/worker_b.elf")),
];
impl Filesystem for BootApps {
    fn root_entry(&mut self, index: usize) -> Result<Option<DirEntry>, Error> {
        let Some((name, raw)) = BOOT_APPS.get(index) else { return Ok(None); };
        let mut bytes = [0; 64]; bytes[..name.len()].copy_from_slice(name.as_bytes());
        Ok(Some(DirEntry { name: bytes, len: name.len(), size: raw.len() as u64 }))
    }
    fn read_file(&mut self, name: &str, out: &mut [u8]) -> Result<usize, Error> {
        let (_, raw) = BOOT_APPS.iter().find(|(n, _)| *n == name).ok_or(Error::Missing)?;
        let dst = out.get_mut(..raw.len()).ok_or(Error::Buffer)?;
        dst.copy_from_slice(raw); Ok(raw.len())
    }
}
pub fn read_boot_app(path: &str, out: &mut [u8]) -> Result<usize, Error> {
    let mut fs = BootApps;
    let mut vfs = Vfs::new(); vfs.mount("apps", &mut fs)?; vfs.read(path, out)
}
