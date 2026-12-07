//! Bounded ext2 admission: read-only, one or two groups, 4KiB blocks, 128-byte inodes,
//! Direct and bounded single-indirect blocks; bounded nested regular-file paths. No writes.
use crate::{block::{Backend,Device,Geometry,Error as BlockError},vfs::{Error,DirEntry,Filesystem,Vfs},serial};
const B:u64=4096;
const MAX_FILE_BLOCKS:usize=12+1024;
const MAX_DIR_BLOCKS:usize=4;
fn u16at(b:&[u8],i:usize)->u16{u16::from_le_bytes([b[i],b[i+1]])}
fn u32at(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn read<Bk:Backend>(dev:&mut Device<Bk>,off:u64,out:&mut[u8])->Result<(),Error>{
    dev.read_at(off,out,&mut [0u8;512]).map_err(|_|Error::Io)
}
const MAX_GROUPS:usize=2;
#[derive(Clone,Copy)]
struct Group {start:u32,end:u32,bb:u32,ib:u32,it:u32,it_end:u32}
impl Group{
    const EMPTY:Self=Self{start:0,end:0,bb:0,ib:0,it:0,it_end:0};
    fn metadata(&self,n:u32)->bool{
        n<self.start+2 || n==self.bb || n==self.ib || (self.it..self.it_end).contains(&n)
    }
}
#[derive(Clone,Copy)]
struct BitmapSector{sector:u32,bytes:[u8;512]}
impl BitmapSector{const EMPTY:Self=Self{sector:u32::MAX,bytes:[0;512]};}
struct Ext2<'a,Bk>{dev:&'a mut Device<Bk>,blocks:u32,inodes:u32,bpg:u32,ipg:u32,groups:[Group;MAX_GROUPS],block_cache:[BitmapSector;MAX_GROUPS]}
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
        if blocks<8 || bpg==0 || bpg>32768 || bpg%8!=0 || u32at(&s,36)!=bpg
            || ipg<11 || ipg>1024 || ipg%8!=0 || inodes>1024
            || u32at(&s,84)!=11 || u32at(&s,8)>blocks || u64::from(blocks)*B>dev.capacity().map_err(|_|Error::Io)? {return Err(Error::Format);}
        let count=(blocks-1)/bpg+1;
        if count>MAX_GROUPS as u32 || ipg.checked_mul(count)!=Some(inodes){return Err(Error::Unsupported);}
        // This subset excludes sparse_super and all descriptor relocation/checksum
        // features. Every group reserves its own superblock and GDT blocks.
        let mut groups=[Group::EMPTY;MAX_GROUPS];let mut free_blocks=0u32;let mut free_inodes=0u32;
        let mut bits=[0u8;4096];
        for index in 0..count {
            let start=index*bpg;let end=(start+bpg).min(blocks);
            if end-start<8{return Err(Error::Format);}
            let mut g=[0u8;32];read(dev,B+u64::from(index)*32,&mut g)?;
            let bb=u32at(&g,0);let ib=u32at(&g,4);let it=u32at(&g,8);
            let it_end=it.checked_add((ipg+31)/32).ok_or(Error::Format)?;
            if bb<start+2 || ib<start+2 || it<start+2 || bb>=end || ib>=end || it_end>end || bb==ib
                || (it..it_end).contains(&bb) || (it..it_end).contains(&ib)
                || u16at(&g,18)!=0 || u16at(&g,28)!=0{return Err(Error::Format);}
            let group=Group{start,end,bb,ib,it,it_end};
            // Each bitmap uses group-relative indices, not global block/inode numbers.
            read(dev,u64::from(bb)*B,&mut bits)?;
            let allocated=|n:u32|{let relative=n-start;bits[(relative/8) as usize]&(1u8<<(relative%8))!=0};
            let free=(start..end).filter(|&n|!allocated(n)).count() as u32;
            if !(start..start+2).chain([bb,ib]).chain(it..it_end).all(allocated)
                || free!=u32::from(u16at(&g,12)){return Err(Error::Format);}
            free_blocks+=free;
            read(dev,u64::from(ib)*B,&mut bits)?;
            let allocated=|n:u32|bits[(n/8) as usize]&(1u8<<(n%8))!=0;
            let free=(0..ipg).filter(|&n|!allocated(n)).count() as u32;
            if (index==0 && !(0..10).all(allocated)) || free!=u32::from(u16at(&g,14)){return Err(Error::Format);}
            free_inodes+=free;groups[index as usize]=group;
        }
        if free_blocks!=u32at(&s,12) || free_inodes!=u32at(&s,16){return Err(Error::Format);}
        let mut fs=Self{dev,blocks,inodes,bpg,ipg,groups,block_cache:[BitmapSector::EMPTY;MAX_GROUPS]};
        let root=fs.inode(2)?;if root.mode!=0x4000 || root.size!=root.used as u64*B || root.used==0 || root.used>MAX_DIR_BLOCKS{return Err(Error::Unsupported);}
        Ok(fs)
    }
    fn bit(&mut self,block:u32,n:u32)->Result<bool,Error>{let mut byte=[0u8;1];read(self.dev,u64::from(block)*B+u64::from(n/8),&mut byte)?;Ok(byte[0]&(1u8<<(n%8))!=0)}
    fn data_block(&mut self,n:u32)->Result<(),Error>{
        if n>=self.blocks{return Err(Error::Chain);}
        let index=(n/self.bpg) as usize;let group=self.groups[index];
        if n>=group.end || group.metadata(n){return Err(Error::Chain);}
        // Exclusive read-only mount: no writable alias, no cache across sessions.
        // Keep only one bitmap sector per group; invalidate before every refill.
        let local=n-group.start;let sector=local/4096;let cached=&mut self.block_cache[index];
        if cached.sector!=sector{
            cached.sector=u32::MAX;
            read(self.dev,u64::from(group.bb)*B+u64::from(sector)*512,&mut cached.bytes)?;
            cached.sector=sector;
        }
        if cached.bytes[((local%4096)/8) as usize]&(1u8<<(local%8))==0{return Err(Error::Chain);}Ok(())
    }
    fn inode(&mut self,n:u32)->Result<Inode,Error>{
        if n==0 || n>self.inodes{return Err(Error::Format);}
        let group=self.groups[((n-1)/self.ipg) as usize];let local=(n-1)%self.ipg;
        if !self.bit(group.ib,local)?{return Err(Error::Format);}
        let mut i=[0u8;128];read(self.dev,u64::from(group.it)*B+u64::from(local)*128,&mut i)?;
        let mode=u16at(&i,0)&0xf000;
        if !matches!(mode,0x4000|0x8000) || u16at(&i,26)==0 || u32at(&i,20)!=0 || u32at(&i,32)!=0 || u32at(&i,104)!=0{return Err(Error::Unsupported);}
        let size=u64::from(u32at(&i,4))|(if mode==0x8000{u64::from(u32at(&i,108))<<32}else{0});
        // A bounded file: 12 direct + 1024 single-indirect logical blocks.
        // Zero pointers denote holes in regular files only. Double/triple indirection stays unsupported.
        if size>MAX_FILE_BLOCKS as u64*B || i[92..100].iter().any(|&v|v!=0){return Err(Error::Unsupported);}
        let used=((size+B-1)/B) as usize;
        let indirect=u32at(&i,88);
        let extra=if indirect!=0{1}else{0};
        if mode==0x4000 && (extra!=0 || used==0 || used>MAX_DIR_BLOCKS || size%B!=0){return Err(Error::Unsupported);}
        let mut allocated=0u32;
        let mut blocks=[0u32;MAX_FILE_BLOCKS];
        for k in 0..12{let b=u32at(&i,40+k*4);if k<used{if b!=0{self.data_block(b)?;if blocks[..k].contains(&b){return Err(Error::Chain);}allocated+=1;}else if mode==0x4000{return Err(Error::Chain);}}else if b!=0{return Err(Error::Chain);}blocks[k]=b;}
        if used>12 && indirect!=0{
            self.data_block(indirect)?;
            if blocks[..12].contains(&indirect){return Err(Error::Chain);}
            // Inspect the entire 4 KiB pointer block in sector-sized reads. No heap,
            // recursion or unbounded stack buffer. Unused pointers must be zero.
            let mut sector=[0u8;512];
            for page in 0..8usize{
                read(self.dev,u64::from(indirect)*B+(page*512) as u64,&mut sector)?;
                for slot in 0..128usize{
                    let k=12+page*128+slot;let b=u32at(&sector,slot*4);
                    if k<used{if b!=0{self.data_block(b)?;if b==indirect || blocks[..k].contains(&b){return Err(Error::Chain);}allocated+=1;}blocks[k]=b;}
                    else if b!=0{return Err(Error::Chain);}
                }
            }
        }else if indirect!=0{return Err(Error::Chain);}
        if u32at(&i,28)!=(allocated+extra)*8{return Err(Error::Chain);}
        Ok(Inode{mode,size,blocks,used,indirect})
    }
    fn scan_dir(&mut self,dir:u32,parent:u32,root:&Inode,mut visit:impl FnMut(&[u8],u32,u16)->bool)->Result<(),Error>{
        if root.mode!=0x4000 || root.size!=root.used as u64*B || root.used==0 || root.used>MAX_DIR_BLOCKS{return Err(Error::Unsupported);}
        let mut buf=[0u8;4096];let mut found=false;let mut dot=0;let mut dotdot=0;
        for &block in &root.blocks[..root.used]{
        read(self.dev,u64::from(block)*B,&mut buf)?;let mut pos=0;
        while pos<buf.len(){
            if buf.len()-pos<8{return Err(Error::Format);}
            let n=u32at(&buf,pos);let len=u16at(&buf,pos+4) as usize;let names=buf[pos+6] as usize;let typ=buf[pos+7];
            if len<8 || len%4!=0 || len>buf.len()-pos || names>len-8{return Err(Error::Format);}
            if n!=0{let name=&buf[pos+8..pos+8+names];
                if name==b"."{if n!=dir||typ!=2{return Err(Error::Format);}dot+=1;}
                else if name==b".."{if n!=parent||typ!=2{return Err(Error::Format);}dotdot+=1;}
                else {
                    if n<11 || n==dir || n==parent || !matches!(typ,1|2) || name.is_empty() || name.len()>64 || name.iter().any(|&c|c<32||c==127||c==b'/'||c==b'\\'||c==b':') || core::str::from_utf8(name).is_err(){return Err(Error::Unsupported);}
                    let inode=self.inode(n)?;
                    if inode.mode!=(if typ==1{0x8000}else{0x4000}) || inode.blocks[..inode.used].iter().any(|b|root.blocks[..root.used].contains(b)) || root.blocks[..root.used].contains(&inode.indirect){return Err(Error::Format);}
                    if typ==2 && (inode.size!=inode.used as u64*B || inode.used==0 || inode.used>MAX_DIR_BLOCKS){return Err(Error::Unsupported);}
                    // Validate all entries, even after finding the requested one.
                    if !found{found=visit(name,n,inode.mode);}
                }
            }
            pos+=len;
        }
        }
        if dot!=1 || dotdot!=1{return Err(Error::Format);}Ok(())
    }
    // Legacy root file enumeration deliberately omits directory entries.
    fn scan(&mut self,mut visit:impl FnMut(&[u8],u32)->bool)->Result<(),Error>{
        let root=self.inode(2)?;
        self.scan_dir(2,2,&root,|name,n,mode|mode==0x8000 && visit(name,n))
    }
    fn lookup(&mut self,name:&str)->Result<Inode,Error>{
        if !crate::vfs::valid_relative(name){return Err(Error::Path);}
        let mut dirs=[0u32;4];let mut dir_blocks=[0u32;4*MAX_DIR_BLOCKS];let mut seen_blocks=0usize;let mut dir=2;let mut parent=2;
        let mut parts=name.split('/').peekable();let mut depth=0;
        while let Some(part)=parts.next(){
            let current=self.inode(dir)?;dirs[depth]=dir;dir_blocks[seen_blocks..seen_blocks+current.used].copy_from_slice(&current.blocks[..current.used]);seen_blocks+=current.used;depth+=1;
            let mut selected=None;let mut duplicate=false;
            self.scan_dir(dir,parent,&current,|b,n,_|{if b==part.as_bytes(){if selected.is_some(){duplicate=true;}selected=Some(n);}false})?;
            if duplicate{return Err(Error::Format);}
            let n=selected.ok_or(Error::Missing)?;let inode=self.inode(n)?;
            if dirs[..depth].contains(&n) || inode.blocks[..inode.used].iter().any(|b|dir_blocks[..seen_blocks].contains(b)) || dir_blocks[..seen_blocks].contains(&inode.indirect){return Err(Error::Chain);}
            if parts.peek().is_none(){return if inode.mode==0x8000{Ok(inode)}else{Err(Error::Unsupported)};}
            if inode.mode!=0x4000{return Err(Error::Path);}
            parent=dir;dir=n;
        }
        Err(Error::Path)
    }
}
impl<Bk:Backend> Filesystem for Ext2<'_,Bk>{
    fn nested_paths(&self)->bool{true}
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
            let block=i.blocks[(pos/B) as usize];if block==0{out[done..done+len].fill(0);}else{read(self.dev,u64::from(block)*B+within,&mut out[done..done+len])?;}done+=len;}Ok(count)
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
// Separately formatted, two-group read-only fixture; no real-device writes.
struct GroupsFixture {fault:u8}
impl Backend for GroupsFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-groups.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let g=4096+32;let ino=132*4096;let ptr=163*4096;
        let (off,value)=match self.fault{
            1=>(g,2u32),2=>(g+8,130),3=>(g+12,(31<<16)|114),
            4=>(ino+40,128),5=>(ino+40,129),6=>(ino+44,150),
            7=>(131*4096,0),8=>(ptr,130),9=>(1024+32,64),_=>(usize::MAX,0)
        };
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn groups_test()->Result<(),Error>{
    const SIZE:usize=13*4096+17;
    let mut dev=Device::new(GroupsFixture{fault:0}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut dev)?;let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
    let entry=v.root_entry("ext2",0)?.ok_or(Error::Missing)?;
    if entry.name()? !="groups.bin" || entry.size!=SIZE as u64 || v.root_entry("ext2",1)?.is_some()
        || v.stat("/ext2/groups.bin")!=Ok(SIZE as u64) || v.open("/ext2/groups.bin",true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open("/ext2/groups.bin",false)?;let mut chunk=[0xa5u8;1024];
    let expected=|pos:usize| ((pos*37+pos/4096*11+19)&255) as u8;
    for offset in [4096u64-19,12*4096-19,13*4096-19]{
        let n=(SIZE as u64-offset).min(256) as usize;v.seek(h,offset)?;
        if v.read_handle(h,&mut chunk[..256])!=Ok(n) || !chunk[..n].iter().enumerate().all(|(i,&b)|b==expected(offset as usize+i)){return Err(Error::Format);}
    }
    v.seek(h,0)?;let mut pos=0;let mut digest=2166136261u32;
    while pos<SIZE{let n=v.read_handle(h,&mut chunk)?;if n!=(SIZE-pos).min(chunk.len()) || !chunk[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}for &b in &chunk[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;}
    v.seek(h,SIZE as u64-17)?;chunk.fill(0xa5);
    if v.read_handle(h,&mut chunk)!=Ok(17) || v.read_handle(h,&mut chunk)!=Ok(0) || !chunk[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || chunk[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut chunk)!=Err(Error::Handle){return Err(Error::Format);}
    for fault in 1..=9{let mut dev=Device::new(GroupsFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("groups.bin").is_ok(){return Err(Error::Format);}}}
    serial::write("ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=");serial::number(digest as u64);serial::line("");Ok(())
}
// Independently formatted nested fixture; immutable, with bounded fault injection.
struct NestedFixture{fault:u8}
impl Backend for NestedFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-nested.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let (off,value)=match self.fault{1=>(7*4096+12,11u32),2=>(9*4096+12,2),3=>(7*4096+24,11),4=>(7*4096+24,33),5=>(4*4096+11*128+40,5),6=>(9*4096+24,12),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn nested_test()->Result<(),Error>{
    const PATH:&str="/ext2/games/data/groups.bin";const SIZE:usize=53265;
    let mut dev=Device::new(NestedFixture{fault:0}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut dev)?;let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
    if v.root_entry("ext2",0)?.is_some() || v.stat(PATH)!=Ok(SIZE as u64) || v.open(PATH,true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    for path in ["/ext2/games/../data/groups.bin","/ext2/games//data/groups.bin","/ext2/games/data/groups.bin/","/ext2/a/b/c/d/e"]{if v.stat(path)!=Err(Error::Path){return Err(Error::Format);}}
    if v.stat("/ext2/games/data/missing.bin")!=Err(Error::Missing) || v.stat("/ext2/games/data")!=Err(Error::Unsupported) || v.stat("/ext2/games/data/groups.bin/x")!=Err(Error::Path){return Err(Error::Format);}
    let h=v.open(PATH,false)?;let mut buf=[0xa5u8;4096];let mut pos=0usize;let mut digest=2166136261u32;
    let expected=|pos:usize|((pos*37+pos/4096*11+19)&255) as u8;
    v.seek(h,49133)?;if v.read_handle(h,&mut buf[..256])!=Ok(256) || !buf[..256].iter().enumerate().all(|(i,&b)|b==expected(49133+i)){return Err(Error::Format);}
    v.seek(h,0)?;while pos<SIZE{let n=v.read_handle(h,&mut buf)?;if n!=(SIZE-pos).min(buf.len()) || !buf[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}for &b in &buf[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;}
    v.seek(h,SIZE as u64-17)?;buf.fill(0xa5);if v.read_handle(h,&mut buf)!=Ok(17) || v.read_handle(h,&mut buf)!=Ok(0) || !buf[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || buf[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}v.close(h)?;if v.read_handle(h,&mut buf)!=Err(Error::Handle){return Err(Error::Format);}
    for fault in 1..=6{let mut dev=Device::new(NestedFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/groups.bin").is_ok(){return Err(Error::Format);}}}
    serial::write("ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=");serial::number(digest as u64);serial::line("");Ok(())
}
// Both actual NVMe and the immutable negative fixture exercise the same VFS path.
fn nested_volume_probe<Bk:Backend>(fs:&mut Ext2<'_,Bk>)->Result<(),Error>{
    const PATH:&str="/ext2/games/data/groups.bin";const SIZE:usize=53265;
    let dir=fs.inode(13)?;if dir.used!=2 || dir.blocks[..2]!=[37,38]{return Err(Error::Format);}
    let mut v=Vfs::new();v.mount("ext2",fs)?;
    if v.stat(PATH)!=Ok(SIZE as u64) || v.open(PATH,true)!=Err(Error::ReadOnly)
        || v.stat("/ext2/games/data/missing.bin")!=Err(Error::Missing)
        || v.stat("/ext2/games/../data/groups.bin")!=Err(Error::Path){return Err(Error::Format);}
    let h=v.open(PATH,false)?;let other=v.open("/ext2/hello.bin",false)?;
    let mut buf=[0xa5u8;4096];let mut pos=0usize;let mut digest=2166136261u32;
    let expected=|pos:usize|((pos*37+pos/4096*11+19)&255) as u8;
    v.seek(h,49133)?;
    if v.read_handle(h,&mut buf[..256])!=Ok(256) || !buf[..256].iter().enumerate().all(|(i,&b)|b==expected(49133+i)) || v.position(other)!=Ok(0){return Err(Error::Format);}
    if v.read_handle(other,&mut buf[..256])!=Ok(256) || !buf[..256].iter().enumerate().all(|(i,&b)|b==(i*37+19) as u8) || v.position(h)!=Ok(49389){return Err(Error::Format);}
    v.close(other)?;if v.read_handle(other,&mut buf)!=Err(Error::Handle){return Err(Error::Format);}
    v.seek(h,0)?;while pos<SIZE{let n=v.read_handle(h,&mut buf)?;if n!=(SIZE-pos).min(buf.len()) || !buf[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}for &b in &buf[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;}
    v.seek(h,SIZE as u64-17)?;buf.fill(0xa5);
    if v.read_handle(h,&mut buf)!=Ok(17) || v.read_handle(h,&mut buf)!=Ok(0) || !buf[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || buf[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut buf)!=Err(Error::Handle) || digest!=3103856341{return Err(Error::Format);}Ok(())
}
struct MultiDirFixture{fault:u8}
impl Backend for MultiDirFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-nvme-nested.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        // Bad second-block record, wrong parent, duplicate directory block, and
        // a nested file alias to an ancestor's second directory block.
        let (off,value)=match self.fault{1=>(38*4096+4,0u32),2=>(37*4096+12,2),3=>(4*4096+12*128+44,37),4=>(132*4096+128+40,38),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn multidirectory_test()->Result<(),Error>{
    let mut dev=Device::new(MultiDirFixture{fault:0}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut dev)?;nested_volume_probe(&mut fs)?;
    for fault in 1..=4{let mut dev=Device::new(MultiDirFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/groups.bin").is_ok(){return Err(Error::Format);}}}
    serial::line("ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341");Ok(())
}
// Large-file qualification on the actual disposable partition. No writes.
fn bulk_volume_probe<Bk:Backend>(fs:&mut Ext2<'_,Bk>)->Result<(),Error>{
    const PATH:&str="/ext2/games/data/bulk.bin";const SIZE:usize=782353;
    let inode=fs.inode(35)?;if inode.used!=192 || inode.indirect!=11 || inode.blocks[140]!=187{return Err(Error::Format);}
    let mut v=Vfs::new();v.mount("ext2",fs)?;
    if v.stat(PATH)!=Ok(SIZE as u64) || v.open(PATH,true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open(PATH,false)?;let mut buf=[0xa5u8;16384];
    let expected=|pos:usize|((pos*37+pos/4096*11+19)&255) as u8;
    for off in [12*4096-19,140*4096-19]{
        v.seek(h,off)?;if v.read_handle(h,&mut buf[..256])!=Ok(256) || !buf[..256].iter().enumerate().all(|(i,&b)|b==expected(off as usize+i)){return Err(Error::Format);}
    }
    v.seek(h,0)?;let mut pos=0;let mut digest=2166136261u32;
    while pos<SIZE{let n=v.read_handle(h,&mut buf)?;if n!=(SIZE-pos).min(buf.len()) || !buf[..n].iter().enumerate().all(|(i,&b)|b==expected(pos+i)){return Err(Error::Format);}for &b in &buf[..n]{digest=(digest^u32::from(b)).wrapping_mul(16777619);}pos+=n;}
    v.seek(h,SIZE as u64-17)?;buf.fill(0xa5);
    if v.read_handle(h,&mut buf)!=Ok(17) || v.read_handle(h,&mut buf)!=Ok(0) || v.position(h)!=Ok(SIZE as u64) || !buf[..17].iter().enumerate().all(|(i,&b)|b==expected(SIZE-17+i)) || buf[17..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut buf)!=Err(Error::Handle) || digest!=2950281591{return Err(Error::Format);}Ok(())
}
struct BulkFixture{fault:u8}
impl Backend for BulkFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-nvme-bulk.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let ino=132*4096+2*128;let ptr=11*4096;
        // Cross-sector duplicate, missing data pointer, metadata alias,
        // nonzero unused slot, invalid i_blocks, over-limit size.
        let (off,value)=match self.fault{1=>(ptr+128*4,13u32),2=>(ptr+128*4,0),3=>(ptr+128*4,130),4=>(ptr+180*4,13),5=>(ino+28,8),6=>(ino+4,1037*4096),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn bulk_reject_test()->Result<(),Error>{
    let mut dev=Device::new(BulkFixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;
    if fs.stat_file("games/data/bulk.bin")!=Ok(782353){return Err(Error::Format);}
    for fault in 1..=6{let mut dev=Device::new(BulkFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/bulk.bin").is_ok(){return Err(Error::Format);}}}
    serial::line("ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6");Ok(())
}
fn sparse_probe<Bk:Backend>(fs:&mut Ext2<'_,Bk>)->Result<(),Error>{
    const SIZE:u64=1035*4096+17;const PATH:&str="/ext2/games/data/sparse.bin";
    let mut v=Vfs::new();v.mount("ext2",fs)?;
    if v.stat(PATH)!=Ok(SIZE) || v.open(PATH,true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open(PATH,false)?;let mut buf=[0xa5u8;4096];
    // Read every allocated data byte plus samples of holes and all relevant mapping boundaries.
    let expected=|pos:u64| if matches!(pos/4096,0|11|12|140|1035){((pos*37+pos/4096*11+19)&255) as u8}else{0};
    for off in [0u64,4096,10*4096,11*4096,12*4096,13*4096,139*4096,140*4096,141*4096,1034*4096,1035*4096,12*4096-19,140*4096-19,1035*4096-19]{
        v.seek(h,off)?;buf.fill(0xa5);let n=(SIZE-off).min(4096) as usize;
        if v.read_handle(h,&mut buf)!=Ok(n) || !buf[..n].iter().enumerate().all(|(i,&b)|b==expected(off+i as u64)) || buf[n..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    }
    v.seek(h,SIZE)?;if v.read_handle(h,&mut buf)!=Ok(0){return Err(Error::Format);}v.close(h)?;
    if v.read_handle(h,&mut buf)!=Err(Error::Handle){return Err(Error::Format);}
    let zero=v.open("/ext2/games/data/zero.bin",false)?;if v.stat("/ext2/games/data/zero.bin")!=Ok(70001){return Err(Error::Format);}
    v.seek(zero,12*4096-19)?;buf.fill(0xa5);if v.read_handle(zero,&mut buf)!=Ok(4096) || buf.iter().any(|&b|b!=0){return Err(Error::Format);}v.close(zero)?;Ok(())
}
struct SparseFixture{fault:u8}
impl Backend for SparseFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-nvme-sparse.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let ino=132*4096+3*128;let ptr=239*4096;
        let (off,value)=match self.fault{1=>(ino+28,40u32),2=>(ptr+1023*4,240),3=>(ptr+1023*4,130),4=>(ino+4,1037*4096),5=>(ino+92,240),6=>(ptr+128*4,0),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn sparse_test()->Result<(),Error>{
    let mut dev=Device::new(SparseFixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;sparse_probe(&mut fs)?;
    for fault in 1..=6{let mut dev=Device::new(SparseFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/sparse.bin").is_ok(){return Err(Error::Format);}}}
    serial::line("ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6");Ok(())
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
        serial::line("ZEROOS_P3_EXT2_REJECT_OK CASES=6");indirect_test()?;groups_test()?;nested_test()?;multidirectory_test()?;bulk_reject_test()?;sparse_test()?;Ok(())
    };run().is_ok()
}

// Actual read-only NVMe partition. Keep the memory fault fixture separate.
pub(crate) fn nvme_test<Bk:Backend>(dev:&mut Device<Bk>)->Result<(),Error>{
    let mut guard=[0xa5u8;512];
    if dev.capacity()!=Ok(1048576) || dev.read_blocks(2048,1,&mut guard)!=Err(BlockError::Range)
        || guard!=[0xa5;512] {return Err(Error::Format);}
    let mut fs=Ext2::mount(dev)?;
    if fs.bpg!=128 || fs.ipg!=32 || fs.groups[1].start!=128 || fs.groups[1].end!=256{return Err(Error::Format);}
    let mut ino=None;fs.scan(|name,n|{if name==b"indirect.bin"{ino=Some(n);true}else{false}})?;
    let n=ino.ok_or(Error::Missing)?;if n!=33{return Err(Error::Format);}
    let layout=fs.inode(n)?;
    if layout.used!=14 || layout.indirect!=163 || !layout.blocks[..layout.used].iter().enumerate().all(|(k,&b)|b==if k%2==0{6+k as u32}else{134+k as u32}){return Err(Error::Format);}
    let mut v=Vfs::new();v.mount("ext2",&mut fs)?;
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
    v.seek(h,4077)?;
    if v.read_handle(h,&mut out)!=Ok(256) || v.position(h)!=Ok(4333) || !out.iter().enumerate().all(|(i,&b)|b==expected(4077+i)){return Err(Error::Format);}
    v.close(h)?;if v.read_handle(h,&mut out)!=Err(Error::Handle){return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=");serial::number(digest as u64);serial::line("");
    if digest!=3103856341{return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341");
    drop(v);nested_volume_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341");
    bulk_volume_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591");
    sparse_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5");
    Ok(())
}
