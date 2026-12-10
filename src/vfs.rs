//! Bounded, read-only virtual filesystem; independent of the on-disk format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { Io, Format, Missing, Buffer, Chain, Path, Mount, Full, Handle, ReadOnly, Unsupported }
#[derive(Clone, Copy)]
pub struct DirEntry { pub name: [u8; 64], pub len: usize, pub size: u64 }
impl DirEntry {
    pub fn name(&self) -> Result<&str, Error> {
        core::str::from_utf8(self.name.get(..self.len).ok_or(Error::Format)?).map_err(|_| Error::Format)
    }
}
// Stable typed metadata record for the bounded ext2 workspace ABI.
// Encoding is explicit: no padding, kernel pointers or uninitialized bytes.
pub(crate) const ENTRY_METADATA_BYTES:usize=80;
pub(crate) struct EntryMetadata{size:u64,kind:u8,len:u8,name:[u8;64]}
impl EntryMetadata{
    pub(crate) fn new(name:&[u8],size:u64,mode:u16)->Result<Self,Error>{
        if name.len()>64{return Err(Error::Buffer);}
        let kind=match mode{0x8000=>1,0x4000=>2,_=>return Err(Error::Unsupported)};
        let mut bytes=[0u8;64];bytes[..name.len()].copy_from_slice(name);
        Ok(Self{size,kind,len:name.len() as u8,name:bytes})
    }
    pub(crate) fn encode(&self)->[u8;ENTRY_METADATA_BYTES]{
        let mut raw=[0u8;ENTRY_METADATA_BYTES];
        raw[..8].copy_from_slice(&self.size.to_le_bytes());
        raw[8]=self.kind;raw[9]=self.len;raw[16..].copy_from_slice(&self.name);
        raw
    }
}
// Relative paths are resolved inside a single admitted mutation transaction.
// This is not permission to write through a read-only VFS mount.
#[derive(Clone,Copy)]
pub(crate) enum Mutation<'a> {
    Mkdir(&'a str),
    Create(&'a str,&'a [u8]),
    Write(&'a str,u64,&'a [u8]),
    Copy(&'a str,&'a str),
    Rename(&'a str,&'a str),
    RemoveFile(&'a str),
    RemoveDir(&'a str),
}
// Versioned bounded userspace mutation batch (syscall 0x5b02, operation 17).
// No borrowed user address reaches this parser: it sees a kernel-owned copy.
pub(crate) const BATCH_BYTES:usize=2048;
pub(crate) const BATCH_OPS:usize=16;
pub(crate) struct MutationBatch<'a>{ops:[Option<Mutation<'a>>;BATCH_OPS],len:usize}
impl<'a> MutationBatch<'a>{
    pub(crate) fn parse(raw:&'a [u8])->Result<Self,Error>{
        if raw.len()<4 || raw.len()>BATCH_BYTES || raw[2..4]!=[0;2]{return Err(Error::Path);}
        let len=u16::from_le_bytes([raw[0],raw[1]]) as usize;
        if !(1..=BATCH_OPS).contains(&len){return Err(Error::Path);}
        let mut batch=Self{ops:[None;BATCH_OPS],len};let mut at=4;
        for slot in &mut batch.ops[..len]{
            let h=raw.get(at..at+16).ok_or(Error::Path)?;at+=16;
            let (op,src,dst)=(h[0],h[1] as usize,h[2] as usize);
            let data=u16::from_le_bytes([h[4],h[5]]) as usize;
            let offset=u64::from_le_bytes(h[8..16].try_into().unwrap());
            if h[3]!=0 || h[6..8]!=[0;2] || !(1..=64).contains(&src) || dst>64 || data>512{return Err(Error::Path);}
            let body=raw.get(at..at+src+dst+data).ok_or(Error::Path)?;at+=body.len();
            let a=core::str::from_utf8(&body[..src]).map_err(|_|Error::Path)?;
            let b=core::str::from_utf8(&body[src..src+dst]).map_err(|_|Error::Path)?;
            let bytes=&body[src+dst..];
            if !valid_relative(a) || (dst!=0 && !valid_relative(b)) || (op!=3 && offset!=0){return Err(Error::Path);}
            *slot=Some(match op{
                1 if dst==0 && data==0=>Mutation::Mkdir(a),
                2 if dst==0=>Mutation::Create(a,bytes),
                3 if dst==0 && data!=0 && offset.checked_add(data as u64).is_some()=>Mutation::Write(a,offset,bytes),
                4 if dst!=0 && data==0 && a!=b=>Mutation::Copy(a,b),
                5 if dst!=0 && data==0 && a!=b=>Mutation::Rename(a,b),
                6 if dst==0 && data==0=>Mutation::RemoveFile(a),
                7 if dst==0 && data==0=>Mutation::RemoveDir(a),
                _=>return Err(Error::Path),
            });
        }
        if at!=raw.len(){return Err(Error::Path);}Ok(batch)
    }
    pub(crate) fn len(&self)->usize{self.len}
    pub(crate) fn operations(&self)->impl Iterator<Item=Mutation<'a>>+'_ {self.ops[..self.len].iter().flatten().copied()}
}
// Separate GUI file capability, not a general shell or writable mount.
#[derive(Clone,Copy)]
pub(crate) enum DesktopFileCommand<'a>{Create(&'a str,&'a [u8]),Copy(&'a str,&'a str),Rename(&'a str,&'a str),Delete(&'a str),Open(&'a str),List(usize)}
pub(crate) fn desktop_file_name(name:&str)->bool{
    (6..=16).contains(&name.len()) && name.starts_with("user-") && name.as_bytes()[5..].iter().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||matches!(*b,b'-'|b'_'|b'.')) && valid_relative(name)
}
impl<'a> DesktopFileCommand<'a>{
    pub(crate) fn parse(raw:&'a [u8])->Result<Self,Error>{
        if raw.is_empty()||raw.len()>32||!raw.iter().all(|b|(32..=126).contains(b)){return Err(Error::Path);}
        let text=core::str::from_utf8(raw).map_err(|_|Error::Path)?;
        let mut words=text.splitn(3,' ');let op=words.next().ok_or(Error::Path)?;let a=words.next().ok_or(Error::Path)?;let b=words.next();
        if op=="l" && b.is_none() && !a.is_empty() && a.len()<=2 && a.bytes().all(|v|v.is_ascii_digit()){
            return Ok(Self::List(a.parse::<usize>().map_err(|_|Error::Path)?));
        }
        if !desktop_file_name(a){return Err(Error::Path);}
        match (op,b){
            ("c",None)=>Ok(Self::Create(a,b"")),
            ("c",Some(data))=>Ok(Self::Create(a,data.as_bytes())),
            ("p",Some(dst)) if desktop_file_name(dst)&&a!=dst=>Ok(Self::Copy(a,dst)),
            ("r",Some(dst)) if desktop_file_name(dst)&&a!=dst=>Ok(Self::Rename(a,dst)),
            ("d",None)=>Ok(Self::Delete(a)),("o",None)=>Ok(Self::Open(a)),_=>Err(Error::Path),
        }
    }
}
pub trait Filesystem {
    fn nested_paths(&self)->bool{false}
    fn root_entry(&mut self, index: usize) -> Result<Option<DirEntry>, Error>;
    fn read_file(&mut self, name: &str, out: &mut [u8]) -> Result<usize, Error>;
    // Incremental API: a backend must explicitly implement metadata and
    // ranged reads; never silently load the whole file into a temporary buffer.
    fn stat_file(&mut self, _name:&str)->Result<u64,Error>{Err(Error::Unsupported)}
    fn read_range(&mut self,_name:&str,_offset:u64,_out:&mut [u8])->Result<usize,Error>{Err(Error::Unsupported)}
}
struct Mount<'a> { name: &'static str, fs: &'a mut dyn Filesystem }
const HANDLES:usize=4;
#[derive(Clone,Copy)]
struct OpenFile {id:u64,mount:usize,name:[u8;255],len:usize,size:u64,offset:u64}
pub struct Vfs<'a> { mounts: [Option<Mount<'a>>; 4], handles:[Option<OpenFile>;HANDLES],next_id:u64 }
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
// Keep legacy mounts flat; the user API explicitly opts ext2 into nested paths.
pub(crate) fn split_user(path:&str)->Result<(&str,&str),Error>{
    if path.starts_with("/ext2/"){split_internal(path)}else{split(path)}
}
// Only explicitly opted-in mounts accept nested paths via the internal VFS API.
pub(crate) fn valid_relative(name:&str)->bool{
    name.len()<=255 && name.split('/').count()<=4 && name.split('/').all(valid_component)
}
fn split_internal(path:&str)->Result<(&str,&str),Error>{
    let (mount,name)=path.strip_prefix('/').and_then(|p|p.split_once('/')).ok_or(Error::Path)?;
    if !valid_mount(mount) || !valid_relative(name){return Err(Error::Path);}Ok((mount,name))
}
impl<'a> Vfs<'a> {
    pub fn new() -> Self { Self { mounts: [None, None, None, None],handles:[None;HANDLES],next_id:1 } }
    pub fn mount(&mut self, name: &'static str, fs: &'a mut dyn Filesystem) -> Result<(), Error> {
        if !valid_mount(name) || self.mounts.iter().flatten().any(|m| m.name == name) { return Err(Error::Mount); }
        let slot = self.mounts.iter_mut().find(|s| s.is_none()).ok_or(Error::Full)?;
        *slot = Some(Mount { name, fs }); Ok(())
    }
    fn mount_index(&self,name:&str)->Result<usize,Error>{
        self.mounts.iter().position(|m|m.as_ref().is_some_and(|m|m.name==name)).ok_or(Error::Mount)
    }
    pub fn stat(&mut self,path:&str)->Result<u64,Error>{
        let (mount,name)=split_internal(path)?;
        let index=self.mount_index(mount)?;
        if name.contains('/') && !self.mounts[index].as_ref().ok_or(Error::Mount)?.fs.nested_paths(){return Err(Error::Path);}
        self.mounts[index].as_mut().ok_or(Error::Mount)?.fs.stat_file(name)
    }
    // Handles are local to this mounted session; no raw pointers or user ABI.
    pub fn open(&mut self,path:&str,write:bool)->Result<u64,Error>{
        let (mount,name)=split_internal(path)?;
        let index=self.mount_index(mount)?;
        if name.contains('/') && !self.mounts[index].as_ref().ok_or(Error::Mount)?.fs.nested_paths(){return Err(Error::Path);}
        if write {return Err(Error::ReadOnly);}
        let slot=self.handles.iter().position(Option::is_none).ok_or(Error::Full)?;
        let size=self.mounts[index].as_mut().ok_or(Error::Mount)?.fs.stat_file(name)?;
        let id=self.next_id;
        self.next_id=id.checked_add(1).ok_or(Error::Full)?;
        let mut bytes=[0u8;255];bytes[..name.len()].copy_from_slice(name.as_bytes());
        self.handles[slot]=Some(OpenFile{id,mount:index,name:bytes,len:name.len(),size,offset:0});
        Ok(id)
    }
    fn handle_index(&self,id:u64)->Result<usize,Error>{
        self.handles.iter().position(|h|h.is_some_and(|h|h.id==id)).ok_or(Error::Handle)
    }
    pub fn position(&self,id:u64)->Result<u64,Error>{
        Ok(self.handles[self.handle_index(id)?].ok_or(Error::Handle)?.offset)
    }
    pub fn seek(&mut self,id:u64,offset:u64)->Result<u64,Error>{
        let slot=self.handle_index(id)?;
        self.handles[slot].as_mut().ok_or(Error::Handle)?.offset=offset;
        Ok(offset)
    }
    pub fn close(&mut self,id:u64)->Result<(),Error>{
        let slot=self.handle_index(id)?;
        self.handles[slot]=None;Ok(())
    }
    pub fn read_handle(&mut self,id:u64,out:&mut [u8])->Result<usize,Error>{
        let slot=self.handle_index(id)?;
        let h=self.handles[slot].ok_or(Error::Handle)?;
        let count=(h.size.saturating_sub(h.offset)).min(out.len() as u64) as usize;
        if count==0 {return Ok(0);}
        let name=core::str::from_utf8(&h.name[..h.len]).map_err(|_|Error::Format)?;
        let fs=&mut self.mounts[h.mount].as_mut().ok_or(Error::Mount)?.fs;
        let n=fs.read_range(name,h.offset,&mut out[..count])?;
        if n!=count {return Err(Error::Format);}
        self.handles[slot].as_mut().ok_or(Error::Handle)?.offset=h.offset.checked_add(n as u64).ok_or(Error::Format)?;
        Ok(n)
    }
    pub fn read(&mut self, path: &str, out: &mut [u8]) -> Result<usize, Error> {
        let (mount,name)=split_internal(path)?;
        let index=self.mount_index(mount)?;
        let fs=&mut self.mounts[index].as_mut().ok_or(Error::Mount)?.fs;
        if name.contains('/') && !fs.nested_paths(){return Err(Error::Path);}
        fs.read_file(name,out)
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
    for path in ["nvme/HELLO.TXT", "/nvme/../HELLO.TXT", "/nvme/.", "/nvme//HELLO.TXT", "/nvme/", "/nvme/A:B", "/nvme/A\\B", "/nvme/folder/HELLO.TXT"] {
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
pub(crate) const fn lifecycle_elf<const N:usize>(code:&[u8])->[u8;N] {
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
// Both are normal ELF envelopes exposed by the read-only boot application
// filesystem; permission to issue file syscalls is a separate task property.
static WORKSPACE_ELF:[u8;4096+3791]=lifecycle_elf(include_bytes!("../apps/file_mutation_workspace.bin"));
static WORKSPACE_READER_ELF:[u8;4096+661]=lifecycle_elf(include_bytes!("../apps/workspace_reader.bin"));
static IPC_SENDER_ELF:[u8;4096+975]=lifecycle_elf(include_bytes!("../apps/ipc_sender.bin"));
static IPC_RECEIVER_ELF:[u8;4096+376]=lifecycle_elf(include_bytes!("../apps/ipc_receiver.bin"));
static SHELL_ELF:[u8;4096+565]=lifecycle_elf(include_bytes!("../apps/shell.bin"));
static STDIO_PROBE_ELF:[u8;4096+966]=lifecycle_elf(include_bytes!("../apps/stdio_probe.bin"));
const BOOT_APPS: [(&str, &[u8]); 12] = [
    ("wait.elf", &WAIT_ELF),
    ("fault.elf", &FAULT_ELF),
    ("hello.elf", crate::elf::HELLO),
    ("a.elf", include_bytes!("../apps/worker_a.elf")),
    ("b.elf", include_bytes!("../apps/worker_b.elf")),
    ("workspace.elf", &WORKSPACE_ELF),
    ("workspace-reader.elf", &WORKSPACE_READER_ELF),
    ("native.elf", crate::elf::NATIVE),
    ("ipc-sender.elf", &IPC_SENDER_ELF),
    ("ipc-receiver.elf", &IPC_RECEIVER_ELF),
    ("shell.elf", &SHELL_ELF),
    ("stdio-probe.elf", &STDIO_PROBE_ELF),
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
