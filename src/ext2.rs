//! Initial ext2 admission: read-only, one group, 4KiB blocks, 128-byte inodes,
//! Direct and bounded single-indirect blocks; flat regular-file root only. No writes.
use crate::{block::{Backend,Device,Geometry,Error as BlockError},vfs::{Error,DirEntry,Filesystem,Vfs},serial};
const B:u64=4096;
const MAX_FILE_BLOCKS:usize=16;
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes([b[i],b[i+1]])}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn read<Bk:Backend>(dev:&mut Device<Bk>,off:u64,out:&mut[u8])->Result<(),Error>{
    dev.read_at(off,out,&mut [0u8;512]).map_err(|_|Error::Io)
}
struct Ext2<'a,Bk>{dev:&'a mut Device<Bk>,blocks:u32,inodes:u32,bb:u32,ib:u32,it:u32,it_end:u32}
#[derive(Clone,Copy)]
struct Inode {mode:u16,size:u64,blocks:[u32;MAX_FILE_BLOCKS],used:usize,indirect:u32}
impl<'a,Bk:Backend> Ext2<'a,Bk>{
    fn mount(dev:&'a mut Device<Bk>)->Result<Self,Error>{
        if dev.geometry().block_bytes!=512{return Err(Error::Format);}
        let mut s=[0u8;1024];read(dev,1024,&mut s)?;
        if u16at(&s,56)!=0xef53 || u32at(&s,76)!=1 || u16at(&s,58)!=1{return Err(Error::Format);}
        if u32at(&s,24)!=2 || u32at(&s,28)!=2 || u32at(&s,20)!=0 || u16at(&s,88)!=128
            || u32at(&s,92)!=0 || u32at(&s,96)!=2 || u32at(&s,100)&!2!=0{return Err(Error::Unsupported);}
        let blocks=u32at(&s,4);let inodes=u32at(&s,0);let bpg=u32at(&s,32);let ipg=u32at(&s,40);
        if blocks<8 || blocks>bpg || bpg>32768 || u32at(&s,36)!=bpg || inodes<11 || inodes!=ipg || inodes>1024
            || u32at(&s,84)!=11 || u32at(&s,8)>blocks || u64::from(blocks)*B>dev.capacity().map_err(|_|Error::Io)? {return Err(Error::Format);}
        let mut g=[0u8;32];read(dev,B,&mut g)?;
        let bb=u32at(&g,0);let ib=u32at(&g,4);let it=u32at(&g,8);let it_end=it.checked_add((inodes+31)/32).ok_or(Error::Format)?;
        if bb<2 || ib<2 || it<2 || bb>=blocks || ib>=blocks || it_end>blocks || bb==ib
            || (it..it_end).contains(&bb) || (it..it_end).contains(&ib){return Err(Error::Format);}
        let mut fs=Self{dev,blocks,inodes,bb,ib,it,it_end};
        // Validate bitmap counts and reserved metadata before exposing names.
        let mut bits=[0u8;4096];read(fs.dev,u64::from(bb)*B,&mut bits)?;
        let allocated=|n:u32|bits[(n/8) as usize]&(1u8<<(n%8))!=0;
        if !(0..2).chain([bb,ib]).chain(it..it_end).all(allocated)
            || (0..blocks).filter(|&n|!allocated(n)).count() as u32!=u32at(&s,12)
            || u32::from(u16at(&g,12))!=u32at(&s,12){return Err(Error::Format);}
        read(fs.dev,u64::from(ib)*B,&mut bits)?;
        let allocated=|n:u32|bits[(n/8) as usize]&(1u8<<(n%8))!=0;
        if !(0..10).all(allocated) || (0..inodes).filter(|&n|!allocated(n)).count() as u32!=u32at(&s,16)
            || u32::from(u16at(&g,14))!=u32at(&s,16){return Err(Error::Format);}
        let root=fs.inode(2)?;if root.mode!=0x4000 || root.size!=B || root.used!=1{return Err(Error::Unsupported);}
        Ok(fs)
    }
    fn bit(&mut self,block:u32,n:u32)->Result<bool,Error>{let mut byte=[0u8;1];read(self.dev,u64::from(block)*B+u64::from(n/8),&mut byte)?;Ok(byte[0]&(1u8<<(n%8))!=0)}
    fn data_block(&mut self,n:u32)->Result<(),Error>{
        if n<2 || n>=self.blocks || n==self.bb || n==self.ib || (self.it..self.it_end).contains(&n) || !self.bit(self.bb,n)? {return Err(Error::Chain);}Ok(())
    }
    fn inode(&mut self,n:u32)->Result<Inode,Error>{
        if n==0 || n>self.inodes || !self.bit(self.ib,n-1)?{return Err(Error::Format);}
        let mut i=[0u8;128];read(self.dev,u64::from(self.it)*B+u64::from(n-1)*128,&mut i)?;
        let mode=u16at(&i,0)&0xf000;
        if !matches!(mode,0x4000|0x8000) || u16at(&i,26)==0 || u32at(&i,20)!=0 || u32at(&i,32)!=0 || u32at(&i,104)!=0{return Err(Error::Unsupported);}
        let size=u64::from(u32at(&i,4))|(if mode==0x8000{u64::from(u32at(&i,108))<<32}else{0});
        // A bounded flat file: at most 12 direct + 4 single-indirect blocks.
        // Sparse files, double/triple indirection, and indirect directories remain unsupported.
        if size>MAX_FILE_BLOCKS as u64*B || i[92..100].iter().any(|&v|v!=0){return Err(Error::Unsupported);}
        let used=((size+B-1)/B) as usize;
        let indirect=u32at(&i,88);
        let extra=if used>12{1}else{0};
        if mode==0x4000 && extra!=0{return Err(Error::Unsupported);}
        if u32at(&i,28)!=(used as u32+extra)*8{return Err(Error::Chain);}
        let mut blocks=[0u32;MAX_FILE_BLOCKS];
        for k in 0..12{let b=u32at(&i,40+k*4);if k<used{self.data_block(b)?;if blocks[..k].contains(&b){return Err(Error::Chain);}}else if b!=0{return Err(Error::Chain);}blocks[k]=b;}
        if used>12{
            self.data_block(indirect)?;
            if blocks[..12].contains(&indirect){return Err(Error::Chain);}
            // Inspect the entire 4 KiB pointer block in sector-sized reads. No heap,
            // recursion or unbounded stack buffer. Unused pointers must be zero.
            let mut sector=[0u8;512];
            for page in 0..8usize{
                read(self.dev,u64::from(indirect)*B+(page*512) as u64,&mut sector)?;
                for slot in 0..128usize{
                    let k=12+page*128+slot;let b=u32at(&sector,slot*4);
                    if k<used{self.data_block(b)?;if b==indirect || blocks[..k].contains(&b){return Err(Error::Chain);}blocks[k]=b;}
                    else if b!=0{return Err(Error::Chain);}
                }
            }
        }else if indirect!=0{return Err(Error::Chain);}
        Ok(Inode{mode,size,blocks,used,indirect})
    }
    fn scan(&mut self,mut visit:impl FnMut(&[u8],u32)->bool)->Result<(),Error>{
        let root=self.inode(2)?;let mut buf=[0u8;4096];read(self.dev,u64::from(root.blocks[0])*B,&mut buf)?;
        let mut pos=0;let mut found=false;let mut dot=0;let mut dotdot=0;
        while pos<buf.len(){
            if buf.len()-pos<8{return Err(Error::Format);}
            let n=u32at(&buf,pos);let len=u16at(&buf,pos+4) as usize;let names=buf[pos+6] as usize;let typ=buf[pos+7];
            if len<8 || len%4!=0 || len>buf.len()-pos || names>len-8{return Err(Error::Format);}
            if n!=0{let name=&buf[pos+8..pos+8+names];
                if name==b"."{if n!=2||typ!=2{return Err(Error::Format);}dot+=1;}
                else if name==b".."{if n!=2||typ!=2{return Err(Error::Format);}dotdot+=1;}
                else {if n<11 || typ!=1 || name.is_empty() || name.len()>64 || name.iter().any(|&c|c<32||c==127||c==b'/'||c==b'\\'||c==b':') || core::str::from_utf8(name).is_err(){return Err(Error::Unsupported);}
                    // Validate all entries, even after finding the requested one.
                    let inode=self.inode(n)?;if inode.mode!=0x8000 || (inode.blocks[..inode.used].contains(&root.blocks[0]) || inode.indirect==root.blocks[0]){return Err(Error::Format);}
                    if !found{found=visit(name,n);}
                }
            }
            pos+=len;
        }
        if dot!=1 || dotdot!=1{return Err(Error::Format);}Ok(())
    }
    fn lookup(&mut self,name:&str)->Result<Inode,Error>{let mut ino=None;self.scan(|b,n|{if b==name.as_bytes(){ino=Some(n);true}else{false}})?;self.inode(ino.ok_or(Error::Missing)?) }
}
impl<Bk:Backend> Filesystem for Ext2<'_,Bk>{
    fn root_entry(&mut self,index:usize)->Result<Option<DirEntry>,Error>{
        let mut idx=0;let mut found=None;let mut name=[0u8;64];let mut len=0;
        self.scan(|b,n|{if idx==index{found=Some(n);len=b.len();name[..len].copy_from_slice(b);true}else{idx+=1;false}})?;
        match found{Some(n)=>Ok(Some(DirEntry{name,len,size:self.inode(n)?.size})),None=>Ok(None)}
    }
    fn stat_file(&mut self,name:&str)->Result<u64,Error>{Ok(self.lookup(name)?.size)}
    fn read_file(&mut self,name:&str,out:&mut[u8])->Result<usize,Error>{if self.stat_file(name)?>out.len() as u64{return Err(Error::Buffer);}self.read_range(name,0,out)}
    fn read_range(&mut self,name:&str,offset:u64,out:&mut[u8])->Result<usize,Error>{
        let i=self.lookup(name)?;let count=i.size.saturating_sub(offset).min(out.len() as u64) as usize;
        let mut done=0;while done<count{let pos=offset+done as u64;let within=pos%B;let len=(B-within).min((count-done) as u64) as usize;
            read(self.dev,u64::from(i.blocks[(pos/B) as usize])*B+within,&mut out[done..done+len])?;done+=len;}Ok(count)
    }
}
// Embedded, immutable fixture only. Faults alter the returned bytes, never storage.
struct Fixture {fault:u8}
impl Backend for Fixture{
    fn geometry(&self)->Geometry{Geometry{blocks:128,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-admission.img");
        if count==0 || count>2 || lba>=128 || u64::from(count)>128-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;
        dst.copy_from_slice(&raw[start..start+dst.len()]);
        let bad=match self.fault{1=>1080,2=>1120,3=>4096+4,4=>1024+58,5=>5*4096+24+4,6=>4*4096+10*128+44,_=>usize::MAX};
        if bad>=start && bad-start<dst.len(){dst[bad-start]^=if self.fault==5{1}else if self.fault==6{1}else{2};}Ok(())
    }
}
// A separate independently generated immutable image, not the NVMe fixture.
struct IndirectFixture {fault:u8}
impl Backend for IndirectFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-indirect.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let ino=4*4096+10*128;let ptr=35*4096;
        // Replace a complete LE pointer or count even when a read splits the field.
        let (off,value)=match self.fault{1=>(ino+88,2u32),2=>(ptr,6),3=>(ptr,35),4=>(ptr+4,0),5=>(ptr+8,40),6=>(ino+28,112),7=>(ino+92,40),8=>(ptr,250),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn indirect_test()->Result<(),Error>{
    const SIZE:usize=13*4096+17;
    let mut dev=Device::new(IndirectFixture{fault:0}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut dev)?;let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
    let entry=v.root_entry("ext2",0)?.ok_or(Error::Missing)?;
    if entry.name()? !="indirect.bin" || entry.size!=SIZE as u64 || v.root_entry("ext2",1)?.is_some() || v.open("/ext2/indirect.bin",true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open("/ext2/indirect.bin",false)?;let mut chunk=[0xa5u8;1024];
    let expected=|pos:usize| ((pos*37+pos/4096*11+19)&255) as u8;
    v.seek(h,12*4096-19)?;
    if v.read_handle(h,&mut chunk[..256])!=Ok(256) || !chunk[..256].iter().enumerate().all(|(i,&b)|b==expected(12*4096-19+i)){return Err(Error::Format);}
    v.seek(h,0)?;let mut pos=0;let mut digest=2166136261u32;
    while pos<SIZE{let n=v.read_handle(h,&mut chunk)?;if n!=(SIZE-pos).min(chunk.len()) || !chunk[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}for &b in &chunk[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;}
    v.seek(h,SIZE as u64-17)?;chunk.fill(0xa5);
    if v.read_handle(h,&mut chunk)!=Ok(17) || v.read_handle(h,&mut chunk)!=Ok(0) || !chunk[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || chunk[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.close(h)?;
    for fault in 1..=8{let mut dev=Device::new(IndirectFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("indirect.bin").is_ok(){return Err(Error::Format);}}}
    serial::write("ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=");serial::number(digest as u64);serial::line("");Ok(())
}
pub(crate) fn self_test()->bool{
    let run=||->Result<(),Error>{
        let mut dev=Device::new(Fixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
        let entry=v.root_entry("ext2",0)?.ok_or(Error::Missing)?;if entry.name()? !="hello.bin" || entry.size!=5000 || v.root_entry("ext2",1)?.is_some(){return Err(Error::Format);}
        if v.open("/ext2/hello.bin",true)!=Err(Error::ReadOnly){return Err(Error::Format);}
        let h=v.open("/ext2/hello.bin",false)?;let mut out=[0xa5;256];v.seek(h,4000)?;
        if v.read_handle(h,&mut out)!=Ok(256) || v.position(h)!=Ok(4256) || !out.iter().enumerate().all(|(i,&b)|b==((i+4000)*37+19) as u8){return Err(Error::Format);}
        v.seek(h,4990)?;out.fill(0xa5);if v.read_handle(h,&mut out)!=Ok(10) || v.read_handle(h,&mut out)!=Ok(0) || !out[..10].iter().enumerate().all(|(i,&b)|b==((i+4990)*37+19) as u8) || out[10..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}v.close(h)?;
        serial::line("ZEROOS_P3_EXT2_RANGE_OK OFFSET=4000 BYTES=256");
        for fault in 1..=6{let mut dev=Device::new(Fixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("hello.bin").is_ok(){return Err(Error::Format);}}}
        serial::line("ZEROOS_P3_EXT2_REJECT_OK CASES=6");indirect_test()?;Ok(())
    };run().is_ok()
}

// Actual read-only NVMe partition. Keep the memory fault fixture separate.
pub(crate) fn nvme_test<Bk:Backend>(dev:&mut Device<Bk>)->Result<(),Error>{
    let mut guard=[0xa5u8;512];
    if dev.capacity()!=Ok(1048576) || dev.read_blocks(2048,1,&mut guard)!=Err(BlockError::Range)
        || guard!=[0xa5;512] {return Err(Error::Format);}
    let mut fs=Ext2::mount(dev)?;let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
    let entry=v.root_entry("ext2",0)?.ok_or(Error::Missing)?;
    let indirect=v.root_entry("ext2",1)?.ok_or(Error::Missing)?;
    if entry.name()? !="hello.bin" || entry.size!=5000 || indirect.name()? !="indirect.bin" || indirect.size!=53265
        || v.root_entry("ext2",2)?.is_some()
        || v.stat("/ext2/hello.bin")!=Ok(5000) || v.stat("/ext2/missing.bin")!=Err(Error::Missing)
        || v.open("/ext2/hello.bin",true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open("/ext2/hello.bin",false)?;let mut out=[0xa5u8;256];v.seek(h,4000)?;
    if v.read_handle(h,&mut out)!=Ok(256) || v.position(h)!=Ok(4256)
        || !out.iter().enumerate().all(|(i,&b)|b==((i+4000)*37+19) as u8){return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_NVME_RANGE_OK OFFSET=4000 BYTES=256");
    v.seek(h,4990)?;out.fill(0xa5);
    if v.read_handle(h,&mut out)!=Ok(10) || v.read_handle(h,&mut out)!=Ok(0)
        || !out[..10].iter().enumerate().all(|(i,&b)|b==((i+4990)*37+19) as u8)
        || out[10..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.seek(h,0)?;let mut digest=2166136261u32;let mut pos=0usize;
    let mut chunk=[0u8;1024];
    while pos<5000 {
        let n=v.read_handle(h,&mut chunk)?;
        if n!=(5000-pos).min(chunk.len()) || !chunk[..n].iter().enumerate().all(|(i,&b)|b==((i+pos)*37+19) as u8){return Err(Error::Format);}
        for &b in &chunk[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;
    }
    if v.read_handle(h,&mut out)!=Ok(0) || v.position(h)!=Ok(5000){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut out)!=Err(Error::Handle){return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_NVME_FULL_OK BYTES=5000 FNV32=");serial::number(digest as u64);serial::line("");
    // Same physical read-only partition and scoped NVMe session. Keep the
    // memory fault suite intact; verify every byte on the actual device too.
    const SIZE:usize=13*4096+17;
    const CROSS:u64=12*4096-19;
    if v.stat("/ext2/indirect.bin")!=Ok(SIZE as u64) || v.open("/ext2/indirect.bin",true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open("/ext2/indirect.bin",false)?;
    let expected=|pos:usize| ((pos*37+pos/4096*11+19)&255) as u8;
    if v.seek(h,CROSS)!=Ok(CROSS) || v.read_handle(h,&mut out)!=Ok(256)
        || v.position(h)!=Ok(CROSS+256) || !out.iter().enumerate().all(|(i,&b)|b==expected(CROSS as usize+i)){return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256");
    v.seek(h,0)?;let mut pos=0usize;let mut digest=2166136261u32;
    // Block-sized reads bound repeated metadata validation and DMA overhead.
    let mut block=[0u8;4096];
    while pos<SIZE{
        let n=v.read_handle(h,&mut block)?;
        if n!=(SIZE-pos).min(block.len()) || !block[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}
        for &b in &block[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;
    }
    v.seek(h,SIZE as u64-17)?;out.fill(0xa5);
    if v.read_handle(h,&mut out)!=Ok(17) || v.read_handle(h,&mut out)!=Ok(0) || v.position(h)!=Ok(SIZE as u64)
        || !out[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || out[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut out)!=Err(Error::Handle){return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=");serial::number(digest as u64);serial::line("");
    Ok(())
}
