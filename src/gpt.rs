//! Read-only GPT 1.0, 512-byte sectors, bounded 128-byte entries.
use crate::{block::{Backend, Device, Error as BlockError, Geometry}, serial};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error { Io, Format, Crc, Range, Overlap, Full, Mismatch }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header { first:u64,last:u64,table:u64,count:u32,crc:u32,guid:[u8;16] }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition { first:u64,last:u64,kind:[u8;16],id:[u8;16] }
const EMPTY:Partition=Partition{first:0,last:0,kind:[0;16],id:[0;16]};
const BASIC:[u8;16]=[0xa2,0xa0,0xd0,0xeb,0xe5,0xb9,0x33,0x44,0x87,0xc0,0x68,0xb6,0xb7,0x26,0x99,0xc7];
const LINUX_DATA:[u8;16]=[0xaf,0x3d,0xc6,0x0f,0x83,0x84,0x72,0x47,0x8e,0x79,0x3d,0x69,0xd8,0x47,0x7d,0xe4];
const EXPECTED:[(u64,u64,[u8;16]);5]=[(128,8127,BASIC),(8192,78191,BASIC),(78208,110975,BASIC),(111104,143871,BASIC),(143872,145919,LINUX_DATA)];
fn fixture_layout(t:&Table)->bool {
    t.len==EXPECTED.len() && t.parts[..t.len].iter().zip(EXPECTED).all(|(p,(first,last,kind))|p.kind==kind && p.first==first && p.last==last)
}
fn u32at(b:&[u8],i:usize)->u32 {u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn u64at(b:&[u8],i:usize)->u64 {u64::from_le_bytes(b[i..i+8].try_into().unwrap())}
fn crc_update(mut state:u32,b:&[u8])->u32 {
    for &v in b {state^=u32::from(v);for _ in 0..8 {state=(state>>1)^(0xedb8_8320 & 0u32.wrapping_sub(state&1));}}
    state
}
pub(crate) fn crc32(b:&[u8])->u32 {!crc_update(u32::MAX,b)}
fn header(mut b:[u8;512],here:u64,blocks:u64)->Result<Header,Error>{
    if blocks<68 || (here!=1 && here!=blocks-1) || &b[..8]!=b"EFI PART" || u32at(&b,8)!=0x0001_0000 || u32at(&b,12)!=92 || u32at(&b,20)!=0 {return Err(Error::Format);}
    let expected=u32at(&b,16);b[16..20].fill(0);
    if crc32(&b[..92])!=expected{return Err(Error::Crc);}
    let other=if here==1 {blocks-1}else{1};
    if u64at(&b,24)!=here || u64at(&b,32)!=other{return Err(Error::Range);}
    let first=u64at(&b,40);let last=u64at(&b,48);let table=u64at(&b,72);let count=u32at(&b,80);
    if first<34 || first>last || last>=blocks-1 || count!=128 || u32at(&b,84)!=128{return Err(Error::Format);}
    let end=table.checked_add(u64::from(count)/4).ok_or(Error::Range)?;
    if here==1 {if table<2 || end>first{return Err(Error::Range);}}
    else if table<=last || end>here{return Err(Error::Range);}
    let guid:[u8;16]=b[56..72].try_into().unwrap();if guid==[0;16]{return Err(Error::Format);}
    Ok(Header{first,last,table,count,crc:u32at(&b,88),guid})
}
fn protective(b:&[u8;512],blocks:u64)->bool {
    blocks>1 && b[510..]==[0x55,0xaa] && b[446]==0 && b[450]==0xee && u32at(b,454)==1
        && u32at(b,458)==(blocks-1).min(u64::from(u32::MAX)) as u32 && b[462..510].iter().all(|&x|x==0)
}
#[derive(Debug,PartialEq,Eq)]
struct Table { parts:[Partition;16], len:usize }
impl Table {
    fn new()->Self{Self{parts:[EMPTY;16],len:0}}
    fn add(&mut self,p:Partition,h:&Header)->Result<(),Error>{
        if p.first<h.first || p.last>h.last || p.first>p.last || p.id==[0;16]{return Err(Error::Range);}
        if self.parts[..self.len].iter().any(|q|q.id==p.id || (q.first<=p.last && p.first<=q.last)){return Err(Error::Overlap);}
        if self.len==self.parts.len(){return Err(Error::Full);}
        self.parts[self.len]=p;self.len+=1;Ok(())
    }
}
fn sector<B:Backend>(dev:&mut Device<B>,lba:u64)->Result<[u8;512],Error>{let mut b=[0;512];dev.read_blocks(lba,1,&mut b).map_err(|_|Error::Io)?;Ok(b)}
fn entries<B:Backend>(dev:&mut Device<B>,h:&Header)->Result<Table,Error>{
    let mut t=Table::new();let mut crc=u32::MAX;
    for i in 0..u64::from(h.count)/4 {
        let b=sector(dev,h.table+i)?;crc=crc_update(crc,&b);
        for e in b.chunks_exact(128){
            let kind:[u8;16]=e[..16].try_into().unwrap();if kind==[0;16]{continue;}
            t.add(Partition{kind,id:e[16..32].try_into().unwrap(),first:u64at(e,32),last:u64at(e,40)},h)?;
        }
    }
    if !crc != h.crc{return Err(Error::Crc);}Ok(t)
}
fn discover<B:Backend>(dev:&mut Device<B>)->Result<Table,Error>{
    let g=dev.geometry();if g.block_bytes!=512 || g.blocks<68{return Err(Error::Format);}
    if !protective(&sector(dev,0)?,g.blocks){return Err(Error::Format);}
    serial::line("GPT_PMBR_SELF_TEST_OK");
    let primary=header(sector(dev,1)?,1,g.blocks)?;
    let backup=header(sector(dev,g.blocks-1)?,g.blocks-1,g.blocks)?;
    serial::line("GPT_HEADER_CRC_SELF_TEST_OK");
    if (primary.first,primary.last,primary.count,primary.crc,primary.guid)!=(backup.first,backup.last,backup.count,backup.crc,backup.guid){return Err(Error::Mismatch);}
    let t=entries(dev,&primary)?;if t!=entries(dev,&backup)?{return Err(Error::Mismatch);}
    serial::line("GPT_ARRAY_CRC_SELF_TEST_OK");serial::line("GPT_BACKUP_SELF_TEST_OK");
    Ok(t)
}
// Borrow the underlying disk exclusively; requests cannot escape the partition.
pub struct Volume<'a,B>{ disk:&'a mut Device<B>, part:Partition }
impl<B:Backend> Backend for Volume<'_,B>{
    fn geometry(&self)->Geometry{let mut g=self.disk.geometry();g.blocks=self.part.last-self.part.first+1;g}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut [u8])->Result<(),BlockError>{
        let blocks=self.geometry().blocks;
        if count==0 || lba>=blocks || u64::from(count)>blocks-lba{return Err(BlockError::Range);}
        self.disk.read_blocks(self.part.first.checked_add(lba).ok_or(BlockError::Range)?,count,dst)
    }
}
pub fn volume<B:Backend>(disk:&mut Device<B>,part:Partition)->Result<Device<Volume<'_,B>>,BlockError>{
    if part.first>part.last || part.last>=disk.geometry().blocks{return Err(BlockError::Range);}
    Device::new(Volume{disk,part})
}
// QEMU fixture checks; actual mounts are bounded by discovered GPT entries.
pub fn self_test<B:Backend>(disk:&mut Device<B>)->Option<Partition>{
    if crc32(b"123456789")!=0xcbf4_3926{return None;}
    let t=discover(disk).ok()?;if !fixture_layout(&t){return None;}
    let a=t.parts[0];let b=t.parts[1];let c=t.parts[2];let d=t.parts[3];
    if a.kind!=BASIC || b.kind!=BASIC || c.kind!=BASIC || d.kind!=BASIC || (a.first,a.last,b.first,b.last,c.first,c.last,d.first,d.last)!=(128,8127,8192,78191,78208,110975,111104,143871){return None;}
    serial::line("GPT PARTITIONS: 5");serial::line("GPT_PARTITION_SELF_TEST_OK");
    // Reject a damaged on-disk header copy in memory and malformed ranges/overlap.
    let blocks=disk.geometry().blocks;let raw=sector(disk,1).ok()?;let h=header(raw,1,blocks).ok()?;
    let mut bad=raw;bad[56]^=1;if header(bad,1,blocks)!=Err(Error::Crc){return None;}
    let mut test=Table::new();test.add(a,&h).ok()?;
    let mut overlap=b;overlap.first=a.last;
    if test.add(overlap,&h)!=Err(Error::Overlap){return None;}
    let mut outside=b;outside.last=h.last+1;if test.add(outside,&h)!=Err(Error::Range){return None;}
    serial::line("GPT_REJECTION_SELF_TEST_OK");
    {
        let mut dev=volume(disk,a).ok()?;let mut guard=[0xa5;512];
        if dev.read_blocks(8000,1,&mut guard)!=Err(BlockError::Range) || guard!=[0xa5;512] || dev.capacity()!=Ok(8000*512){return None;}
        let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0).ok()?;
        let mut vfs=crate::vfs::Vfs::new();vfs.mount("gpt16",&mut fs).ok()?;let mut out=[0;700];
        if vfs.read("/gpt16/HELLO.TXT",&mut out)!=Ok(700) || !out.iter().enumerate().all(|(i,&x)|x==((i*17+31)&255) as u8){return None;}
    }
    serial::line("GPT_VOLUME_BOUNDS_SELF_TEST_OK");
    {
        let mut dev=volume(disk,b).ok()?;let mut fs=crate::fat32::Fat32::mount(&mut dev,0).ok()?;
        let mut vfs=crate::vfs::Vfs::new();vfs.mount("gpt32",&mut fs).ok()?;let mut out=[0;900];
        if vfs.read("/gpt32/HELLO.TXT",&mut out)!=Ok(900) || !out.iter().enumerate().all(|(i,&x)|x==((i*29+7)&255) as u8){return None;}
    }
    serial::line("GPT_VFS_SELF_TEST_OK");serial::line("GPT_SELF_TEST_OK");
    {let mut dev=volume(disk,c).ok()?; if crate::ntfs::self_test(&mut dev).is_none(){serial::line("NTFS_SELF_TEST_FAILED");return None;}}
    {let mut dev=volume(disk,d).ok()?; if crate::exfat::self_test(&mut dev).is_none(){serial::line("EXFAT_SELF_TEST_FAILED");return None;}}
    Some(a)
}

// Revalidate both GPT copies on each runtime request, then select the fixture slot.
pub fn runtime_partition<B:Backend>(disk:&mut Device<B>,index:usize)->Option<Partition>{
    let t=discover(disk).ok()?;
    if index>=t.len || !fixture_layout(&t){return None;}
    Some(t.parts[index])
}

// The only writable fixture sector lies in the gap between the first two volumes.
// Revalidate both GPT copies and all five partition ranges before each write session.
pub fn scratch_allowed<B:Backend>(disk:&mut Device<B>)->bool {
    let Ok(t)=discover(disk) else {return false;};
    fixture_layout(&t)
}
