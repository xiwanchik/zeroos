//! Bounded, read-only FAT16 volume at an explicit byte offset. Root 8.3 files only.
use crate::{block::{Backend, Device}, serial, vfs::{DirEntry, Error, Filesystem}};
const SECTOR: usize = 512;
const BASE: u64 = 128 * 512;
fn u16at(b: &[u8], i: usize) -> u16 { u16::from_le_bytes([b[i], b[i+1]]) }
fn u32at(b: &[u8], i: usize) -> u32 { u32::from_le_bytes([b[i], b[i+1], b[i+2], b[i+3]]) }
#[derive(Clone, Copy)]
struct File { first: u16, size: usize }
pub struct Fat16<'a, B> { dev: &'a mut Device<B>, fat: u64, root: u64, entries: usize, data: u64, clusters: u32 }
impl<'a, B: Backend> Fat16<'a, B> {
    pub fn mount(dev: &'a mut Device<B>) -> Result<Self, Error> {
        Self::mount_at(dev, BASE)
    }
    pub fn mount_at(dev: &'a mut Device<B>, base:u64) -> Result<Self, Error> {
        let mut b = [0; SECTOR]; let mut scratch = [0; SECTOR];
        if dev.geometry().block_bytes != SECTOR { return Err(Error::Format); }
        dev.read_at(base, &mut b, &mut scratch).map_err(|_| Error::Io)?;
        let reserved = u16at(&b,14) as u32;
        let fats = b[16] as u32;
        let entries = u16at(&b,17) as usize;
        let total = u16at(&b,19) as u32;
        let fat_len = u16at(&b,22) as u32;
        // Deliberately limited profile: 512-byte sectors/clusters, FAT16 BPB, bounded root.
        if b[510..] != [0x55,0xaa] || u16at(&b,11) != 512 || b[13] != 1 || reserved == 0
            || fats != 2 || entries == 0 || entries > 512 || total == 0 || fat_len == 0
            || u32at(&b,32) != 0 { return Err(Error::Format); }
        let root_start = reserved + fats * fat_len;
        let data_start = root_start + ((entries * 32 + 511)/512) as u32;
        let clusters = total.checked_sub(data_start).ok_or(Error::Format)?;
        if !(4085..65525).contains(&clusters) || fat_len * 256 < clusters + 2
            || base.checked_add(u64::from(total)*512).ok_or(Error::Format)? > dev.capacity().map_err(|_| Error::Io)? { return Err(Error::Format); }
        Ok(Self { dev, fat: base+u64::from(reserved)*512, root: base+u64::from(root_start)*512,
            entries, data: base+u64::from(data_start)*512, clusters })
    }
    fn lookup(&mut self, name: &[u8;11]) -> Result<File, Error> {
        let mut b=[0;512]; let mut scratch=[0;512];
        for i in 0..self.entries {
            if i%16==0 { self.dev.read_at(self.root+(i/16*512) as u64,&mut b,&mut scratch).map_err(|_| Error::Io)?; }
            let e=&b[(i%16)*32..(i%16+1)*32];
            if e[0]==0 { break; }
            if e[0]==0xe5 || e[11]&0x18 !=0 || e[11]==0x0f { continue; }
            if &e[..11]==name {
                if u16at(e,20)!=0 { return Err(Error::Format); }
                return Ok(File{first:u16at(e,26),size:u32at(e,28) as usize});
            }
        }
        Err(Error::Missing)
    }
    fn valid_cluster(&self,c:u16)->bool { c>=2 && c<0xfff0 && u32::from(c)-2<self.clusters }
    // On error the caller must discard the output buffer. No allocation, no writes.
    fn read_file(&mut self,name:&[u8;11],out:&mut [u8])->Result<usize,Error> {
        let file=self.lookup(name)?;
        if out.len()<file.size { return Err(Error::Buffer); }
        if file.size==0 { return if file.first==0 {Ok(0)} else {Err(Error::Chain)}; }
        if file.size as u64 > u64::from(self.clusters)*512 { return Err(Error::Chain); }
        let mut c=file.first; let mut pos=0; let mut scratch=[0;512];
        while pos<file.size {
            if !self.valid_cluster(c) { return Err(Error::Chain); }
            let n=(file.size-pos).min(512);
            self.dev.read_at(self.data+u64::from(c-2)*512,&mut out[pos..pos+n],&mut scratch).map_err(|_|Error::Io)?;
            pos+=n;
            let mut entry=[0;2];
            self.dev.read_at(self.fat+u64::from(c)*2,&mut entry,&mut scratch).map_err(|_|Error::Io)?;
            c=u16at(&entry,0);
        }
        // An early EOC, a cycle, or a chain longer than file size is rejected.
        if c<0xfff8 { return Err(Error::Chain); }
        Ok(pos)
    }
}
pub fn self_test<B: Backend>(dev:&mut Device<B>)->bool {
    let Ok(mut fs)=Fat16::mount(dev) else {return false;};
    serial::line("FAT16_MOUNT_SELF_TEST_OK");
    let mut out=[0xa5;1024];
    if fs.lookup(b"HELLO   TXT").map(|f| f.size)!=Ok(700) || fs.lookup(b"MISSING TXT").err()!=Some(Error::Missing) {return false;}
    serial::line("FAT16_LOOKUP_SELF_TEST_OK");
    if fs.read_file(b"HELLO   TXT",&mut out[..699])!=Err(Error::Buffer) {return false;}
    if fs.read_file(b"HELLO   TXT",&mut out)!=Ok(700) || !out[..700].iter().enumerate().all(|(i,&b)|b==((i*17+31)&255) as u8)
        || out[700..].iter().any(|&b|b!=0xa5) {return false;}
    serial::line("FAT16_FRAGMENTED_READ_SELF_TEST_OK");
    if fs.read_file(b"EMPTY   TXT",&mut [])!=Ok(0) || fs.read_file(b"BAD     BIN",&mut out)!=Err(Error::Chain) {return false;}
    serial::line("FAT16_BOUNDS_CHAIN_SELF_TEST_OK");
    serial::line("FAT16 FILE BYTES: 700");
    serial::line("FAT16_SELF_TEST_OK"); true
}

// Restricted short-name conversion for the FAT16 driver and legacy GUI adapter.
pub fn short_name(name: &str) -> Result<[u8; 11], Error> {
    let (stem, ext) = name.split_once('.').unwrap_or((name, ""));
    if stem.is_empty() || stem.len() > 8 || ext.len() > 3 || (name.contains('.') && ext.is_empty()) { return Err(Error::Path); }
    let mut out = [b' '; 11];
    for (part, off) in [(stem, 0), (ext, 8)] {
        for (i,b) in part.bytes().enumerate() {
            if !b.is_ascii_alphanumeric() && b != b'_' && b != b'-' { return Err(Error::Path); }
            out[off+i] = b.to_ascii_uppercase();
        }
    }
    Ok(out)
}
impl<B: Backend> Filesystem for Fat16<'_, B> {
    fn root_entry(&mut self, index: usize) -> Result<Option<DirEntry>, Error> {
        let mut b=[0u8;512]; let mut scratch=[0u8;512]; let mut found=0;
        for i in 0..self.entries {
            if i%16==0 { self.dev.read_at(self.root+(i/16*512) as u64,&mut b,&mut scratch).map_err(|_| Error::Io)?; }
            let e=&b[(i%16)*32..(i%16+1)*32];
            if e[0]==0 {break;}
            if e[0]==0xe5 || e[11]&0x18!=0 || e[11]==0x0f {continue;}
            if found!=index {found+=1;continue;}
            let mut name=[0u8;64];let mut len=0;
            for &c in &e[..8] {if c==b' ' {break;}name[len]=c;len+=1;}
            if e[8]!=b' ' {name[len]=b'.';len+=1;for &c in &e[8..11] {if c==b' ' {break;}name[len]=c;len+=1;}}
            let entry=DirEntry{name,len,size:u64::from(u32at(e,28))};
            // Reject unsupported on-disk names instead of silently rewriting them.
            if short_name(entry.name()?)?.as_slice() != &e[..11] {return Err(Error::Format);}
            return Ok(Some(entry));
        }
        Ok(None)
    }
    fn read_file(&mut self, path: &str, out: &mut [u8]) -> Result<usize, Error> {
        Fat16::read_file(self, &short_name(path)?, out)
    }
    fn stat_file(&mut self,name:&str)->Result<u64,Error>{
        Ok(self.lookup(&short_name(name)?)?.size as u64)
    }
    // Validate the entire bounded FAT chain, but fetch data only where the
    // requested byte range intersects a cluster. No full-file allocation.
    // On failure output may be partial, and the handle offset is unchanged.
    fn read_range(&mut self,name:&str,offset:u64,out:&mut [u8])->Result<usize,Error>{
        let f=self.lookup(&short_name(name)?)?;
        let size=f.size as u64;
        if size==0 {return if f.first==0 {Ok(0)} else {Err(Error::Chain)};}
        if size>u64::from(self.clusters)*512 {return Err(Error::Chain);}
        let count=size.saturating_sub(offset).min(out.len() as u64);
        if count==0 {return Ok(0);}
        let end=offset+count;
        let mut pos=0u64;let mut c=f.first;let mut scratch=[0u8;512];
        while pos<size {
            if !self.valid_cluster(c) {return Err(Error::Chain);}
            let next_pos=(pos+512).min(size);
            let start=pos.max(offset);let stop=next_pos.min(end);
            if start<stop {
                self.dev.read_at(self.data+u64::from(c-2)*512+start-pos,
                    &mut out[(start-offset) as usize..(stop-offset) as usize],&mut scratch).map_err(|_|Error::Io)?;
            }
            let mut entry=[0u8;2];
            self.dev.read_at(self.fat+u64::from(c)*2,&mut entry,&mut scratch).map_err(|_|Error::Io)?;
            c=u16at(&entry,0);pos=next_pos;
        }
        if c<0xfff8 {return Err(Error::Chain);}
        Ok(count as usize)
    }
}

/// Validate the preallocated SAVE.TXT record on the exact disposable fixture.
/// Read both FAT copies, reject cross-links and any unexpected root records.
/// Returns the absolute LBA only after checking the on-disk mapping.
pub fn note_target<B:Backend>(disk:&mut Device<B>)->Result<u64,Error>{ fixture_write_target(disk,100) }
pub fn settings_target<B:Backend>(disk:&mut Device<B>)->Result<u64,Error>{ fixture_write_target(disk,101) }
fn fixture_write_target<B:Backend>(disk:&mut Device<B>,target:u64)->Result<u64,Error>{
    let fs=Fat16::mount_at(disk,BASE)?;
    if fs.fat!=129*512 || fs.root!=193*512 || fs.data!=195*512 || fs.entries!=32 || fs.clusters!=7933 {return Err(Error::Format);}
    let mut root=[0u8;1024];let mut scratch=[0u8;512];
    fs.dev.read_at(fs.root,&mut root,&mut scratch).map_err(|_|Error::Io)?;
    for (i,(name,cluster,size)) in [(b"HELLO   TXT",2u16,700u32),(b"EMPTY   TXT",0,0),(b"BAD     BIN",6,512),(b"DISKAPP ELF",10,4784),(b"SAVE    TXT",100,64),(b"CONFIG  TXT",101,64)].iter().enumerate(){
        let e=&root[i*32..(i+1)*32];
        if &e[..11]!=name.as_slice() || e[11]!=0x20 || u16at(e,20)!=0 || u16at(e,26)!=*cluster || u32at(e,28)!=*size{return Err(Error::Format);}
    }
    if root[192..].iter().any(|&v|v!=0){return Err(Error::Format);}
    let mut a=[0u8;1024];let mut b=[0u8;1024];
    for i in 0..16u64 {
        fs.dev.read_blocks(129+i*2,2,&mut a).map_err(|_|Error::Io)?;
        fs.dev.read_blocks(161+i*2,2,&mut b).map_err(|_|Error::Io)?;
        if a!=b{return Err(Error::Format);}
        for j in 0..512usize {
            let cluster=i*512+j as u64;let next=u16at(&a,j*2);
            if ((cluster==100 || cluster==101) && next<0xfff8) || next==100 || next==101{return Err(Error::Chain);}
        }
    }
    let lba=fs.data/512+target-2;
    if (target!=100 && target!=101) || lba!=target+193{return Err(Error::Format);} Ok(lba)
}
