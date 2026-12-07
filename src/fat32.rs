//! Read-only FAT32 root short-name files, bounded directory traversal.
use crate::{block::{Backend, Device}, fat16::short_name, serial, vfs::{DirEntry, Error, Filesystem, Vfs}};
const BASE: u64 = 8192 * 512;
const MASK: u32 = 0x0fff_ffff;
const EOC: u32 = 0x0fff_fff8;
fn u16at(b: &[u8], i: usize) -> u16 { u16::from_le_bytes([b[i],b[i+1]]) }
fn u32at(b: &[u8], i: usize) -> u32 { u32::from_le_bytes([b[i],b[i+1],b[i+2],b[i+3]]) }
pub struct Fat32<'a,B> { dev: &'a mut Device<B>, fat: u64, data: u64, root: u32, clusters: u32, spc: u32 }
impl<'a,B:Backend> Fat32<'a,B> {
    pub fn mount(dev: &'a mut Device<B>, base: u64) -> Result<Self,Error> {
        let mut b=[0;512]; let mut scratch=[0;512];
        if dev.geometry().block_bytes!=512 || base%512!=0 {return Err(Error::Format);}
        dev.read_at(base,&mut b,&mut scratch).map_err(|_|Error::Io)?;
        let reserved=u64::from(u16at(&b,14)); let fats=u64::from(b[16]);
        let spc=u32::from(b[13]); let total=u64::from(u32at(&b,32)); let fat_len=u64::from(u32at(&b,36));
        let flags=u16at(&b,40); let root=u32at(&b,44);
        if b[510..]!=[0x55,0xaa] || u16at(&b,11)!=512 || !spc.is_power_of_two() || spc>64
            || reserved==0 || !(1..=2).contains(&fats) || u16at(&b,17)!=0 || u16at(&b,19)!=0
            || u16at(&b,22)!=0 || fat_len==0 || u16at(&b,42)!=0 || flags&0xff70!=0 {return Err(Error::Format);}
        let active=if flags&0x80!=0 {u64::from(flags&15)} else {0};
        if active>=fats {return Err(Error::Format);}
        let data_start=reserved+fats*fat_len;
        let clusters=total.checked_sub(data_start).ok_or(Error::Format)?/u64::from(spc);
        let end=base.checked_add(total*512).ok_or(Error::Format)?;
        if !(65525..=0x0fff_ffee).contains(&clusters) || fat_len*128<clusters+2
            || root<2 || u64::from(root)-2>=clusters || end>dev.capacity().map_err(|_|Error::Io)? {return Err(Error::Format);}
        Ok(Self{dev,fat:base+(reserved+active*fat_len)*512,data:base+data_start*512,root,clusters:clusters as u32,spc})
    }
    fn valid(&self,c:u32)->bool {c>=2 && c<0x0fff_fff0 && c-2<self.clusters}
    fn cluster_offset(&self,c:u32)->Result<u64,Error>{
        if !self.valid(c){return Err(Error::Chain);}
        Ok(self.data+u64::from(c-2)*u64::from(self.spc)*512)
    }
    fn next(&mut self,c:u32)->Result<u32,Error>{
        if !self.valid(c){return Err(Error::Chain);}
        let mut b=[0;4]; let mut scratch=[0;512];
        self.dev.read_at(self.fat+u64::from(c)*4,&mut b,&mut scratch).map_err(|_|Error::Io)?;
        Ok(u32at(&b,0)&MASK)
    }
    fn find(&mut self,mut select:impl FnMut(&[u8])->bool)->Result<Option<[u8;32]>,Error>{
        let mut c=self.root; let mut seen=[0u32;128]; let mut b=[0;512]; let mut scratch=[0;512];
        for step in 0..seen.len(){
            if seen[..step].contains(&c){return Err(Error::Chain);} seen[step]=c;
            let offset=self.cluster_offset(c)?;
            for sector in 0..self.spc{
                self.dev.read_at(offset+u64::from(sector)*512,&mut b,&mut scratch).map_err(|_|Error::Io)?;
                for e in b.chunks_exact(32){
                    if e[0]==0{return Ok(None);}
                    if e[0]==0xe5 || e[11]&0x18!=0 || e[11]==0x0f{continue;}
                    if select(e){let mut raw=[0;32];raw.copy_from_slice(e);return Ok(Some(raw));}
                }
            }
            c=self.next(c)?; if c>=EOC{return Ok(None);}
        }
        Err(Error::Chain)
    }
}
impl<B:Backend> Filesystem for Fat32<'_,B>{
    fn root_entry(&mut self,index:usize)->Result<Option<DirEntry>,Error>{
        let mut n=0; let Some(e)=self.find(|_|{let yes=n==index;n+=1;yes})? else{return Ok(None);};
        let mut name=[0u8;64];let mut len=0;
        for &c in &e[..8]{if c==b' '{break;}name[len]=c;len+=1;}
        if e[8]!=b' '{name[len]=b'.';len+=1;for &c in &e[8..11]{if c==b' '{break;}name[len]=c;len+=1;}}
        let entry=DirEntry{name,len,size:u64::from(u32at(&e,28))};
        if short_name(entry.name()?)?.as_slice()!=&e[..11]{return Err(Error::Format);}
        Ok(Some(entry))
    }
    fn read_file(&mut self,name:&str,out:&mut [u8])->Result<usize,Error>{
        let name=short_name(name)?;let e=self.find(|e|e[..11]==name[..])?.ok_or(Error::Missing)?;
        let size=u32at(&e,28) as usize;let mut c=(u32::from(u16at(&e,20))<<16)|u32::from(u16at(&e,26));
        if out.len()<size{return Err(Error::Buffer);}
        if size==0{return if c==0{Ok(0)}else{Err(Error::Chain)};}
        let cluster_bytes=self.spc as usize*512;
        if size as u64>u64::from(self.clusters)*cluster_bytes as u64{return Err(Error::Chain);}
        let mut pos=0;let mut scratch=[0;512];
        while pos<size{
            let offset=self.cluster_offset(c)?;let n=(size-pos).min(cluster_bytes);
            self.dev.read_at(offset,&mut out[pos..pos+n],&mut scratch).map_err(|_|Error::Io)?;
            pos+=n;c=self.next(c)?;
        }
        if c<EOC{return Err(Error::Chain);} Ok(pos)
    }
    fn stat_file(&mut self,name:&str)->Result<u64,Error>{
        let name=short_name(name)?;
        let e=self.find(|e|e[..11]==name[..])?.ok_or(Error::Missing)?;
        Ok(u64::from(u32at(&e,28)))
    }
    // Read only intersecting data, but walk the full bounded chain so
    // short, cyclic or overlong chains cannot yield a successful read.
    fn read_range(&mut self,name:&str,offset:u64,out:&mut [u8])->Result<usize,Error>{
        let name=short_name(name)?;
        let e=self.find(|e|e[..11]==name[..])?.ok_or(Error::Missing)?;
        let size=u64::from(u32at(&e,28));
        let mut c=(u32::from(u16at(&e,20))<<16)|u32::from(u16at(&e,26));
        if size==0{return if c==0{Ok(0)}else{Err(Error::Chain)};}
        let cluster_bytes=u64::from(self.spc)*512;
        if size>u64::from(self.clusters)*cluster_bytes{return Err(Error::Chain);}
        let count=size.saturating_sub(offset).min(out.len() as u64);
        if count==0{return Ok(0);}
        let end=offset+count;
        let mut pos=0u64;let mut scratch=[0u8;512];
        while pos<size{
            let disk_offset=self.cluster_offset(c)?;
            let next_pos=(pos+cluster_bytes).min(size);
            let start=pos.max(offset);let stop=next_pos.min(end);
            if start<stop{
                self.dev.read_at(disk_offset+start-pos,
                    &mut out[(start-offset) as usize..(stop-offset) as usize],&mut scratch).map_err(|_|Error::Io)?;
            }
            pos=next_pos;c=self.next(c)?;
        }
        if c<EOC{return Err(Error::Chain);}
        Ok(count as usize)
    }
}
pub fn self_test<B:Backend>(dev:&mut Device<B>)->bool{
    if Fat32::mount(dev,128*512).is_ok(){return false;}
    let Ok(mut fs)=Fat32::mount(dev,BASE) else{return false;};
    if fs.clusters!=68868{return false;}
    serial::line("FAT32_MOUNT_SELF_TEST_OK");
    let mut vfs=Vfs::new();if vfs.mount("fat32",&mut fs).is_err(){return false;}
    for (i,(name,size)) in [("HELLO.TXT",900),("EMPTY.TXT",0),("BAD.BIN",512)].iter().enumerate(){
        let Ok(Some(e))=vfs.root_entry("fat32",i) else{return false;};
        if e.name()!=Ok(*name)||e.size!=*size{return false;}
    }
    if !matches!(vfs.root_entry("fat32",3),Ok(None)){return false;}
    serial::line("FAT32_ROOT_CHAIN_SELF_TEST_OK");
    let mut out=[0xa5;1024];
    if vfs.read("/fat32/hello.txt",&mut out)!=Ok(900)||!out[..900].iter().enumerate().all(|(i,&b)|b==((i*29+7)&255) as u8)||out[900..].iter().any(|&b|b!=0xa5){return false;}
    serial::line("FAT32_FRAGMENTED_READ_SELF_TEST_OK");
    let mut guard=[0xa5;16];
    if vfs.read("/fat32/HELLO.TXT",&mut guard)!=Err(Error::Buffer)||vfs.read("/fat32/MISSING.TXT",&mut guard)!=Err(Error::Missing)||guard!=[0xa5;16]||vfs.read("/fat32/EMPTY.TXT",&mut [])!=Ok(0)||vfs.read("/fat32/BAD.BIN",&mut out)!=Err(Error::Chain){return false;}
    serial::line("FAT32_ERRORS_SELF_TEST_OK");
    serial::line("FAT32_VFS_SELF_TEST_OK");
    serial::line("FAT32 FILE BYTES: 900");
    serial::line("FAT32_SELF_TEST_OK");true
}
