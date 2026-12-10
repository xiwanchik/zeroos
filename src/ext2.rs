//! Bounded ext2 admission: read-only, one or two groups, 4KiB blocks, 128-byte inodes,
//! Direct, single-indirect and bounded sparse double-indirect blocks; fixture-only diagnostic writes.
use crate::{block::{Backend,Device,Geometry,Error as BlockError},vfs::{Error,DirEntry,Filesystem,Vfs},serial};
#[path="ext2_lifecycle.rs"]
mod lifecycle;
#[path="ext2_journal.rs"]
mod sector_journal;
pub(crate) fn fixture_sector_journal_write_allowed(lba:u64)->bool{sector_journal::allowed(lba)}
pub(crate) fn fixture_workspace_write_allowed(lba:u64)->bool{sector_journal::workspace_allowed(lba)}
pub(crate) const DOCUMENT_BYTES:usize=162;
pub(crate) fn desktop_document_payload(raw:&[u8;DOCUMENT_BYTES])->bool{sector_journal::document_payload(raw)}
pub(crate) fn desktop_document_write_allowed(lba:u64)->bool{sector_journal::document_allowed(lba)}
pub(crate) fn desktop_document<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,write:bool,record:&mut [u8;DOCUMENT_BYTES],cut:bool,home:bool)->Result<(),Error>{sector_journal::document_io(disk,write,record,cut,home)}
pub(crate) fn desktop_files<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,command:crate::vfs::DesktopFileCommand<'_>,out:&mut [u8;32],cut:bool,home:bool)->Result<usize,Error>{sector_journal::desktop_files(disk,command,out,cut,home)}
pub(crate) fn desktop_home_attach<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{sector_journal::home_attach(disk)}
pub(crate) fn fixture_workspace_attach<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{sector_journal::workspace_attach(disk)}
pub(crate) fn fixture_workspace_commit<'a,Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,ops:impl Iterator<Item=crate::vfs::Mutation<'a>>)->Result<usize,Error>{sector_journal::workspace_commit(disk,ops,0)}
pub(crate) fn fixture_workspace_readback<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{sector_journal::workspace_readback(disk)}
pub(crate) fn fixture_workspace_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,count:usize)->Result<(),Error>{sector_journal::workspace_cut(disk,count)}
pub(crate) fn fixture_workspace_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject:bool)->Result<(),Error>{sector_journal::workspace_recover(disk,reject)}
pub(crate) fn fixture_sector_cold_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,count:usize)->Result<(),Error>{sector_journal::cold_cut(disk,count)}
pub(crate) fn fixture_sector_cold_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject:bool)->Result<(),Error>{sector_journal::cold_recover(disk,reject)}
const B:u64=4096;
const MAX_FILE_BLOCKS:usize=12+1024;
const MAX_LOGICAL_BLOCKS:usize=MAX_FILE_BLOCKS+1024*1024;
// Bound physical double-indirect occupancy, not logical size. Never allocate
// a million-entry array or recurse on untrusted metadata.
const MAX_DOUBLE_TABLES:usize=8;
const MAX_DOUBLE_DATA:usize=64;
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
pub(crate) struct Ext2<'a,Bk>{dev:&'a mut Device<Bk>,blocks:u32,inodes:u32,bpg:u32,ipg:u32,groups:[Group;MAX_GROUPS],block_cache:[BitmapSector;MAX_GROUPS]}
#[derive(Clone,Copy)]
struct Inode {mode:u16,links:u16,size:u64,blocks:[u32;MAX_FILE_BLOCKS],used:usize,indirect:u32,
    double_tables:[u32;MAX_DOUBLE_TABLES+1],tail:[(u32,u32);MAX_DOUBLE_DATA],tail_used:usize}
impl Inode {
    fn block(&self,k:usize)->u32 {
        if k<MAX_FILE_BLOCKS {self.blocks[k]}
        else {self.tail[..self.tail_used].iter().find(|&&(logical,_)|logical as usize==k).map_or(0,|&(_,physical)|physical)}
    }
    fn references(&self,blocks:&[u32])->bool {
        self.blocks[..self.used.min(MAX_FILE_BLOCKS)].iter().any(|b|blocks.contains(b)) || blocks.contains(&self.indirect)
            || self.double_tables.iter().any(|b|blocks.contains(b)) || self.tail[..self.tail_used].iter().any(|&(_,b)|blocks.contains(&b))
    }
}
// Scratch-only allocation plan. Never a write capability or a persistent reservation.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Allocation {blocks:[u32;8],inode:Option<u32>}
#[derive(Clone,Copy,PartialEq,Eq)]
struct FreePlan {blocks:[bool;256],inodes:[bool;65],reserved:u32}
impl FreePlan {
    fn reserve(&mut self, count:usize, inode:bool)->Result<Allocation,Error>{
        if count>8 || (count==0 && !inode){return Err(Error::Unsupported);}
        if count != 0 && self.blocks.iter().filter(|&&b|b).count() < count.saturating_add(self.reserved as usize){return Err(Error::Full);}
        let mut a=Allocation{blocks:[0;8],inode:None};
        if inode {a.inode=Some(self.inodes.iter().position(|&b|b).ok_or(Error::Full)? as u32);}
        for (slot,n) in self.blocks.iter().enumerate().filter(|&(_,b)|*b).take(count).enumerate(){a.blocks[slot]=n.0 as u32;}
        // All requirements checked before changing the local snapshot.
        for &n in &a.blocks[..count]{self.blocks[n as usize]=false;}
        if let Some(n)=a.inode{self.inodes[n as usize]=false;}
        Ok(a)
    }
}
impl<'a,Bk:Backend> Ext2<'a,Bk>{
    pub(crate) fn mount(dev:&'a mut Device<Bk>)->Result<Self,Error>{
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
        // Zero pointers denote holes in regular files only. Triple indirection stays unsupported.
        if size>MAX_LOGICAL_BLOCKS as u64*B || u32at(&i,96)!=0{return Err(Error::Unsupported);}
        let used=((size+B-1)/B) as usize;
        let indirect=u32at(&i,88);
        let mut extra=if indirect!=0{1}else{0};let double=u32at(&i,92);
        if mode==0x4000 && (extra!=0 || double!=0 || used==0 || used>MAX_DIR_BLOCKS || size%B!=0){return Err(Error::Unsupported);}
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
        let mut double_tables=[0u32;MAX_DOUBLE_TABLES+1];
        let mut tail=[(0u32,0u32);MAX_DOUBLE_DATA];let mut tail_used=0usize;
        if double!=0 {
            if used<=MAX_FILE_BLOCKS{return Err(Error::Chain);}
            self.data_block(double)?;
            if double==indirect || blocks.contains(&double){return Err(Error::Chain);}
            double_tables[0]=double;let mut table_used=1usize;extra+=1;
            let mut top=[0u8;512];let mut leaf=[0u8;512];
            for page in 0..8usize {
                read(self.dev,u64::from(double)*B+(page*512) as u64,&mut top)?;
                for slot in 0..128usize {
                    let base=MAX_FILE_BLOCKS+(page*128+slot)*1024;
                    let table=u32at(&top,slot*4);if table==0{continue;}
                    if base>=used || table==indirect || blocks.contains(&table) || double_tables[..table_used].contains(&table) || tail[..tail_used].iter().any(|&(_,b)|b==table){return Err(Error::Chain);}
                    if table_used==double_tables.len(){return Err(Error::Unsupported);}
                    self.data_block(table)?;double_tables[table_used]=table;table_used+=1;extra+=1;
                    for sub in 0..8usize {
                        read(self.dev,u64::from(table)*B+(sub*512) as u64,&mut leaf)?;
                        for entry in 0..128usize {
                            let b=u32at(&leaf,entry*4);if b==0{continue;}
                            let k=base+sub*128+entry;
                            if k>=used || b==indirect || blocks.contains(&b) || double_tables[..table_used].contains(&b) || tail[..tail_used].iter().any(|&(_,p)|p==b){return Err(Error::Chain);}
                            if tail_used==MAX_DOUBLE_DATA{return Err(Error::Unsupported);}
                            self.data_block(b)?;tail[tail_used]=(k as u32,b);tail_used+=1;allocated+=1;
                        }
                    }
                }
            }
        }
        if u32at(&i,28)!=(allocated+extra)*8{return Err(Error::Chain);}
        Ok(Inode{mode,links:u16at(&i,26),size,blocks,used,indirect,double_tables,tail,tail_used})
    }
    // Pre-write research gate, NOT a writable mount. Bound scratch space to the
    // small disposable volume and reject hardlinks and unreachable allocations.
    fn audit_ownership(&mut self)->Result<(),Error>{
        if self.blocks>256 || self.inodes>64{return Err(Error::Unsupported);}
        let count=(self.blocks-1)/self.bpg+1;
        let mut owned=[false;256];let mut parents=[0u32;65];let mut queue=[0u32;64];
        let mut dir_counts=[0u16;MAX_GROUPS];
        // Bounded exact names; no hash collisions and no recursion. Reset per directory.
        let mut names=[[0u8;64];64];
        for g in &self.groups[..count as usize]{
            for b in (g.start..g.start+2).chain([g.bb,g.ib]).chain(g.it..g.it_end){owned[b as usize]=true;}
        }
        parents[2]=2;queue[0]=2;let mut head=0;let mut end=1;
        while head<end{
            let n=queue[head];head+=1;let i=self.inode(n)?;
            for b in i.blocks.iter().copied().chain([i.indirect]).chain(i.double_tables.iter().copied()).chain(i.tail[..i.tail_used].iter().map(|&(_,b)|b)){
                if b==0{continue;}
                if owned[b as usize]{return Err(Error::Chain);}owned[b as usize]=true;
            }
            if i.mode==0x4000{
                dir_counts[((n-1)/self.ipg) as usize]+=1;
                let mut bad=false;let mut subdirs=0u16;let mut name_count=0usize;
                self.scan_dir(n,parents[n as usize],&i,|name,child,mode|{
                    let mut key=[0u8;64];key[..name.len()].copy_from_slice(name);
                    if name_count==names.len() || names[..name_count].contains(&key){bad=true;return true;}
                    names[name_count]=key;name_count+=1;
                    if parents[child as usize]!=0 || end==queue.len(){bad=true;return true;}
                    parents[child as usize]=n;queue[end]=child;end+=1;
                    if mode==0x4000{subdirs+=1;}false
                })?;
                if bad || i.links!=2+subdirs{return Err(Error::Format);}
            }else if i.links!=1{return Err(Error::Unsupported);}
        }
        let mut bits=[0u8;4096];
        for index in 0..count as usize{
            let g=self.groups[index];let mut desc=[0u8;32];
            read(self.dev,B+index as u64*32,&mut desc)?;
            if u16at(&desc,16)!=dir_counts[index]{return Err(Error::Format);}
            read(self.dev,u64::from(g.bb)*B,&mut bits)?;
            for b in g.start..g.end{let k=b-g.start;
                if owned[b as usize]!=(bits[(k/8) as usize]&(1u8<<(k%8))!=0){return Err(Error::Chain);}
            }
            read(self.dev,u64::from(g.ib)*B,&mut bits)?;
            for k in 0..self.ipg{let n=index as u32*self.ipg+k+1;
                let allocated=bits[(k/8) as usize]&(1u8<<(k%8))!=0;
                if n<11 && n!=2{
                    let mut raw=[0u8;128];read(self.dev,u64::from(g.it)*B+u64::from(k)*128,&mut raw)?;
                    if !allocated || raw.iter().any(|&b|b!=0){return Err(Error::Unsupported);}
                }else if allocated!=(parents[n as usize]!=0){return Err(Error::Format);}
            }
        }
        Ok(())
    }
    // Before any write research, check immutable backup layout and bitmap tails.
    // Backup state and free counts may legitimately lag primary metadata.
    fn audit_backup_metadata(&mut self)->Result<(),Error>{
        if self.blocks>256 || self.inodes>64{return Err(Error::Unsupported);}
        let count=(self.blocks-1)/self.bpg+1;
        let mut primary=[0u8;120];read(self.dev,1024,&mut primary)?;
        let mut copy=[0u8;120];let mut bits=[0u8;4096];
        if u16at(&primary,90)!=0{return Err(Error::Format);}
        for index in 0..count as usize{
            let g=self.groups[index];
            if index!=0{
                read(self.dev,u64::from(g.start)*B,&mut copy)?;
                if u16at(&copy,90)!=index as u16 || primary[..8]!=copy[..8]
                    || primary[20..44]!=copy[20..44] || primary[56..58]!=copy[56..58]
                    || primary[76..80]!=copy[76..80] || primary[84..90]!=copy[84..90]
                    || primary[92..120]!=copy[92..120]{return Err(Error::Format);}
                for j in 0..count as u64{
                    let mut a=[0u8;12];let mut b=[0u8;12];
                    read(self.dev,B+j*32,&mut a)?;
                    read(self.dev,u64::from(g.start+1)*B+j*32,&mut b)?;
                    if a!=b{return Err(Error::Format);}
                }
            }
            for (block,valid) in [(g.bb,g.end-g.start),(g.ib,self.ipg)]{
                read(self.dev,u64::from(block)*B,&mut bits)?;
                if (valid..32768).any(|k|bits[(k/8) as usize]&(1u8<<(k%8))==0){return Err(Error::Format);}
            }
        }
        Ok(())
    }
    // Called after the whole-volume ownership and backup metadata audits,
    // under the same exclusive read-only device borrow. Do not retain across mounts.
    fn free_plan(&mut self)->Result<FreePlan,Error>{
        if self.blocks>256 || self.inodes>64{return Err(Error::Unsupported);}
        let mut header=[0u8;20];read(self.dev,1024,&mut header)?;
        let mut plan=FreePlan{blocks:[false;256],inodes:[false;65],reserved:u32at(&header,8)};
        let count=(self.blocks-1)/self.bpg+1;let mut bits=[0u8;4096];
        for index in 0..count as usize{
            let g=self.groups[index];read(self.dev,u64::from(g.bb)*B,&mut bits)?;
            for k in 0..g.end-g.start{
                let n=g.start+k;
                if bits[(k/8) as usize]&(1u8<<(k%8))==0{
                    if g.metadata(n){return Err(Error::Format);}plan.blocks[n as usize]=true;
                }
            }
            read(self.dev,u64::from(g.ib)*B,&mut bits)?;
            for k in 0..self.ipg{
                let n=index as u32*self.ipg+k+1;
                if bits[(k/8) as usize]&(1u8<<(k%8))==0{
                    if n<11{return Err(Error::Format);}plan.inodes[n as usize]=true;
                }
            }
        }
        if plan.blocks.iter().filter(|&&b|b).count()!=u32at(&header,12) as usize ||
            plan.inodes.iter().filter(|&&b|b).count()!=u32at(&header,16) as usize{return Err(Error::Format);}
        Ok(plan)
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
                    if inode.mode!=(if typ==1{0x8000}else{0x4000}) || inode.references(&root.blocks[..root.used]){return Err(Error::Format);}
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
        let (_,inode)=self.lookup_entry(name)?;
        if inode.mode!=0x8000{return Err(Error::Unsupported);}
        Ok(inode)
    }
    fn lookup_entry(&mut self,name:&str)->Result<(u32,Inode),Error>{
        let (ino,_,inode)=self.lookup_entry_with_parent(name)?;
        Ok((ino,inode))
    }
    // Preserve the verified parent for directory operations without walking
    // the same path a second time. No cached inode survives this session.
    fn lookup_entry_with_parent(&mut self,name:&str)->Result<(u32,u32,Inode),Error>{
        if !crate::vfs::valid_relative(name){return Err(Error::Path);}
        let mut dirs=[0u32;4];let mut dir_blocks=[0u32;4*MAX_DIR_BLOCKS];let mut seen_blocks=0usize;let mut dir=2;let mut parent=2;
        let mut parts=name.split('/').peekable();let mut depth=0;
        while let Some(part)=parts.next(){
            let current=self.inode(dir)?;dirs[depth]=dir;dir_blocks[seen_blocks..seen_blocks+current.used].copy_from_slice(&current.blocks[..current.used]);seen_blocks+=current.used;depth+=1;
            let mut selected=None;let mut duplicate=false;
            self.scan_dir(dir,parent,&current,|b,n,_|{if b==part.as_bytes(){if selected.is_some(){duplicate=true;}selected=Some(n);}false})?;
            if duplicate{return Err(Error::Format);}
            let n=selected.ok_or(Error::Missing)?;let inode=self.inode(n)?;
            if dirs[..depth].contains(&n) || inode.references(&dir_blocks[..seen_blocks]){return Err(Error::Chain);}
            if parts.peek().is_none(){return Ok((n,dir,inode));}
            if inode.mode!=0x4000{return Err(Error::Path);}
            parent=dir;dir=n;
        }
        Err(Error::Path)
    }
    // Empty relative path means the ext2 mount root. Directory enumeration
    // omits dot/dotdot but includes both files and subdirectories, unlike
    // the legacy file-only catalog. scan_dir validates the complete directory
    // even after the requested entry is selected.
    pub(crate) fn entry_metadata(&mut self,path:&str,index:Option<usize>)->Result<Option<crate::vfs::EntryMetadata>,Error>{
        use crate::vfs::EntryMetadata;
        let (ino,parent,inode)=if path.is_empty(){(2,2,self.inode(2)?)}else{self.lookup_entry_with_parent(path)?};
        if let Some(index)=index{
            let mut at=0usize;let mut selected=None;let mut name=[0u8;64];let mut len=0;
            self.scan_dir(ino,parent,&inode,|bytes,n,_|{
                if at==index{
                    selected=Some(n);len=bytes.len();name[..len].copy_from_slice(bytes);true
                }else{at+=1;false}
            })?;
            return match selected{
                Some(n)=>{let entry=self.inode(n)?;Ok(Some(EntryMetadata::new(&name[..len],entry.size,entry.mode)?))},
                None=>Ok(None),
            };
        }
        if inode.mode==0x4000{self.scan_dir(ino,parent,&inode,|_,_,_|false)?;}
        let name=path.rsplit('/').next().unwrap_or("").as_bytes();
        Ok(Some(EntryMetadata::new(name,inode.size,inode.mode)?))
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
            let block=i.block((pos/B) as usize);if block==0{out[done..done+len].fill(0);}else{read(self.dev,u64::from(block)*B+within,&mut out[done..done+len])?;}done+=len;}Ok(count)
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
        let (off,value)=match self.fault{1=>(ptr+128*4,13u32),2=>(ptr+128*4,0),3=>(ptr+128*4,130),4=>(ptr+180*4,13),5=>(ino+28,8),6=>(ino+108,2),_=>(usize::MAX,0)};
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
        let (off,value)=match self.fault{1=>(ino+28,40u32),2=>(ptr+1023*4,240),3=>(ptr+1023*4,130),4=>(ino+108,2),5=>(ino+92,240),6=>(ptr+128*4,0),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
fn sparse_test()->Result<(),Error>{
    let mut dev=Device::new(SparseFixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;sparse_probe(&mut fs)?;
    for fault in 1..=6{let mut dev=Device::new(SparseFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/sparse.bin").is_ok(){return Err(Error::Format);}}}
    serial::line("ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6");Ok(())
}
fn double_probe<Bk:Backend>(fs:&mut Ext2<'_,Bk>)->Result<(),Error>{
    const SIZE:u64=(1u64<<32)+17;const PATH:&str="/ext2/games/data/double.bin";
    let mut v=Vfs::new();v.mount("ext2",fs)?;
    if v.stat(PATH)!=Ok(SIZE) || v.open(PATH,true)!=Err(Error::ReadOnly){return Err(Error::Format);}
    let h=v.open(PATH,false)?;let mut buf=[0xa5u8;4096];
    let expected=|pos:u64| if matches!(pos/4096,1036|2059|2060|1048575|1048576){((pos*37+pos/4096*11+19)&255) as u8}else{0};
    for off in [0u64,1035*4096,1036*4096,1037*4096,2059*4096,2060*4096,2061*4096,1048574*4096,1048575*4096,1048576*4096,1036*4096-19,2060*4096-19,(1u64<<32)-19]{
        if v.seek(h,off)!=Ok(off){return Err(Error::Format);}buf.fill(0xa5);let n=(SIZE-off).min(4096) as usize;
        if v.read_handle(h,&mut buf)!=Ok(n) || v.position(h)!=Ok(off+n as u64) || !buf[..n].iter().enumerate().all(|(i,&b)|b==expected(off+i as u64)) || buf[n..].iter().any(|&b|b!=0xa5){return Err(Error::Format);}
    }
    v.seek(h,SIZE)?;if v.read_handle(h,&mut buf)!=Ok(0){return Err(Error::Format);}v.close(h)?;
    if v.read_handle(h,&mut buf)!=Err(Error::Handle){return Err(Error::Format);}Ok(())
}
struct DoubleFixture{fault:u8}
impl Backend for DoubleFixture{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        let start=lba as usize*512;dst.copy_from_slice(&raw[start..start+dst.len()]);
        let ino=132*4096+5*128;let root=245*4096;
        let (off,value)=match self.fault{1=>(root+4,246u32),2=>(246*4096,245),3=>(247*4096,249),4=>(root+4,130),5=>(248*4096+1013*4,254),6=>(ino+28,64),7=>(ino+108,2),8=>(ino+96,245),9=>(4*4096+10*128+40,6),10=>(38*4096+56,0),11=>(ino+26,(72<<16)|2),12=>(4096+16,4),13=>(38*4096+64,u32::from_le_bytes(*b"bulk")),14=>(128*4096+56,0),15=>(129*4096,7),16=>(2*4096+16,0),17=>(3*4096+4,0),18=>(128*4096+104,0),_=>(usize::MAX,0)};
        if off!=usize::MAX{for (j,b) in value.to_le_bytes().iter().enumerate(){if off+j>=start && off+j-start<dst.len(){dst[off+j-start]=*b;}}}Ok(())
    }
}
// Bounded transaction overlay over an admitted read backend. No WriteBackend,
// no hardware write authority. The caller must commit through a separate journal.
const STAGE_SECTORS:usize=32;
#[derive(Clone,Copy)]
struct StagedSector {lba:u64,bytes:[u8;512]}
struct Scratch<S=DoubleFixture> {source:S,pages:[StagedSector;STAGE_SECTORS],len:usize,limit:usize,aborted:bool}
impl Scratch<DoubleFixture> {
    fn new(limit:usize)->Self{Self{source:DoubleFixture{fault:0},pages:[StagedSector{lba:0,bytes:[0;512]};STAGE_SECTORS],len:0,limit:limit.min(STAGE_SECTORS),aborted:false}}
}
impl<S:Backend> Scratch<S> {
    fn with_source(source:S,limit:usize)->Result<Self,Error>{
        let g=source.geometry();
        if g.blocks!=2048 || g.block_bytes!=512 || g.max_transfer<2{return Err(Error::Unsupported);}
        Ok(Self{source,pages:[StagedSector{lba:0,bytes:[0;512]};STAGE_SECTORS],len:0,limit:limit.min(STAGE_SECTORS),aborted:false})
    }
    fn patch(&mut self,mut off:u64,mut data:&[u8])->Result<(),Error>{
        if off>1048576 || data.len() as u64>1048576-off{return Err(Error::Format);}
        while !data.is_empty(){
            let lba=off/512;let within=(off%512) as usize;let n=(512-within).min(data.len());
            let slot=match self.pages[..self.len].iter().position(|p|p.lba==lba){Some(i)=>i,None=>{
                if self.len==self.limit{return Err(Error::Full);}
                let i=self.len;self.source.read_raw(lba,1,&mut self.pages[i].bytes).map_err(|_|Error::Io)?;
                self.pages[i].lba=lba;self.len+=1;i
            }};
            self.pages[slot].bytes[within..within+n].copy_from_slice(&data[..n]);off+=n as u64;data=&data[n..];
        }Ok(())
    }
    fn stage_direct(&mut self,ino:u32,off:u64,data:&[u8])->Result<(),Error>{
        if self.len!=0{return Err(Error::Unsupported);}
        let result=self.stage_direct_inner(ino,off,data);
        if result.is_err(){self.len=0;}result
    }
    fn stage_direct_inner(&mut self,ino:u32,off:u64,data:&[u8])->Result<(),Error>{
        if data.is_empty(){return Err(Error::Unsupported);}
        let end=off.checked_add(data.len() as u64).ok_or(Error::Format)?;
        let (groups,bpg,count,ino_off,mut blocks,old_used,new_used,free,allocation,size)={
            let mut dev=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;
            fs.audit_ownership()?;fs.audit_backup_metadata()?;
            let i=fs.inode(ino)?;
            if i.mode!=0x8000 || i.links!=1 || i.used>12 || i.indirect!=0 || off>i.size || end>12*B || i.blocks[..i.used].contains(&0){return Err(Error::Unsupported);}
            let size=i.size.max(end);let new_used=((size+B-1)/B) as usize;let mut blocks=[0u32;12];blocks[..i.used].copy_from_slice(&i.blocks[..i.used]);
            let mut plan=fs.free_plan()?;let free=plan.blocks.iter().filter(|&&b|b).count() as u32;
            let allocation=if new_used>i.used{Some(plan.reserve(new_used-i.used,false)?)}else{None};
            let g=fs.groups[((ino-1)/fs.ipg) as usize];let ino_off=u64::from(g.it)*B+u64::from((ino-1)%fs.ipg)*128;
            (fs.groups,fs.bpg,((fs.blocks-1)/fs.bpg+1) as usize,ino_off,blocks,i.used,new_used,free,allocation,size)
        };
        let added=new_used-old_used;
        if let Some(a)=allocation{
            let mut per_group=[0u16;MAX_GROUPS];
            for k in 0..added{
                let b=a.blocks[k];blocks[old_used+k]=b;
                self.patch(u64::from(b)*B,&[0;4096])?;
                let gi=(b/bpg) as usize;let g=groups[gi];let local=b-g.start;
                let bitmap=u64::from(g.bb)*B+u64::from(local/8);let mut byte=[0u8;1];
                {let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;read(&mut d,bitmap,&mut byte)?;}
                if byte[0]&(1u8<<(local%8))!=0{return Err(Error::Format);}
                byte[0]|=1u8<<(local%8);self.patch(bitmap,&byte)?;per_group[gi]+=1;
                self.patch(ino_off+40+4*(old_used+k) as u64,&b.to_le_bytes())?;
            }
            for gi in 0..count{
                if per_group[gi]==0{continue;}
                let mut raw=[0u8;2];let rel=gi as u64*32+12;
                {let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;read(&mut d,B+rel,&mut raw)?;}
                let left=u16::from_le_bytes(raw).checked_sub(per_group[gi]).ok_or(Error::Format)?;
                for g in &groups[..count]{self.patch(u64::from(g.start+1)*B+rel,&left.to_le_bytes())?;}
            }
            let left=free.checked_sub(added as u32).ok_or(Error::Format)?;
            for g in &groups[..count]{let sb=if g.start==0{1024}else{u64::from(g.start)*B};self.patch(sb+12,&left.to_le_bytes())?;}
            self.patch(ino_off+28,&((new_used as u32)*8).to_le_bytes())?;
        }
        let mut done=0usize;
        while done<data.len(){let pos=off+done as u64;let within=pos%B;let n=(B-within).min((data.len()-done) as u64) as usize;
            self.patch(u64::from(blocks[(pos/B) as usize])*B+within,&data[done..done+n])?;done+=n;
        }
        self.patch(ino_off+4,&(size as u32).to_le_bytes())?;
        // Re-mount from the staged sectors; use original readers and all audits.
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;
        if fs.inode(ino)?.size!=size || fs.free_plan()?.blocks.iter().filter(|&&b|b).count()!=free as usize-added{return Err(Error::Format);}Ok(())
    }
}
impl<S:Backend> Backend for &mut Scratch<S>{
    fn geometry(&self)->Geometry{self.source.geometry()}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        self.source.read_raw(lba,count,dst)?;
        for p in &self.pages[..self.len]{if p.lba>=lba && p.lba-lba<u64::from(count){let i=(p.lba-lba) as usize*512;dst[i..i+512].copy_from_slice(&p.bytes);}}
        Ok(())
    }
}
// Fixed, disposable P3.10b fixture only. No public writable filesystem mount.
// This order writes data before metadata, but is NOT a crash recovery protocol.
pub(crate) const WRITE_SECTORS:[u64;14]=[73,74,75,76,77,78,79,2032,1040,8,1032,2,1024,34];
const NVME_EXT2_FIRST:u64=143872;
pub(crate) fn fixture_write_allowed(lba:u64)->bool{
    lba.checked_sub(NVME_EXT2_FIRST).is_some_and(|n|WRITE_SECTORS.contains(&n))
}
fn growth_stage(scratch:&mut Scratch)->Result<(),Error>{
    let mut payload=[0u8;3500];
    for (i,b) in payload.iter_mut().enumerate(){*b=(i*17+3) as u8;}
    scratch.stage_direct(11,4990,&payload)
}
// Check the entire 1MiB fixture against the immutable original or the staged view.
// In particular, do not trust only a partition signature or a metadata checksum.
fn compare_disk<Bk:Backend>(disk:&mut Device<Bk>,stage:Option<&Scratch>)->Result<(),Error>{
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut got=[0u8;1024];let mut expected=[0u8;1024];
    for lba in (0u64..2048).step_by(2){
        let at=lba as usize*512;expected.copy_from_slice(&raw[at..at+1024]);
        if let Some(s)=stage{for p in &s.pages[..s.len]{if p.lba>=lba && p.lba<lba+2{
            let off=(p.lba-lba) as usize*512;expected[off..off+512].copy_from_slice(&p.bytes);
        }}}
        disk.read_blocks(NVME_EXT2_FIRST+lba,2,&mut got).map_err(|_|Error::Io)?;
        if got!=expected{return Err(Error::Format);}
    }Ok(())
}
pub(crate) fn commit_fixture_growth<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    compare_disk(disk,None)?;
    let mut stage=Scratch::new(STAGE_SECTORS);growth_stage(&mut stage)?;let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let changed=|p:&StagedSector|{let at=p.lba as usize*512;p.bytes[..]!=raw[at..at+512]};
    if stage.pages[..stage.len].iter().filter(|p|changed(p)).count()!=WRITE_SECTORS.len()
        || stage.pages[..stage.len].iter().any(|p|changed(p) && !WRITE_SECTORS.contains(&p.lba))
        || WRITE_SECTORS.iter().any(|n|!stage.pages[..stage.len].iter().any(|p|p.lba==*n && changed(p))){return Err(Error::Format);}
    // Prove the write capability does not cover adjacent partitions or free sectors.
    let guard=[0u8;512];
    for lba in [NVME_EXT2_FIRST-1,NVME_EXT2_FIRST,NVME_EXT2_FIRST+2048,8190]{
        if disk.write_blocks(lba,1,&guard)!=Err(BlockError::Range){return Err(Error::Io);}
    }
    for n in WRITE_SECTORS{
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==n).ok_or(Error::Format)?;
        disk.write_blocks(NVME_EXT2_FIRST+n,1,&p.bytes).map_err(|_|Error::Io)?;
    }
    disk.flush().map_err(|_|Error::Io)?;
    serial::line("ZEROOS_P3_EXT2_COMMIT_FLUSH SECTORS=14");Ok(())
}
pub(crate) fn reopen_fixture_growth<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);growth_stage(&mut stage)?;compare_disk(disk,Some(&stage))?;
    {
        let mut dev=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;
        if fs.stat_file("hello.bin")!=Ok(8490) || fs.inode(11)?.blocks[..3]!=[7,9,254]
            || fs.free_plan()?.blocks.iter().filter(|&&b|b).count()!=1{return Err(Error::Format);}
        let mut buf=[0u8;512];let mut pos=0usize;
        while pos<8490{let n=fs.read_range("hello.bin",pos as u64,&mut buf)?;if n!=(8490-pos).min(512){return Err(Error::Format);}
            for (j,&b) in buf[..n].iter().enumerate(){let k=pos+j;let want=if k<4990{(k*37+19) as u8}else{((k-4990)*17+3) as u8};if b!=want{return Err(Error::Format);}}pos+=n;}
        if fs.read_range("hello.bin",8490,&mut buf)!=Ok(0){return Err(Error::Format);}
    }
    // Export actual uncached readback bytes (not the model) for independent e2fsck.
    const HEX:&[u8;16]=b"0123456789abcdef";
    for n in WRITE_SECTORS{
        let mut actual=[0u8;512];disk.read_blocks(NVME_EXT2_FIRST+n,1,&mut actual).map_err(|_|Error::Io)?;
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==n).ok_or(Error::Format)?;
        if actual!=p.bytes{return Err(Error::Format);}
        serial::write("ZEROOS_P3_EXT2_DISK_SECTOR LBA=");serial::number(n);serial::write(" HEX=");
        for b in actual{serial::write_byte(HEX[(b>>4) as usize]);serial::write_byte(HEX[(b&15) as usize]);}serial::line("");
    }
    serial::line("ZEROOS_P3_EXT2_DISK_COMPARE BLOCKS=2048 BYTES=1048576");Ok(())
}

// Separate diagnostic capabilities. Restore only the qualified growth sectors,
// then apply the namespace transaction to the exact original disposable image.
pub(super) const LIFE_USER_STEPS:[u8;10]=[8,9,10,11,9,11,12,8,9,10];
// Keep the old boot/disk lifecycle regression unchanged. Only the admitted
// user transaction adds the explicit copy commands, with the same final image.
pub(super) const LIFE_COPY_STEPS:[u8;18]=[8,9,10,11,9,11,12,9,16,14,11,11,9,16,14,11,8,15];
// Deliberately isolated temporary root namespace. Never admit an existing
// production path or a directory separator through this experimental ABI.
pub(crate) fn fixture_copy_name(name:&str)->bool {
    (5..=24).contains(&name.len()) && name.starts_with("tmp-")
        && name.bytes().all(|b|b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b,b'-'|b'_'|b'.'))
        && crate::vfs::valid_relative(name)
}
const LIFE_WRITE_ORDER:[u64;11]=[2032,2040,24,32,35,1040,8,1032,2,1024,40];
pub(crate) fn fixture_life_write_allowed(lba:u64)->bool{
    lba.checked_sub(NVME_EXT2_FIRST).is_some_and(|n|LIFE_WRITE_ORDER.contains(&n))
}
#[inline(never)]
pub(crate) fn restore_fixture_growth<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);growth_stage(&mut stage)?;
    compare_disk(disk,Some(&stage))?;
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    for n in WRITE_SECTORS{
        let at=n as usize*512;
        disk.write_blocks(NVME_EXT2_FIRST+n,1,&raw[at..at+512]).map_err(|_|Error::Io)?;
    }
    disk.flush().map_err(|_|Error::Io)?;
    serial::line("ZEROOS_P3_EXT2_LIFE_RESET_FLUSH SECTORS=14");Ok(())
}
fn lifecycle_stage(stage:&mut Scratch)->Result<(),Error>{
    lifecycle_stage_payload(stage,b"ZeroOS lifecycle payload")
}
fn lifecycle_stage_payload(stage:&mut Scratch,payload:&[u8])->Result<(),Error>{
    lifecycle_stage_plan(stage,payload,&LIFE_USER_STEPS,&[],("",""),0)
}
fn lifecycle_stage_plan(stage:&mut Scratch,payload:&[u8],steps:&[u8],copy_data:&[u8],names:(&str,&str),initial_len:usize)->Result<(),Error>{
    stage.life_transaction_plan(payload,steps,copy_data,names,initial_len)?;
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let changed=|p:&StagedSector|{let at=p.lba as usize*512;p.bytes[..]!=raw[at..at+512]};
    if stage.pages[..stage.len].iter().filter(|p|changed(p)).count()!=LIFE_WRITE_ORDER.len()
        || stage.pages[..stage.len].iter().any(|p|changed(p) && !LIFE_WRITE_ORDER.contains(&p.lba))
        || LIFE_WRITE_ORDER.iter().any(|n|!stage.pages[..stage.len].iter().any(|p|p.lba==*n && changed(p))){return Err(Error::Format);}
    Ok(())
}
// The binary variant has identical metadata placement. An all-zero file
// may leave the data sector equal to the base; stage it explicitly without
// widening the eleven-sector write authority or fabricating a changed byte.
#[inline(never)]
fn lifecycle_stage_binary(stage:&mut Scratch,payload:&[u8],initial_len:usize)->Result<(),Error>{
    stage.life_binary_transaction(payload,initial_len)?;
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let changed=|p:&StagedSector|{let at=p.lba as usize*512;p.bytes[..]!=raw[at..at+512]};
    if stage.pages[..stage.len].iter().any(|p|changed(p) && !LIFE_WRITE_ORDER.contains(&p.lba))
        || LIFE_WRITE_ORDER.iter().filter(|&&n|n!=2040).any(|n|!stage.pages[..stage.len].iter().any(|p|p.lba==*n && changed(p))){return Err(Error::Format);}
    let mut actual=[0u8;512];
    {
        // Backend is implemented for &mut Scratch, not Scratch. Borrow
        // the overlay explicitly and validate the sector through Device.
        let mut dev=Device::new(&mut *stage).map_err(|_|Error::Io)?;
        dev.read_blocks(2040,1,&mut actual).map_err(|_|Error::Io)?;
    }
    if actual[..payload.len()]!=payload[..] || actual[payload.len()..].iter().any(|&b|b!=0){return Err(Error::Format);}
    stage.patch(2040*512,&actual)?;
    Ok(())
}
// General operation list, but still on the explicitly admitted diagnostic
// fixture. The staged final differences must fit the current hardware
// write authority before publishing even one journal record.
#[inline(never)]
pub(crate) fn commit_fixture_batch<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,batch:&crate::vfs::MutationBatch<'_>)->Result<usize,Error>{
    intent_nvme_admit(disk)?;compare_disk(disk,None)?;
    let mut stage=Scratch::new(STAGE_SECTORS);
    for op in batch.operations(){stage.apply_mutation(op)?;}
    if stage.aborted{return Err(Error::Format);}
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut changed=0usize;
    for p in &stage.pages[..stage.len]{
        let at=p.lba as usize*512;
        if p.bytes[..]!=raw[at..at+512]{
            if !fixture_life_write_allowed(NVME_EXT2_FIRST+p.lba){return Err(Error::Unsupported);}
            changed+=1;
        }
    }
    if changed==0{return Err(Error::Unsupported);}
    serial::line("ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048");
    serial::write("ZEROOS_P3_BATCH_STAGED OPS=");serial::number(batch.len() as u64);serial::line("");
    sector_journal::commit(disk,&stage)?;
    Ok(batch.len())
}
// Repeat transactions start from the actual current admitted disk, not
// a regenerated baseline. The controller admits the first canonical
// endpoint separately. Each subsequent transaction checks the protected
// sectors and audits both current and staged filesystem metadata.
#[inline(never)]
pub(crate) fn commit_fixture_repeat<'a,Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,ops:impl Iterator<Item=crate::vfs::Mutation<'a>>)->Result<usize,Error>{
    intent_nvme_admit(disk)?;
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut buf=[0;1024];
    for start in (0..2048u64).step_by(2){
        disk.read_blocks(NVME_EXT2_FIRST+start,2,&mut buf).map_err(|_|Error::Io)?;
        for (i,current) in buf.chunks_exact(512).enumerate(){
            let lba=start+i as u64;let at=lba as usize*512;
            if !fixture_life_write_allowed(NVME_EXT2_FIRST+lba) && current!=&raw[at..at+512]{return Err(Error::Format);}
        }
    }
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let (stage,count)={
        let mut stage=Scratch::with_source(crate::gpt::volume(disk,part).map_err(|_|Error::Io)?.into_inner(),STAGE_SECTORS)?;
        {
            let mut view=Device::new(&mut stage).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut view)?;
            fs.audit_ownership()?;fs.audit_backup_metadata()?;
        }
        let mut count=0usize;
        for op in ops{
            if count==crate::vfs::BATCH_OPS{return Err(Error::Unsupported);}
            stage.apply_mutation(op)?;count+=1;
        }
        if count==0 || stage.aborted{return Err(Error::Unsupported);}
        {
            let mut view=Device::new(&mut stage).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut view)?;
            fs.audit_ownership()?;fs.audit_backup_metadata()?;
        }
        // Filter unchanged sectors before the journal may publish anything.
        let mut n=0;let mut old=[0;512];
        for i in 0..stage.len{
            let page=stage.pages[i];
            stage.source.read_raw(page.lba,1,&mut old).map_err(|_|Error::Io)?;
            if page.bytes==old{continue;}
            if !fixture_life_write_allowed(NVME_EXT2_FIRST+page.lba){return Err(Error::Unsupported);}
            stage.pages[n]=page;n+=1;
        }
        if n==0{return Err(Error::Unsupported);}
        // Detach the checked overlay, releasing its exclusive disk borrow.
        // The journal consumes only these final sectors, not the dummy source.
        (Scratch{source:DoubleFixture{fault:0},pages:stage.pages,len:n,limit:STAGE_SECTORS,aborted:false},count)
    };
    serial::write("ZEROOS_P3_REPEAT_STAGED OPS=");serial::number(count as u64);serial::write(" SECTORS=");serial::number(stage.len as u64);serial::line("");
    sector_journal::commit(disk,&stage)?;
    Ok(count)
}
#[inline(never)]
pub(crate) fn commit_fixture_binary<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,payload:&[u8],initial_len:usize)->Result<(),Error>{
    if !(2..=512).contains(&payload.len()) || initial_len==0 || initial_len>=payload.len(){return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    compare_disk(disk,None)?;
    serial::line("ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048");
    // User data is copied into kernel memory. Stage before journal publication.
    commit_fixture_binary_stage(disk,payload,initial_len)
}
#[inline(never)]
fn commit_fixture_binary_stage<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,payload:&[u8],initial_len:usize)->Result<(),Error>{
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,initial_len)?;
    let hash=payload.iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619));
    serial::write("ZEROOS_P3_EXT2_BINARY_STAGED FROM=");serial::number(initial_len as u64);
    serial::write(" TO=");serial::number(payload.len() as u64);serial::write(" FNV32=");serial::number(u64::from(hash));serial::line("");
    // Retain the previous negative hardware scope checks.
    let guard=[0;512];
    for lba in [NVME_EXT2_FIRST-1,NVME_EXT2_FIRST,NVME_EXT2_FIRST+2048,NVME_EXT2_FIRST+73,8190,8128,110975,111041]{
        if disk.write_blocks(lba,1,&guard)!=Err(BlockError::Range){return Err(Error::Io);}
    }
    sector_journal::commit(disk,&stage)
}
#[inline(never)]
pub(crate) fn reopen_fixture_binary<Bk:Backend>(disk:&mut Device<Bk>,payload:&[u8])->Result<(),Error>{
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,1)?;
    verify_lifecycle_disk(disk,part,&stage,payload)
}
#[inline(never)]
pub(crate) fn commit_fixture_lifecycle<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    commit_fixture_lifecycle_payload(disk,b"ZeroOS lifecycle payload")
}
#[inline(never)]
pub(crate) fn commit_fixture_lifecycle_payload<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,payload:&[u8])->Result<(),Error>{
    commit_fixture_lifecycle_plan(disk,payload,&LIFE_USER_STEPS,&[],("",""),0)
}
#[inline(never)]
pub(crate) fn commit_fixture_lifecycle_plan<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,payload:&[u8],steps:&[u8],copy_data:&[u8],names:(&str,&str),initial_len:usize)->Result<(),Error>{
    if payload!=b"ZeroOS lifecycle payload" {return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    compare_disk(disk,None)?;
    serial::line("ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048");
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_plan(&mut stage,payload,steps,copy_data,names,initial_len)?;
    if steps==LIFE_COPY_STEPS {
        // life_sequence compared every byte of both files to this retained
        // snapshot, including destination readback after deleting the source.
        let initial_hash=copy_data[..initial_len].iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619));
        serial::write("ZEROOS_P3_EXT2_GROW_OK FROM=");serial::number(initial_len as u64);
        serial::write(" TO=");serial::number(copy_data.len() as u64);
        serial::write(" PREFIX_FNV32=");serial::number(u64::from(initial_hash));serial::line(" INODE=14 REJECTS=2");
        let hash=copy_data.iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619));
        serial::write("ZEROOS_P3_EXT2_COPY_OK BYTES=");serial::number(copy_data.len() as u64);
        serial::write(" FNV32=");serial::number(u64::from(hash));serial::line(" REJECTS=7 INDEPENDENT=1");
        serial::write("ZEROOS_P3_EXT2_COPY_NAMES_OK SRC=");serial::write(names.0);
        serial::write(" DST=");serial::line(names.1);
        serial::line("ZEROOS_P3_EXT2_DURABLE_GROW_OK FROM=12 TO=24 INODE=14");
        serial::line("ZEROOS_P3_EXT2_DURABLE_COPY_OK BYTES=24 INODE=15 MOVE=1 REJECTS=4");
    }
    write_lifecycle_stage(disk,&stage)
}
fn write_lifecycle_stage<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,stage:&Scratch)->Result<(),Error>{
    // Reject writes outside the specific lifecycle allowlist before any DMA.
    let guard=[0u8;512];
    for lba in [NVME_EXT2_FIRST-1,NVME_EXT2_FIRST,NVME_EXT2_FIRST+2048,NVME_EXT2_FIRST+73,8190]{
        if disk.write_blocks(lba,1,&guard)!=Err(BlockError::Range){return Err(Error::Io);}
    }
    for n in LIFE_WRITE_ORDER{
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==n).ok_or(Error::Format)?;
        disk.write_blocks(NVME_EXT2_FIRST+n,1,&p.bytes).map_err(|_|Error::Io)?;
    }
    disk.flush().map_err(|_|Error::Io)?;
    serial::line("ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11");Ok(())
}
#[inline(never)]
pub(crate) fn reopen_fixture_lifecycle<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage(&mut stage)?;
    verify_lifecycle_disk(disk,part,&stage,b"ZeroOS lifecycle payload")
}
// Cold reopen has no retained user memory or compiled-in test payload.
// Read only the fixed, bounded candidate inode and data sectors after GPT
// admission. Do not mount or follow untrusted ext2 pointers until the
// complete partition matches a canonical image for the extracted bytes.
// Payload authenticity still requires a trusted external digest; this is
// structural admission, not a journal or silent-corruption repair.
#[inline(never)]
pub(crate) fn reopen_fixture_binary_cold<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    const INODE_SIZE_OFFSET:usize=260; // inode 15, i_size, in sector 35
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut data=[0u8;512];
    let count={
        let mut dev=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;
        let mut inode=[0u8;512];
        dev.read_blocks(35,1,&mut inode).map_err(|_|Error::Io)?;
        let size=u32at(&inode,INODE_SIZE_OFFSET) as usize;
        if !(2..=512).contains(&size){return Err(Error::Format);}
        dev.read_blocks(2040,1,&mut data).map_err(|_|Error::Io)?;
        if data[size..].iter().any(|&b|b!=0){return Err(Error::Format);}
        size
    };
    let payload=&data[..count];
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,1)?;
    verify_lifecycle_disk(disk,part,&stage,payload)?;
    let hash=payload.iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619));
    serial::write("ZEROOS_P3_EXT2_BINARY_COLD_OK BYTES=");serial::number(count as u64);
    serial::write(" FNV32=");serial::number(u64::from(hash));serial::line("");
    Ok(())
}
fn verify_lifecycle_disk<Bk:Backend>(disk:&mut Device<Bk>,part:crate::gpt::Partition,stage:&Scratch,payload:&[u8])->Result<(),Error>{
    if !(2..=512).contains(&payload.len()){return Err(Error::Unsupported);}
    compare_disk(disk,Some(stage))?;
    {
        let mut dev=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;
        let plan=fs.free_plan()?;let mut buf=[0u8;512];
        if plan.blocks.iter().any(|&b|b) || plan.inodes.iter().filter(|&&b|b).count()!=43
            || fs.stat_file("hello.bin")!=Ok(5000) || fs.stat_file("work/saved.bin")!=Ok(payload.len() as u64)
            || fs.read_range("work/saved.bin",0,&mut buf)!=Ok(payload.len()) || buf[..payload.len()]!=payload[..]
            || fs.stat_file("work/draft.bin")!=Err(Error::Missing) || fs.stat_file("work/renamed-long.bin")!=Err(Error::Missing){return Err(Error::Format);}
    }
    const HEX:&[u8;16]=b"0123456789abcdef";
    for n in 0..2048u64{
        if !LIFE_WRITE_ORDER.contains(&n){continue;}
        let mut actual=[0u8;512];disk.read_blocks(NVME_EXT2_FIRST+n,1,&mut actual).map_err(|_|Error::Io)?;
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==n).ok_or(Error::Format)?;
        if actual!=p.bytes{return Err(Error::Format);}
        serial::write("ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA=");serial::number(n);serial::write(" HEX=");
        for b in actual{serial::write_byte(HEX[(b>>4) as usize]);serial::write_byte(HEX[(b&15) as usize]);}serial::line("");
    }
    serial::line("ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576");Ok(())
}

// Fixture-only interrupted-commit recovery. No writable mount, physical
// disk admission, journal, or torn-sector repair. The caller must exclusively
// own the exact 1 MiB volume and supply the independently checked final stage.
const LIFE_RECOVERY_FULL:u16=(1u16<<LIFE_WRITE_ORDER.len())-1;
// A data sector can be identical to its original bytes (e.g. all-zero
// binary content). Such a sector is neutral, never evidence of a write.
fn life_recovery_state<Bk:Backend>(disk:&mut Device<Bk>,stage:&Scratch,blocks:u64)->Result<(u16,u16),Error>{
    let g=disk.geometry();
    if g.blocks!=blocks || g.block_bytes!=512 || g.max_transfer<2{return Err(Error::Unsupported);}
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut pair=[0u8;1024];let mut mask=0u16;let mut changed=0u16;
    for lba in (0u64..2048).step_by(2){
        disk.read_blocks(lba,2,&mut pair).map_err(|_|Error::Io)?;
        for j in 0..2usize{
            let n=lba+j as u64;let at=n as usize*512;
            let old=&raw[at..at+512];let got=&pair[j*512..(j+1)*512];
            if let Some(bit)=LIFE_WRITE_ORDER.iter().position(|&x|x==n){
                let new=&stage.pages[..stage.len].iter().find(|p|p.lba==n).ok_or(Error::Format)?.bytes;
                if new.as_slice()==old{
                    if got!=old{return Err(Error::Format);}
                    continue;
                }
                changed|=1u16<<bit;
                if got==new.as_slice(){mask|=1u16<<bit;}
                else if got!=old{return Err(Error::Format);}
            }else if got!=old{return Err(Error::Format);}
        }
    }
    if changed==0{return Err(Error::Format);}
    Ok((mask,changed))
}
fn life_recovery_mask<Bk:Backend>(disk:&mut Device<Bk>,stage:&Scratch)->Result<u16,Error>{
    let (mask,changed)=life_recovery_state(disk,stage,2048)?;
    // Preserve the original exact eleven-changed-sector contract.
    if changed!=LIFE_RECOVERY_FULL{return Err(Error::Format);}
    Ok(mask)
}
// Caller must finish the exact read-only image classification before
// entering this shared write loop. Limit is a diagnostic interruption
// boundary; ordinary recovery always requests all remaining sectors.
fn life_restore_sectors<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,mask:u16,limit:u32)->Result<u16,Error>{
    if mask==0 || mask>=LIFE_RECOVERY_FULL || limit==0 || limit>mask.count_ones(){return Err(Error::Format);}
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut remaining=mask;let mut restored=0;
    for (bit,&lba) in LIFE_WRITE_ORDER.iter().enumerate(){
        if mask&(1u16<<bit)==0{continue;}
        let at=lba as usize*512;
        disk.write_blocks(lba,1,&raw[at..at+512]).map_err(|_|Error::Io)?;
        remaining&=!(1u16<<bit);restored+=1;
        if restored==limit{break;}
    }
    if restored!=limit{return Err(Error::Format);}Ok(remaining)
}
#[inline(never)]
fn life_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,stage:&Scratch)->Result<u16,Error>{
    // Finish the complete read-only scan before issuing any write. Old and
    // complete-new endpoints are preserved; unknown bytes fail closed.
    let mask=life_recovery_mask(disk,stage)?;
    if mask==0 || mask==LIFE_RECOVERY_FULL{return Ok(mask);}
    life_finish_recovery(disk,stage,mask)
}
// Only call immediately after classification in the same exclusive session.
// No intervening mutation or cached read is admitted. Share the same full
// post-flush verification between the fault backend and actual NVMe.
fn life_finish_recovery<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,stage:&Scratch,mask:u16)->Result<u16,Error>{
    if life_restore_sectors(disk,mask,mask.count_ones())?!=0{return Err(Error::Format);}
    disk.flush().map_err(|_|Error::Io)?;
    if life_recovery_mask(disk,stage)?!=0{return Err(Error::Format);}
    Ok(0)
}

// Explicit, private adapter for the already validated disposable ext2 slot.
// Do not turn the generic GPT Volume into a writable device.
struct LifeRecoveryVolume<'a,Bk>{disk:&'a mut Device<Bk>,writes:u16,flushes:u16}
impl<Bk:Backend> Backend for LifeRecoveryVolume<'_,Bk>{
    fn geometry(&self)->Geometry{let mut g=self.disk.geometry();g.blocks=2048;g}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        if count==0 || lba>=2048 || u64::from(count)>2048-lba{return Err(BlockError::Range);}
        self.disk.read_blocks(NVME_EXT2_FIRST+lba,count,dst)
    }
}
impl<Bk:crate::block::WriteBackend> crate::block::WriteBackend for LifeRecoveryVolume<'_,Bk>{
    fn write_raw(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),BlockError>{
        if count!=1 || !LIFE_WRITE_ORDER.contains(&lba){return Err(BlockError::Range);}
        let raw=include_bytes!("../fixtures/ext2-nvme-double.img");let at=lba as usize*512;
        if src!=&raw[at..at+512]{return Err(BlockError::Range);}
        self.writes+=1;
        self.disk.write_blocks(NVME_EXT2_FIRST+lba,1,src)
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{self.flushes+=1;self.disk.flush()}
}
// A separate diagnostic cut-point, not an ordinary successful transaction.
// The actual NVMe backend issues FUA for every one-sector write. Do not
// issue the transaction Flush here; the host terminates the guest process
// after the controller has stopped and DMA is disabled.
#[inline(never)]
pub(crate) fn fixture_recovery_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,count:usize)->Result<(),Error>{
    let mask=match count{1=>1u16,3=>517,5=>31,10=>1023,_=>return Err(Error::Unsupported)};
    if disk.geometry().blocks!=crate::nvme::BLOCKS{return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    compare_disk(disk,None)?;
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage(&mut stage)?;
    for (bit,&lba) in LIFE_WRITE_ORDER.iter().enumerate(){
        if mask&(1u16<<bit)==0{continue;}
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==lba).ok_or(Error::Format)?;
        disk.write_blocks(NVME_EXT2_FIRST+lba,1,&p.bytes).map_err(|_|Error::Io)?;
    }
    serial::write("ZEROOS_P3_EXT2_CUT_FUA WRITES=");serial::number(count as u64);
    serial::write(" MASK=");serial::number(u64::from(mask));serial::line("");Ok(())
}
#[inline(never)]
pub(crate) fn fixture_recovery_rollback<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject_probe:bool)->Result<(),Error>{
    if disk.geometry().blocks!=crate::nvme::BLOCKS{return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage(&mut stage)?;
    let mut volume=Device::new(LifeRecoveryVolume{disk,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let classification=life_recovery_mask(&mut volume,&stage);
    // Negative diagnostic: only the shared classifier's Format rejection
    // is success. A transport/GPT/staging error or valid image is not.
    if reject_probe {
        let adapter=volume.into_inner();
        if classification!=Err(Error::Format) || adapter.writes!=0 || adapter.flushes!=0{return Err(Error::Format);}
        serial::line("ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0");return Ok(());
    }
    let before=classification?;
    // Accept any recognized partial state of this exact fixture, not just
    // the previously tested masks. Neither intact endpoint is an interrupted
    // transaction. Unknown bytes were rejected before any writes.
    if before==0 || before>=LIFE_RECOVERY_FULL{return Err(Error::Format);}
    if life_finish_recovery(&mut volume,&stage,before)?!=0{return Err(Error::Format);}
    let adapter=volume.into_inner();
    if u32::from(adapter.writes)!=before.count_ones() || adapter.flushes!=1{return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=");serial::number(u64::from(before));serial::line(" AFTER=0");Ok(())
}

// A deliberately interrupted rollback uses the same restoration loop,
// but stops after two acknowledged FUA writes without a final Flush.
// It is accepted only from the exact five-write cut image.
#[inline(never)]
pub(crate) fn fixture_recovery_recut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    if disk.geometry().blocks!=crate::nvme::BLOCKS{return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage(&mut stage)?;
    let mut volume=Device::new(LifeRecoveryVolume{disk,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let before=life_recovery_mask(&mut volume,&stage)?;
    if before!=31{return Err(Error::Format);}
    if life_restore_sectors(&mut volume,before,2)?!=28 || life_recovery_mask(&mut volume,&stage)?!=28{return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2");Ok(())
}

// In-guest fault-injecting block backend: represents ONLY whole old/new
// sectors of the exact fixture. No implementation on a hardware backend.
struct LifeRecoveryDisk<'a>{
    stage:&'a Scratch,mask:u16,writes:u16,flushes:u16,
    fail_after:Option<u16>,bad_lba:Option<u64>,fail_read:bool,
    fail_flush:bool,bad_readback:bool,
}
impl<'a> LifeRecoveryDisk<'a>{
    fn new(stage:&'a Scratch,mask:u16)->Self{
        Self{stage,mask,writes:0,flushes:0,fail_after:None,bad_lba:None,fail_read:false,fail_flush:false,bad_readback:false}
    }
}
impl Backend for LifeRecoveryDisk<'_>{
    fn geometry(&self)->Geometry{Geometry{blocks:2048,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        if count==0 || count>2 || lba>=2048 || u64::from(count)>2048-lba || dst.len()!=count as usize*512{return Err(BlockError::Range);}
        if self.fail_read && lba+u64::from(count)==2048{return Err(BlockError::Io);}
        let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
        for j in 0..count as usize{
            let n=lba+j as u64;let at=n as usize*512;let old=&raw[at..at+512];
            let bit=LIFE_WRITE_ORDER.iter().position(|&x|x==n);
            let new=if bit.is_some(){Some(&self.stage.pages[..self.stage.len].iter().find(|p|p.lba==n).ok_or(BlockError::Io)?.bytes)}else{None};
            let out=&mut dst[j*512..(j+1)*512];
            match (bit,new){
                (Some(k),Some(bytes)) if self.mask&(1u16<<k)!=0=>out.copy_from_slice(bytes),
                _=>out.copy_from_slice(old),
            }
            if self.bad_lba==Some(n) || (self.bad_readback && self.flushes!=0 && n==2047){
                out[0]=(0..=255u8).find(|&v|v!=old[0] && new.is_none_or(|b|v!=b[0])).ok_or(BlockError::Io)?;
            }
        }
        Ok(())
    }
}
impl crate::block::WriteBackend for LifeRecoveryDisk<'_>{
    fn write_raw(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),BlockError>{
        let bit=LIFE_WRITE_ORDER.iter().position(|&n|n==lba).ok_or(BlockError::Range)?;
        let raw=include_bytes!("../fixtures/ext2-nvme-double.img");let at=lba as usize*512;
        if count!=1 || src!=&raw[at..at+512] || self.mask&(1u16<<bit)==0{return Err(BlockError::Range);}
        if self.fail_after==Some(self.writes){return Err(BlockError::Io);}
        self.mask&=!(1u16<<bit);self.writes+=1;Ok(())
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{
        self.flushes+=1;if self.fail_flush{Err(BlockError::Io)}else{Ok(())}
    }
}
// Logical test device: ext2 [0,2048), private intent header and data after
// it. These are NOT physical NVMe LBAs. Mapping/authority is a separate
// qualification task; the existing NVMe allowlists remain unchanged.
const BINARY_INTENT_HEADER:u64=2048;
const BINARY_INTENT_DATA:u64=2049;
const BINARY_INTENT_BLOCKS:u64=2050;
const BINARY_INTENT_MAGIC:&[u8;8]=b"ZOSBINJ1";
fn binary_intent_header(payload:&[u8])->Result<([u8;512],[u8;512]),Error>{
    if !(2..=512).contains(&payload.len()){return Err(Error::Unsupported);}
    let mut header=[0u8;512];let mut data=[0u8;512];
    data[..payload.len()].copy_from_slice(payload);
    header[..8].copy_from_slice(BINARY_INTENT_MAGIC);
    header[8..10].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    header[12..16].copy_from_slice(&crate::gpt::crc32(&data).to_le_bytes());
    let crc=crate::gpt::crc32(&header[..16]);
    header[16..20].copy_from_slice(&crc.to_le_bytes());
    Ok((header,data))
}
fn binary_intent_geometry<Bk:Backend>(disk:&Device<Bk>)->Result<(),Error>{
    let g=disk.geometry();
    if g.blocks!=BINARY_INTENT_BLOCKS || g.block_bytes!=512 || g.max_transfer<2{return Err(Error::Unsupported);}
    Ok(())
}
fn binary_intent_read<Bk:Backend>(disk:&mut Device<Bk>,data:&mut [u8;512])->Result<Option<usize>,Error>{
    binary_intent_geometry(disk)?;
    let mut header=[0u8;512];
    disk.read_blocks(BINARY_INTENT_HEADER,1,&mut header).map_err(|_|Error::Io)?;
    // An unpublished or already invalidated header grants no write authority.
    // Orphan data is ignored, not interpreted as an interrupted transaction.
    if header==[0;512]{return Ok(None);}
    if &header[..8]!=BINARY_INTENT_MAGIC || header[10..12]!=[0;2] || header[20..].iter().any(|&b|b!=0)
        || u32at(&header,16)!=crate::gpt::crc32(&header[..16]){return Err(Error::Format);}
    let len=u16::from_le_bytes([header[8],header[9]]) as usize;
    if !(2..=512).contains(&len){return Err(Error::Format);}
    disk.read_blocks(BINARY_INTENT_DATA,1,data).map_err(|_|Error::Io)?;
    if data[len..].iter().any(|&b|b!=0) || u32at(&header,12)!=crate::gpt::crc32(data){return Err(Error::Format);}
    Ok(Some(len))
}
#[inline(never)]
fn binary_intent_prepare<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,payload:&[u8])->Result<(),Error>{
    binary_intent_geometry(disk)?;
    let (header,data)=binary_intent_header(payload)?;
    let mut existing=[0u8;512];
    if binary_intent_read(disk,&mut existing)?.is_some(){return Err(Error::Format);}
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,1)?;
    if life_recovery_state(disk,&stage,BINARY_INTENT_BLOCKS)?.0!=0{return Err(Error::Format);}
    // Persist payload first, then publish the checksummed header. No ext2
    // write may start before both flushes and verification of the record.
    disk.write_blocks(BINARY_INTENT_DATA,1,&data).map_err(|_|Error::Io)?;
    disk.flush().map_err(|_|Error::Io)?;
    disk.write_blocks(BINARY_INTENT_HEADER,1,&header).map_err(|_|Error::Io)?;
    disk.flush().map_err(|_|Error::Io)?;
    if binary_intent_read(disk,&mut existing)?!=Some(payload.len()) || existing!=data{return Err(Error::Format);}
    Ok(())
}
#[inline(never)]
fn binary_intent_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<Option<(u16,u16)>,Error>{
    let mut payload=[0u8;512];
    let Some(len)=binary_intent_read(disk,&mut payload)? else{return Ok(None);};
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,&payload[..len],1)?;
    let (before,changed)=life_recovery_state(disk,&stage,BINARY_INTENT_BLOCKS)?;
    let after=if before==changed{changed}else{0};
    // Preserve either endpoint. Only a recognized mixed state is rolled back.
    // No writes occur before the entire volume and intent are classified.
    if before!=after && life_restore_sectors(disk,before,before.count_ones())?!=0{return Err(Error::Format);}
    disk.flush().map_err(|_|Error::Io)?;
    if life_recovery_state(disk,&stage,BINARY_INTENT_BLOCKS)?!=(after,changed){return Err(Error::Format);}
    // Invalidate only after a flushed, verified endpoint. A crash between
    // these two wipes leaves an inert orphan, not a new active intent.
    let zero=[0u8;512];
    disk.write_blocks(BINARY_INTENT_HEADER,1,&zero).map_err(|_|Error::Io)?;
    disk.flush().map_err(|_|Error::Io)?;
    disk.write_blocks(BINARY_INTENT_DATA,1,&zero).map_err(|_|Error::Io)?;
    disk.flush().map_err(|_|Error::Io)?;
    let mut empty=[0xa5u8;1024];
    disk.read_blocks(BINARY_INTENT_HEADER,2,&mut empty).map_err(|_|Error::Io)?;
    if empty!=[0;1024]{return Err(Error::Format);}
    Ok(Some((before,after)))
}
// Private diagnostic journal in the verified GPT fixture gap. Do not
// expose these LBAs through a generic writable GPT volume.
const INTENT_NVME_HEADER:u64=8128;
const INTENT_NVME_DATA:u64=8129;
pub(crate) fn fixture_intent_write_allowed(lba:u64)->bool{
    lba==INTENT_NVME_HEADER || lba==INTENT_NVME_DATA || fixture_life_write_allowed(lba)
}
struct IntentNvmeVolume<'a,Bk>{disk:&'a mut Device<Bk>,cut:bool,reject_only:bool,writes:u16,flushes:u16}
impl<Bk:Backend> Backend for IntentNvmeVolume<'_,Bk>{
    fn geometry(&self)->Geometry{let mut g=self.disk.geometry();g.blocks=BINARY_INTENT_BLOCKS;g}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        let physical=if lba<2048 && count!=0 && u64::from(count)<=2048-lba{NVME_EXT2_FIRST+lba}
            else if lba>=BINARY_INTENT_HEADER && lba<BINARY_INTENT_BLOCKS && count!=0 && u64::from(count)<=BINARY_INTENT_BLOCKS-lba{INTENT_NVME_HEADER+lba-BINARY_INTENT_HEADER}
            else{return Err(BlockError::Range);};
        self.disk.read_blocks(physical,count,dst)
    }
}
impl<Bk:crate::block::WriteBackend> crate::block::WriteBackend for IntentNvmeVolume<'_,Bk>{
    fn write_raw(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),BlockError>{
        // Negative diagnostic must be read-only even on an accidental
        // valid input: attempting to modify it is an I/O failure, not PASS.
        if self.reject_only || count!=1 || src.len()!=512{return Err(BlockError::Range);}
        let physical=if lba==BINARY_INTENT_HEADER{INTENT_NVME_HEADER}
            else if lba==BINARY_INTENT_DATA{INTENT_NVME_DATA}
            else if LIFE_WRITE_ORDER.contains(&lba){
                let raw=include_bytes!("../fixtures/ext2-nvme-double.img");let at=lba as usize*512;
                if !self.cut && src!=&raw[at..at+512]{return Err(BlockError::Range);}
                NVME_EXT2_FIRST+lba
            }else{return Err(BlockError::Range);};
        if !self.cut && lba>=2048 && src!=[0;512]{return Err(BlockError::Range);}
        self.disk.write_blocks(physical,1,src)?;self.writes+=1;Ok(())
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{if self.reject_only{return Err(BlockError::Range);}self.disk.flush()?;self.flushes+=1;Ok(())}
}
fn intent_nvme_admit<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    if disk.geometry().blocks!=crate::nvme::BLOCKS{return Err(Error::Unsupported);}
    crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    Ok(())
}
#[inline(never)]
pub(crate) fn fixture_binary_intent_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,count:usize)->Result<(),Error>{
    if !matches!(count,0|5|11){return Err(Error::Unsupported);}
    intent_nvme_admit(disk)?;
    let mut volume=Device::new(IntentNvmeVolume{disk,cut:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let mut empty=[0xa5u8;1024];
    volume.read_blocks(BINARY_INTENT_HEADER,2,&mut empty).map_err(|_|Error::Io)?;
    if empty!=[0;1024]{return Err(Error::Format);}
    let mut data=[0u8;404];
    for (i,b) in data[..193].iter_mut().enumerate(){*b=7u8.wrapping_add((i as u8).wrapping_mul(29));}
    for (i,b) in data[193..].iter_mut().enumerate(){*b=203u8.wrapping_add((i as u8).wrapping_mul(17));}
    binary_intent_prepare(&mut volume,&data)?;
    serial::line("ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404");
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,&data,193)?;
    for &lba in &LIFE_WRITE_ORDER[..count]{
        let p=stage.pages[..stage.len].iter().find(|p|p.lba==lba).ok_or(Error::Format)?;
        volume.write_blocks(lba,1,&p.bytes).map_err(|_|Error::Io)?;
    }
    let adapter=volume.into_inner();
    if usize::from(adapter.writes)!=count+2 || adapter.flushes!=2{return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=");serial::number((1u64<<count)-1);
    serial::write(" WRITES=");serial::number((count+2) as u64);serial::line(" FLUSHES=2");Ok(())
}
#[inline(never)]
pub(crate) fn fixture_binary_intent_rollback<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject_probe:bool)->Result<(),Error>{
    intent_nvme_admit(disk)?;
    let mut volume=Device::new(IntentNvmeVolume{disk,cut:false,reject_only:reject_probe,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let result=binary_intent_recover(&mut volume);
    let adapter=volume.into_inner();
    if reject_probe{
        if result!=Err(Error::Format) || adapter.writes!=0 || adapter.flushes!=0{return Err(Error::Format);}
        serial::line("ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0");return Ok(());
    }
    let (before,after)=result?.ok_or(Error::Format)?;
    let writes=match (before,after){
        (0,0)|(2047,2047)=>2,
        (31,0)=>7,
        _=>return Err(Error::Format),
    };
    if adapter.writes!=writes || adapter.flushes!=3{return Err(Error::Format);}
    serial::write("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=");serial::number(u64::from(before));
    serial::write(" AFTER=");serial::number(u64::from(after));serial::write(" WRITES=");
    serial::number(u64::from(writes));serial::line(" FLUSHES=3");Ok(())
}
// In-guest model of persisted whole sectors, with a genuine block-device
// interface for the intent and rollback. No physical or NVMe writes here.
struct BinaryIntentDisk<'a>{volume:LifeRecoveryDisk<'a>,header:[u8;512],data:[u8;512],journal_writes:u16}
impl<'a> BinaryIntentDisk<'a>{
    fn new(stage:&'a Scratch)->Self{Self{volume:LifeRecoveryDisk::new(stage,0),header:[0;512],data:[0;512],journal_writes:0}}
    fn restart(&mut self,mask:u16){
        self.volume.mask=mask;self.volume.writes=0;self.volume.flushes=0;self.journal_writes=0;
    }
}
impl Backend for BinaryIntentDisk<'_>{
    fn geometry(&self)->Geometry{Geometry{blocks:BINARY_INTENT_BLOCKS,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut[u8])->Result<(),BlockError>{
        if lba<2048{return self.volume.read_raw(lba,count,dst);}
        match (lba,count,dst.len()){
            (BINARY_INTENT_HEADER,1,512)=>dst.copy_from_slice(&self.header),
            (BINARY_INTENT_DATA,1,512)=>dst.copy_from_slice(&self.data),
            (BINARY_INTENT_HEADER,2,1024)=>{dst[..512].copy_from_slice(&self.header);dst[512..].copy_from_slice(&self.data);}
            _=>return Err(BlockError::Range),
        }
        Ok(())
    }
}
impl crate::block::WriteBackend for BinaryIntentDisk<'_>{
    fn write_raw(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),BlockError>{
        if lba<2048{return self.volume.write_raw(lba,count,src);}
        if count!=1 || src.len()!=512{return Err(BlockError::Range);}
        match lba{
            BINARY_INTENT_HEADER=>self.header.copy_from_slice(src),
            BINARY_INTENT_DATA=>self.data.copy_from_slice(src),
            _=>return Err(BlockError::Range),
        }
        self.journal_writes+=1;Ok(())
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{self.volume.flush_raw()}
}
#[inline(never)]
fn binary_intent_probe()->Result<(),Error>{
    let mut data=[0u8;512];
    for case in 0..3{
        let len=match case{0=>2,1=>512,_=>404};
        if case==2{for (i,b) in data[..len].iter_mut().enumerate(){*b=(i*17+93) as u8;}}
        let payload=&data[..len];
        let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,1)?;
        let changed=if case==2{LIFE_RECOVERY_FULL}else{LIFE_RECOVERY_FULL&!(1<<1)};
        for before in [0,changed&0x555,changed]{
            let mut disk=Device::new(BinaryIntentDisk::new(&stage)).map_err(|_|Error::Io)?;
            binary_intent_prepare(&mut disk,payload)?;
            let mut d=disk.into_inner();
            if d.journal_writes!=2 || d.volume.flushes!=2 || d.volume.writes!=0{return Err(Error::Format);}
            d.restart(before); // controlled persisted subset, not actual NVMe
            let mut disk=Device::new(d).map_err(|_|Error::Io)?;
            let after=if before==changed{changed}else{0};
            if binary_intent_recover(&mut disk)?!=Some((before,after)){return Err(Error::Format);}
            let d=disk.into_inner();
            if d.volume.mask!=after || u32::from(d.volume.writes)!=(before^after).count_ones()
                || d.volume.flushes!=3 || d.journal_writes!=2 || d.header!=[0;512] || d.data!=[0;512]{return Err(Error::Format);}
        }
    }
    let payload=&data[..404];let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,payload,1)?;
    let (header,bytes)=binary_intent_header(payload)?;
    // Corrupt header, payload, or a late non-transaction sector: no writes,
    // no flushes, and the original active record remains available.
    for case in 0..3{
        let mut d=BinaryIntentDisk::new(&stage);d.restart(31);d.header=header;d.data=bytes;
        match case{0=>d.header[16]^=1,1=>d.data[0]^=1,_=>d.volume.bad_lba=Some(2047)}
        let old_header=d.header;let old_data=d.data;
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        if binary_intent_recover(&mut disk)!=Err(Error::Format){return Err(Error::Format);}
        let d=disk.into_inner();
        if d.volume.mask!=31 || d.volume.writes!=0 || d.volume.flushes!=0 || d.journal_writes!=0 || d.header!=old_header || d.data!=old_data{return Err(Error::Format);}
    }
    // Flush failure or late readback mismatch must keep the active record.
    // Reopen the already restored base and finish cleanup on retry.
    for readback in [false,true]{
        let mut d=BinaryIntentDisk::new(&stage);d.restart(31);d.header=header;d.data=bytes;
        d.volume.fail_flush=!readback;d.volume.bad_readback=readback;
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        let expected=if readback{Error::Format}else{Error::Io};
        if binary_intent_recover(&mut disk)!=Err(expected){return Err(Error::Format);}
        let mut d=disk.into_inner();
        if d.volume.mask!=0 || d.journal_writes!=0 || d.header!=header || d.data!=bytes{return Err(Error::Format);}
        d.volume.fail_flush=false;d.volume.bad_readback=false;d.restart(0);
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        if binary_intent_recover(&mut disk)?!=Some((0,0)){return Err(Error::Format);}
        let d=disk.into_inner();
        if d.volume.writes!=0 || d.journal_writes!=2 || d.header!=[0;512] || d.data!=[0;512]{return Err(Error::Format);}
    }
    // Crash before publication or after invalidation: orphan bytes alone
    // are not an intent; do not even read or mutate the filesystem.
    let mut d=BinaryIntentDisk::new(&stage);d.data=bytes;d.volume.fail_read=true;
    let mut disk=Device::new(d).map_err(|_|Error::Io)?;
    if binary_intent_recover(&mut disk)?!=None{return Err(Error::Format);}
    let d=disk.into_inner();
    if d.journal_writes!=0 || d.volume.writes!=0 || d.volume.flushes!=0 || d.data!=bytes{return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1");Ok(())
}
#[inline(never)]
fn life_recovery_probe()->Result<(),Error>{
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage(&mut stage)?;
    // Every sequential commit boundary plus two non-prefix persisted sets.
    for mask in (0..=LIFE_WRITE_ORDER.len()).map(|n|(1u16<<n)-1).chain([0x555u16,0x2aau16]){
        let mut disk=Device::new(LifeRecoveryDisk::new(&stage,mask)).map_err(|_|Error::Io)?;
        let endpoint=mask==0 || mask==LIFE_RECOVERY_FULL;
        let expected=if endpoint{mask}else{0};
        if life_recover(&mut disk,&stage)?!=expected{return Err(Error::Format);}
        let d=disk.into_inner();
        if d.mask!=expected || u32::from(d.writes)!=if endpoint{0}else{mask.count_ones()} || d.flushes!=if endpoint{0}else{1}{return Err(Error::Format);}
    }
    // Fail before each of ten rollback writes, then retry from that partially
    // reverted state. No successful result or flush before the injected error.
    let partial=LIFE_RECOVERY_FULL-1;
    for cut in 0..10u16{
        let mut d=LifeRecoveryDisk::new(&stage,partial);d.fail_after=Some(cut);
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        if life_recover(&mut disk,&stage)!=Err(Error::Io){return Err(Error::Format);}
        let mut d=disk.into_inner();
        if d.writes!=cut || d.flushes!=0 || d.mask&!partial!=0 || d.mask.count_ones()!=10-u32::from(cut){return Err(Error::Format);}
        d.fail_after=None;
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        if life_recover(&mut disk,&stage)?!=0{return Err(Error::Format);}
        let d=disk.into_inner();if d.mask!=0 || d.writes!=10 || d.flushes!=1{return Err(Error::Format);}
    }
    // Unknown bytes inside/outside the allowlist and a late read failure.
    for case in 0..3{
        let mut d=LifeRecoveryDisk::new(&stage,partial);
        if case==0{d.bad_lba=Some(LIFE_WRITE_ORDER[1]);}
        else if case==1{d.bad_lba=Some(2047);}else{d.fail_read=true;}
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        let expected=if case==2{Error::Io}else{Error::Format};
        if life_recover(&mut disk,&stage)!=Err(expected){return Err(Error::Format);}
        let d=disk.into_inner();if d.mask!=partial || d.writes!=0 || d.flushes!=0{return Err(Error::Format);}
    }
    // Fail closed on flush error and post-flush readback mismatch. These
    // simulated failures do not establish physical persistence semantics.
    for bad_readback in [false,true]{
        let mut d=LifeRecoveryDisk::new(&stage,partial);d.fail_flush=!bad_readback;d.bad_readback=bad_readback;
        let mut disk=Device::new(d).map_err(|_|Error::Io)?;
        let expected=if bad_readback{Error::Format}else{Error::Io};
        if life_recover(&mut disk,&stage)!=Err(expected){return Err(Error::Format);}
        let d=disk.into_inner();if d.mask!=0 || d.writes!=10 || d.flushes!=1{return Err(Error::Format);}
    }
    serial::line("ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1");Ok(())
}
fn staged_write_probe()->Result<(),Error>{
    let mut scratch=Scratch::new(STAGE_SECTORS);let mut payload=[0u8;3500];
    for (i,b) in payload.iter_mut().enumerate(){*b=(i*17+3) as u8;}
    // Capacity exhaustion and invalid gaps must leave no staged changes.
    if scratch.stage_direct(11,5000,&[0;16384])!=Err(Error::Full) || scratch.len!=0{return Err(Error::Format);}
    if scratch.stage_direct(11,5001,&[1])!=Err(Error::Unsupported) || scratch.len!=0{return Err(Error::Format);}
    // Force exhaustion after two sectors were staged, not just before mutation.
    scratch.limit=2;
    if scratch.stage_direct(11,4990,&payload)!=Err(Error::Full) || scratch.len!=0{return Err(Error::Format);}
    {let mut d=Device::new(&mut scratch).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;if fs.stat_file("hello.bin")!=Ok(5000){return Err(Error::Format);}}
    scratch.limit=STAGE_SECTORS;
    // Standalone overwrite crossing a physical block boundary, no allocation.
    scratch.stage_direct(11,4090,&payload[..24])?;
    {let mut d=Device::new(&mut scratch).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        let mut buf=[0u8;26];
        if fs.stat_file("hello.bin")!=Ok(5000) || fs.free_plan()?.blocks.iter().filter(|&&b|b).count()!=2 || fs.read_range("hello.bin",4089,&mut buf)!=Ok(26)
            || buf[0]!=(4089u32*37+19) as u8 || buf[1..25]!=payload[..24] || buf[25]!=(4114u32*37+19) as u8{return Err(Error::Format);}
    }
    scratch.len=0;
    scratch.stage_direct(11,4990,&payload)?;
    {let mut d=Device::new(&mut scratch).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        if fs.stat_file("hello.bin")!=Ok(8490) || fs.inode(11)?.blocks[..3]!=[7,9,254]{return Err(Error::Format);}
        let mut buf=[0u8;512];let mut pos=0usize;
        while pos<8490{let n=fs.read_range("hello.bin",pos as u64,&mut buf)?;if n!=(8490-pos).min(512){return Err(Error::Format);}
            for (j,&b) in buf[..n].iter().enumerate(){let k=pos+j;let want=if k<4990{(k*37+19) as u8}else{payload[k-4990]};if b!=want{return Err(Error::Format);}}pos+=n;}
        if fs.read_range("hello.bin",8490,&mut buf)!=Ok(0){return Err(Error::Format);}
    }
    // Drop overlay and read original again; no persistent mutation.
    let mut d=Device::new(DoubleFixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
    if fs.stat_file("hello.bin")!=Ok(5000) || fs.free_plan()?.blocks.iter().filter(|&&b|b).count()!=2{return Err(Error::Format);}
    Ok(())
}

// Exercise actual bitmap-derived planning, including atomic ENOSPC in scratch.
fn allocation_probe<Bk:Backend>(fs:&mut Ext2<'_,Bk>)->Result<(),Error>{
    let mut p=fs.free_plan()?;let original=p;
    if p.blocks.iter().filter(|&&b|b).count()!=2 || p.inodes.iter().filter(|&&b|b).count()!=45 || p.reserved!=0{return Err(Error::Format);}
    if p.reserve(3,true)!=Err(Error::Full) || p!=original{return Err(Error::Format);}
    if p.reserve(9,true)!=Err(Error::Unsupported) || p!=original{return Err(Error::Format);}
    if p.reserve(0,false)!=Err(Error::Unsupported) || p!=original{return Err(Error::Format);}
    let a=p.reserve(1,true)?;let b=p.reserve(1,true)?;
    if a.blocks[0]!=254 || b.blocks[0]!=255 || a.inode!=Some(14) || b.inode!=Some(15){return Err(Error::Format);}
    let exhausted=p;
    if p.reserve(1,true)!=Err(Error::Full) || p!=exhausted{return Err(Error::Format);}
    for _ in 0..43{p.reserve(0,true)?;}
    let exhausted=p;
    if p.reserve(0,true)!=Err(Error::Full) || p!=exhausted{return Err(Error::Format);}
    let mut reserved=original;reserved.reserved=1;let before=reserved;
    if reserved.reserve(2,true)!=Err(Error::Full) || reserved!=before{return Err(Error::Format);}
    if reserved.reserve(1,false)?.blocks[0]!=254{return Err(Error::Format);}
    // A failed inode allocation must not consume otherwise available blocks.
    let mut no_inode=original;no_inode.inodes.fill(false);let before=no_inode;
    if no_inode.reserve(1,true)!=Err(Error::Full) || no_inode!=before{return Err(Error::Format);}
    // Re-read the on-disk bitmap; all reservations above existed only in RAM.
    if fs.free_plan()?!=original{return Err(Error::Format);}Ok(())
}
fn double_test()->Result<(),Error>{
    let mut dev=Device::new(DoubleFixture{fault:0}).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut dev)?;double_probe(&mut fs)?;
    for fault in 1..=8{let mut dev=Device::new(DoubleFixture{fault}).map_err(|_|Error::Io)?;if let Ok(mut fs)=Ext2::mount(&mut dev){if fs.stat_file("games/data/double.bin").is_ok(){return Err(Error::Format);}}}
    serial::line("ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8");
    fs.audit_ownership()?;
    for fault in 9..=12{let mut dev=Device::new(DoubleFixture{fault}).map_err(|_|Error::Io)?;
        let mut bad=Ext2::mount(&mut dev)?;if bad.audit_ownership().is_ok(){return Err(Error::Format);}}
    serial::line("ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4");
    fs.audit_backup_metadata()?;
    for fault in 13..=18{let mut dev=Device::new(DoubleFixture{fault}).map_err(|_|Error::Io)?;
        let mut bad=Ext2::mount(&mut dev)?;
        let result=if fault==13{bad.audit_ownership()}else{bad.audit_backup_metadata()};
        if result.is_ok(){return Err(Error::Format);}}
    serial::line("ZEROOS_P3_EXT2_METADATA_OK CASES=6");
    allocation_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45");
    staged_write_probe()?;serial::line("ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1");lifecycle::probe()?;life_recovery_probe()?;binary_intent_probe()?;lifecycle::namespace_probe()?;sector_journal::probe()?;Ok(())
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
        serial::line("ZEROOS_P3_EXT2_REJECT_OK CASES=6");indirect_test()?;groups_test()?;nested_test()?;multidirectory_test()?;bulk_reject_test()?;sparse_test()?;double_test()?;Ok(())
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
    double_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5");
    fs.audit_ownership()?;
    serial::line("ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64");
    fs.audit_backup_metadata()?;
    serial::line("ZEROOS_P3_EXT2_NVME_METADATA_OK");
    allocation_probe(&mut fs)?;
    serial::line("ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45");
    Ok(())
}
