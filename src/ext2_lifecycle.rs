//! Bounded namespace staging on an admitted read backend.
//! Persistent authority is separate; no general writable mount is exposed.
use super::*;
use crate::vfs::Mutation;

fn put16(b:&mut [u8],o:usize,v:u16){b[o..o+2].copy_from_slice(&v.to_le_bytes());}
fn put32(b:&mut [u8],o:usize,v:u32){b[o..o+4].copy_from_slice(&v.to_le_bytes());}
fn name_ok(name:&str)->bool{name.len()<=64 && !name.contains('/') && crate::vfs::valid_relative(name)}
fn need(name:usize)->usize{(8+name+3)&!3}
fn entry(buf:&mut [u8],at:usize,len:usize,ino:u32,kind:u8,name:&str){
    buf[at..at+len].fill(0);put32(buf,at,ino);put16(buf,at+4,len as u16);
    buf[at+6]=name.len() as u8;buf[at+7]=kind;buf[at+8..at+8+name.len()].copy_from_slice(name.as_bytes());
}
fn find(buf:&[u8;4096],name:&str)->Result<Option<(usize,Option<usize>,u32,u8)>,Error>{
    let mut at=0;let mut prev=None;let mut result=None;
    while at<buf.len(){
        if buf.len()-at<8{return Err(Error::Format);}
        let len=u16at(buf,at+4) as usize;let n=buf[at+6] as usize;
        if len<8 || len%4!=0 || len>buf.len()-at || n>len-8{return Err(Error::Format);}
        let ino=u32at(buf,at);
        if ino!=0 && &buf[at+8..at+8+n]==name.as_bytes(){
            if result.is_some(){return Err(Error::Format);}result=Some((at,prev,ino,buf[at+7]));
        }
        prev=Some(at);at+=len;
    }Ok(result)
}
fn insert(buf:&mut [u8;4096],name:&str,ino:u32,kind:u8)->Result<(),Error>{
    if !name_ok(name){return Err(Error::Path);}if find(buf,name)?.is_some(){return Err(Error::Unsupported);}
    let mut at=0;let required=need(name.len());
    while at<buf.len(){
        let len=u16at(buf,at+4) as usize;
        if u32at(buf,at)==0 && len>=required{entry(buf,at,len,ino,kind,name);return Ok(());}
        let used=need(buf[at+6] as usize);
        if u32at(buf,at)!=0 && len>=used+required{
            put16(buf,at+4,used as u16);entry(buf,at+used,len-used,ino,kind,name);return Ok(());
        }at+=len;
    }Err(Error::Full)
}
fn remove(buf:&mut [u8;4096],name:&str)->Result<(u32,u8),Error>{
    if !name_ok(name){return Err(Error::Path);}
    let (at,prev,ino,kind)=find(buf,name)?.ok_or(Error::Missing)?;let len=u16at(buf,at+4) as usize;
    buf[at..at+len].fill(0);
    if let Some(p)=prev{let old=u16at(buf,p+4) as usize;put16(buf,p+4,(old+len) as u16);}else{put16(buf,at+4,len as u16);}
    Ok((ino,kind))
}
#[derive(Clone,Copy)]
struct Layout{groups:[Group;MAX_GROUPS],count:usize,bpg:u32,ipg:u32}
impl Layout{
    fn inode(self,n:u32)->u64{let g=self.groups[((n-1)/self.ipg) as usize];u64::from(g.it)*B+u64::from((n-1)%self.ipg)*128}
}
impl<S:Backend> Scratch<S>{
    fn life_read(&mut self,off:u64,buf:&mut [u8])->Result<(),Error>{let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;read(&mut d,off,buf)}
    fn life_layout(&mut self,parent:u32)->Result<(Layout,Inode,FreePlan),Error>{
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;
        let p=fs.inode(parent)?;if p.mode!=0x4000 || p.used!=1{return Err(Error::Unsupported);}
        Ok((Layout{groups:fs.groups,count:((fs.blocks-1)/fs.bpg+1) as usize,bpg:fs.bpg,ipg:fs.ipg},p,fs.free_plan()?))
    }
    fn life_check(&mut self)->Result<FreePlan,Error>{
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()
    }
    fn life_block(&mut self,block:u32,new:&[u8;4096])->Result<(),Error>{
        let mut old=[0u8;512];for k in 0..8{let off=u64::from(block)*B+(k*512) as u64;
            self.life_read(off,&mut old)?;if old[..]!=new[k*512..(k+1)*512]{self.patch(off,&new[k*512..(k+1)*512])?;}}
        Ok(())
    }
    fn life_count(&mut self,l:Layout,group:usize,field:u64,delta:i32,super_field:Option<u64>)->Result<(),Error>{
        let rel=group as u64*32+field;let mut raw=[0u8;2];self.life_read(B+rel,&mut raw)?;
        let v=u16::try_from(i32::from(u16::from_le_bytes(raw))+delta).map_err(|_|Error::Format)?;
        for g in &l.groups[..l.count]{self.patch(u64::from(g.start+1)*B+rel,&v.to_le_bytes())?;}
        if let Some(field)=super_field{
            let mut raw=[0u8;4];self.life_read(1024+field,&mut raw)?;
            let v=u32::try_from(i64::from(u32::from_le_bytes(raw))+i64::from(delta)).map_err(|_|Error::Format)?;
            for g in &l.groups[..l.count]{let sb=if g.start==0{1024}else{u64::from(g.start)*B};self.patch(sb+field,&v.to_le_bytes())?;}
        }Ok(())
    }
    fn life_bit(&mut self,l:Layout,n:u32,inode:bool,allocate:bool)->Result<(),Error>{
        let (gi,local)=if inode{(((n-1)/l.ipg) as usize,(n-1)%l.ipg)}else{((n/l.bpg) as usize,n%l.bpg)};
        let g=l.groups[gi];let block=if inode{g.ib}else{g.bb};let off=u64::from(block)*B+u64::from(local/8);
        let mut b=[0u8;1];self.life_read(off,&mut b)?;let mask=1u8<<(local%8);
        if (b[0]&mask!=0)==allocate{return Err(Error::Format);}
        if allocate{b[0]|=mask;}else{b[0]&=!mask;}self.patch(off,&b)?;
        self.life_count(l,gi,if inode{14}else{12},if allocate{-1}else{1},Some(if inode{16}else{12}))
    }
    fn life_links(&mut self,l:Layout,n:u32,links:u16)->Result<(),Error>{self.patch(l.inode(n)+26,&links.to_le_bytes())}
    // One existing directory block; regular files <=4KiB; no hardlinks or replacements.
    fn life_create(&mut self,parent:u32,name:&str,directory:bool,data:&[u8])->Result<u32,Error>{
        if !name_ok(name){return Err(Error::Path);}if data.len()>4096 || directory && !data.is_empty(){return Err(Error::Unsupported);}
        let (l,p,mut plan)=self.life_layout(parent)?;
        let mut buf=[0u8;4096];self.life_read(u64::from(p.blocks[0])*B,&mut buf)?;
        let count=if directory || !data.is_empty(){1}else{0};let a=plan.reserve(count,true)?;let ino=a.inode.ok_or(Error::Format)?;
        insert(&mut buf,name,ino,if directory{2}else{1})?;
        // Stage data before publishing metadata, all still in RAM.
        if count==1{let mut body=[0u8;4096];if directory{entry(&mut body,0,12,ino,2,".");entry(&mut body,12,4084,parent,2,"..");}else{body[..data.len()].copy_from_slice(data);}
            self.life_block(a.blocks[0],&body)?;self.life_bit(l,a.blocks[0],false,true)?;}
        let mut raw=[0u8;128];put16(&mut raw,0,if directory{0x41ed}else{0x81a4});put32(&mut raw,4,if directory{4096}else{data.len() as u32});
        for off in [8,12,16]{put32(&mut raw,off,1700000000);}put16(&mut raw,26,if directory{2}else{1});put32(&mut raw,28,(count as u32)*8);put32(&mut raw,40,a.blocks[0]);
        self.patch(l.inode(ino),&raw)?;self.life_bit(l,ino,true,true)?;
        if directory{self.life_links(l,parent,p.links.checked_add(1).ok_or(Error::Format)?)?;self.life_count(l,((ino-1)/l.ipg) as usize,16,1,None)?;}
        self.life_block(p.blocks[0],&buf)?;if self.life_check()?!=plan{return Err(Error::Format);}Ok(ino)
    }
    // Copy bytes from the staged filesystem, not the original syscall payload.
    // The destination is newly allocated, never a hardlink or an overwrite.
    // The caller owns the scratch transaction and discards it on failure.
    #[inline(never)]
    fn life_copy(&mut self,source:&str,parent:u32,destination:&str)->Result<u32,Error>{
        if !name_ok(destination){return Err(Error::Path);}
        let mut bytes=[0u8;4096];
        let count={
            let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;
            let mut fs=Ext2::mount(&mut d)?;
            let size=fs.stat_file(source)?;
            if size>bytes.len() as u64{return Err(Error::Unsupported);}
            let count=size as usize;
            if fs.read_range(source,0,&mut bytes[..count])?!=count{return Err(Error::Format);}
            count
        };
        self.life_create(parent,destination,false,&bytes[..count])
    }
    fn life_rename(&mut self,parent:u32,old:&str,new:&str)->Result<(),Error>{
        if !name_ok(old)||!name_ok(new){return Err(Error::Path);}
        let (_,p,plan)=self.life_layout(parent)?;let mut buf=[0u8;4096];self.life_read(u64::from(p.blocks[0])*B,&mut buf)?;
        if find(&buf,new)?.is_some(){return Err(Error::Unsupported);}
        let (ino,kind)=remove(&mut buf,old)?;insert(&mut buf,new,ino,kind)?;self.life_block(p.blocks[0],&buf)?;
        if self.life_check()?!=plan{return Err(Error::Format);}Ok(())
    }
    // Cross-directory rename of a regular file. Both directory edits are
    // prepared in memory before staging either; the enclosing transaction
    // discards all staged sectors if any subsequent operation fails.
    #[inline(never)]
    fn life_move_file(&mut self,source_parent:u32,old:&str,destination_parent:u32,new:&str)->Result<u32,Error>{
        if !name_ok(old)||!name_ok(new){return Err(Error::Path);}
        if source_parent==destination_parent{return Err(Error::Unsupported);}
        let (source_block,plan)={let (_,p,plan)=self.life_layout(source_parent)?;(p.blocks[0],plan)};
        let dest_block={let (_,p,other)=self.life_layout(destination_parent)?;
            if other!=plan{return Err(Error::Format);}p.blocks[0]};
        if source_block==dest_block{return Err(Error::Format);}
        let mut src=[0u8;4096];let mut dst=[0u8;4096];
        self.life_read(u64::from(source_block)*B,&mut src)?;
        self.life_read(u64::from(dest_block)*B,&mut dst)?;
        let (_,_,ino,kind)=find(&src,old)?.ok_or(Error::Missing)?;
        if kind!=1{return Err(Error::Unsupported);}
        {
            let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;
            let mut fs=Ext2::mount(&mut d)?;let i=fs.inode(ino)?;
            if i.mode!=0x8000 || i.links!=1{return Err(Error::Unsupported);}
        }
        insert(&mut dst,new,ino,kind)?;
        if remove(&mut src,old)?!=(ino,kind){return Err(Error::Format);}
        self.life_block(source_block,&src)?;self.life_block(dest_block,&dst)?;
        if self.life_check()?!=plan{return Err(Error::Format);}Ok(ino)
    }
    fn life_unlink(&mut self,parent:u32,name:&str,directory:bool)->Result<(),Error>{
        if !name_ok(name){return Err(Error::Path);}let (l,p,mut plan)=self.life_layout(parent)?;
        let mut buf=[0u8;4096];self.life_read(u64::from(p.blocks[0])*B,&mut buf)?;
        let (_,_,ino,kind)=find(&buf,name)?.ok_or(Error::Missing)?;
        if (kind==2)!=directory{return Err(Error::Unsupported);}
        let i={let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
            let i=fs.inode(ino)?;if i.used>1 || i.indirect!=0 || i.double_tables[0]!=0 || i.links!=(if directory{2}else{1}){return Err(Error::Unsupported);}
            if directory{let mut nonempty=false;fs.scan_dir(ino,parent,&i,|_,_,_|{nonempty=true;false})?;if nonempty{return Err(Error::Unsupported);}}i};
        remove(&mut buf,name)?;self.life_block(p.blocks[0],&buf)?;
        if i.used==1 && i.blocks[0]!=0{let block=i.blocks[0];self.life_bit(l,block,false,false)?;plan.blocks[block as usize]=true;}
        self.patch(l.inode(ino),&[0;128])?;self.life_bit(l,ino,true,false)?;plan.inodes[ino as usize]=true;
        if directory{self.life_links(l,parent,p.links.checked_sub(1).ok_or(Error::Format)?)?;self.life_count(l,((ino-1)/l.ipg) as usize,16,-1,None)?;}
        if self.life_check()?!=plan{return Err(Error::Format);}Ok(())
    }
    fn life_payload(&mut self,path:&str,data:&[u8])->Result<(),Error>{
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;let mut out=[0u8;1024];
        if data.len()>out.len() || fs.stat_file(path)!=Ok(data.len() as u64) || fs.read_range(path,0,&mut out)!=Ok(data.len()) || out[..data.len()]!=*data{return Err(Error::Format);}Ok(())
    }
    fn life_missing(&mut self,path:&str)->Result<(),Error>{let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        if fs.stat_file(path)!=Err(Error::Missing){return Err(Error::Format);}Ok(())}
    // Resolve parent directories from the current staged view, not a fixed
    // inode or a compiled path. Reject aliases, traversal and foreign mounts.
    fn mutation_parent<'a>(&mut self,path:&'a str)->Result<(u32,&'a str),Error>{
        if !crate::vfs::valid_relative(path){return Err(Error::Path);}
        let Some((parent,name))=path.rsplit_once('/') else{
            if !name_ok(path){return Err(Error::Path);}
            return Ok((2,path));
        };
        if !name_ok(name){return Err(Error::Path);}
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;
        let mut fs=Ext2::mount(&mut d)?;
        let (ino,entry)=fs.lookup_entry(parent)?;
        if entry.mode!=0x4000{return Err(Error::Path);}
        Ok((ino,name))
    }
    fn mutation_inode(&mut self,path:&str)->Result<u32,Error>{
        let mut d=Device::new(&mut *self).map_err(|_|Error::Io)?;
        let mut fs=Ext2::mount(&mut d)?;
        let (ino,entry)=fs.lookup_entry(path)?;
        if entry.mode!=0x8000{return Err(Error::Unsupported);}
        Ok(ino)
    }
    // A request failure aborts the entire uncommitted transaction, even if
    // a lower layer had already changed several staged sectors. A poisoned
    // transaction cannot silently resume or be committed.
    pub(super) fn apply_mutation(&mut self,op:Mutation<'_>)->Result<u32,Error>{
        if self.aborted{return Err(Error::Unsupported);}
        let result=self.apply_mutation_inner(op);
        if result.is_err(){self.len=0;self.aborted=true;}
        result
    }
    fn apply_mutation_inner(&mut self,op:Mutation<'_>)->Result<u32,Error>{
        match op{
            Mutation::Mkdir(path)=>{let (p,n)=self.mutation_parent(path)?;self.life_create(p,n,true,&[])},
            Mutation::Create(path,data)=>{let (p,n)=self.mutation_parent(path)?;self.life_create(p,n,false,data)},
            Mutation::Write(path,offset,data)=>{
                let ino=self.mutation_inode(path)?;
                self.stage_direct_inner(ino,offset,data)?;Ok(ino)
            },
            Mutation::Copy(src,dst)=>{let (p,n)=self.mutation_parent(dst)?;self.life_copy(src,p,n)},
            Mutation::Rename(src,dst)=>{
                let (p,a)=self.mutation_parent(src)?;let (q,b)=self.mutation_parent(dst)?;
                if p!=q{return self.life_move_file(p,a,q,b);}
                self.life_rename(p,a,b)?;Ok(0)
            },
            Mutation::RemoveFile(path)=>{let (p,n)=self.mutation_parent(path)?;self.life_unlink(p,n,false)?;Ok(0)},
            Mutation::RemoveDir(path)=>{let (p,n)=self.mutation_parent(path)?;self.life_unlink(p,n,true)?;Ok(0)},
        }
    }
    // The entire diagnostic is one scratch transaction. On any failure discard all
    // changes; individual operations are not exposed as independently atomic APIs.
    pub(super) fn life_transaction(&mut self)->Result<(),Error>{
        self.life_transaction_payload(b"ZeroOS lifecycle payload")
    }
    pub(super) fn life_transaction_payload(&mut self,data:&[u8])->Result<(),Error>{
        self.life_transaction_plan(data,&LIFE_USER_STEPS,&[],("",""),0)
    }
    pub(super) fn life_transaction_plan(&mut self,data:&[u8],steps:&[u8],copy_data:&[u8],names:(&str,&str),initial_len:usize)->Result<(),Error>{
        if self.len!=0 || data!=b"ZeroOS lifecycle payload" || (steps!=LIFE_USER_STEPS && steps!=LIFE_COPY_STEPS) {return Err(Error::Unsupported);}
        if (steps==LIFE_USER_STEPS && (!copy_data.is_empty() || initial_len!=0)) || (steps==LIFE_COPY_STEPS && (!(1..=512).contains(&initial_len) || copy_data.len()>1024 || copy_data.len()<=initial_len || copy_data.len()-initial_len>512)) {return Err(Error::Unsupported);}
        if (steps==LIFE_USER_STEPS && names!=("","")) || (steps==LIFE_COPY_STEPS && (!fixture_copy_name(names.0) || !fixture_copy_name(names.1) || names.0==names.1)){return Err(Error::Unsupported);}
        let r=self.life_sequence(data,steps,copy_data,names,initial_len);if r.is_err(){self.len=0;}r
    }
    // Separate bounded binary transaction. No fixed content, no overwrite,
    // no writable production mount. The exact initial image is checked by
    // the caller; any staged failure discards the entire scratch overlay.
    pub(super) fn life_binary_transaction(&mut self,data:&[u8],initial_len:usize)->Result<(),Error>{
        if self.aborted || self.len!=0 || !(2..=512).contains(&data.len()) || initial_len==0 || initial_len>=data.len(){return Err(Error::Unsupported);}
        let result=self.life_binary_sequence(data,initial_len);
        if result.is_err(){self.len=0;}result
    }
    #[inline(never)]
    fn life_binary_sequence(&mut self,data:&[u8],initial_len:usize)->Result<(),Error>{
        let source=self.apply_mutation(Mutation::Create("copy-source.bin",&data[..initial_len]))?;
        if source!=14{return Err(Error::Format);}
        self.life_payload("copy-source.bin",&data[..initial_len])?;
        let before=self.life_check()?;
        if self.apply_mutation(Mutation::Write("copy-source.bin",initial_len as u64,&data[initial_len..]))?!=source{return Err(Error::Format);}
        if self.life_check()?!=before{return Err(Error::Format);}
        self.life_payload("copy-source.bin",data)?;
        let target=self.apply_mutation(Mutation::Copy("copy-source.bin","copy-target.bin"))?;
        if target!=15{return Err(Error::Format);}
        self.life_payload("copy-target.bin",data)?;
        self.apply_mutation(Mutation::RemoveFile("copy-source.bin"))?;
        self.life_missing("copy-source.bin")?;self.life_payload("copy-target.bin",data)?;
        let dir=self.apply_mutation(Mutation::Mkdir("work"))?;
        if dir!=source || self.apply_mutation(Mutation::Rename("copy-target.bin","work/saved.bin"))?!=target{return Err(Error::Format);}
        self.life_missing("copy-target.bin")?;self.life_payload("work/saved.bin",data)?;
        let final_plan=self.life_check()?;
        if final_plan.blocks.iter().any(|&b|b) || final_plan.inodes.iter().filter(|&&b|b).count()!=43{return Err(Error::Format);}
        Ok(())
    }
    fn life_sequence(&mut self,data:&[u8],steps:&[u8],copy_data:&[u8],names:(&str,&str),initial_len:usize)->Result<(),Error>{
        let mut commands=steps.iter().copied();
        let mut take=|op|if commands.next()==Some(op){Ok(())}else{Err(Error::Format)};
        let original=self.life_check()?;take(8)?;let dir=self.life_create(2,"work",true,&[])?;if dir!=14{return Err(Error::Format);}
        take(9)?;let file=self.life_create(dir,"draft.bin",false,data)?;if file!=15{return Err(Error::Format);}
        self.life_payload("work/draft.bin",data)?;
        let full=self.life_check()?;if full.blocks.iter().any(|&b|b){return Err(Error::Format);}
        // Fail before mutation (no free block; directory nonempty; bad names; collision).
        let len=self.len;
        if self.life_create(dir,"extra.bin",false,b"x")!=Err(Error::Full) || self.life_unlink(2,"work",true)!=Err(Error::Unsupported)
            || self.life_rename(dir,"draft.bin","..").is_ok() || self.life_rename(dir,"draft.bin","draft.bin").is_ok()
            || self.len!=len || self.life_check()?!=full{return Err(Error::Format);}
        take(10)?;self.life_rename(dir,"draft.bin","renamed-long.bin")?;self.life_missing("work/draft.bin")?;self.life_payload("work/renamed-long.bin",data)?;
        take(11)?;self.life_unlink(dir,"renamed-long.bin",false)?;self.life_missing("work/renamed-long.bin")?;
        take(9)?;let again=self.life_create(dir,"saved.bin",false,data)?;if again!=file{return Err(Error::Format);}self.life_payload("work/saved.bin",data)?;
        take(11)?;self.life_unlink(dir,"saved.bin",false)?;take(12)?;self.life_unlink(2,"work",true)?;self.life_missing("work/saved.bin")?;
        if self.life_check()?!=original{return Err(Error::Format);}
        // Only the extended CPL3 plan exercises copy. Both free blocks are
        // available here; the old namespace sequence and final image stay intact.
        if steps==LIFE_COPY_STEPS {
            let (src,dst)=names;
            take(9)?;let source=self.life_create(2,src,false,&copy_data[..initial_len])?;
            if source!=14{return Err(Error::Format);}
            self.life_payload(src,&copy_data[..initial_len])?;
            let before=self.life_check()?;let len=self.len;
            // Direct writer permits no holes or empty writes. These errors
            // precede modification; the whole outer transaction is discarded
            // if any later staged operation fails.
            if self.stage_direct_inner(source,initial_len as u64+1,b"x")!=Err(Error::Unsupported)
                || self.stage_direct_inner(source,initial_len as u64,&[])!=Err(Error::Unsupported)
                || self.len!=len || self.life_check()?!=before{return Err(Error::Format);}
            self.life_payload(src,&copy_data[..initial_len])?;
            take(16)?;self.stage_direct_inner(source,initial_len as u64,&copy_data[initial_len..])?;
            if self.life_check()?!=before{return Err(Error::Format);}
            self.life_payload(src,copy_data)?;
            let before=self.life_check()?;let len=self.len;
            if self.life_copy("copy-missing.bin",2,dst)!=Err(Error::Missing)
                || self.life_copy("games",2,dst)!=Err(Error::Unsupported)
                || self.life_copy("hello.bin",2,dst)!=Err(Error::Unsupported)
                || self.life_copy("../copy-source.bin",2,dst)!=Err(Error::Path)
                || self.life_copy(src,2,"..")!=Err(Error::Path)
                || self.life_copy(src,2,src)!=Err(Error::Unsupported)
                || self.len!=len || self.life_check()?!=before{return Err(Error::Format);}
            self.life_payload(src,copy_data)?;
            take(14)?;let target=self.life_copy(src,2,dst)?;
            if source!=14 || target!=15{return Err(Error::Format);}
            self.life_payload(src,copy_data)?;self.life_payload(dst,copy_data)?;
            let full=self.life_check()?;let len=self.len;
            if full.blocks.iter().any(|&b|b)
                || self.life_copy(src,2,"copy-extra.bin")!=Err(Error::Full)
                || self.len!=len || self.life_check()?!=full{return Err(Error::Format);}
            take(11)?;self.life_unlink(2,src,false)?;
            self.life_missing(src)?;self.life_payload(dst,copy_data)?;
            take(11)?;self.life_unlink(2,dst,false)?;
            self.life_missing(dst)?;self.life_missing("copy-extra.bin")?;
            if self.life_check()?!=original{return Err(Error::Format);}
        }
        // Keep the original boot regression unchanged. For the CPL3 plan,
        // retain the actual copied inode and move it into the final directory.
        if steps==LIFE_COPY_STEPS {
            take(9)?;let source=self.life_create(2,"copy-source.bin",false,&data[..12])?;
            if source!=14{return Err(Error::Format);}
            self.life_payload("copy-source.bin",&data[..12])?;
            let before=self.life_check()?;
            take(16)?;self.stage_direct_inner(source,12,&data[12..])?;
            if self.life_check()?!=before{return Err(Error::Format);}
            self.life_payload("copy-source.bin",data)?;
            take(14)?;let target=self.life_copy("copy-source.bin",2,"copy-target.bin")?;
            if source!=14 || target!=15{return Err(Error::Format);}
            self.life_payload("copy-source.bin",data)?;self.life_payload("copy-target.bin",data)?;
            take(11)?;self.life_unlink(2,"copy-source.bin",false)?;
            self.life_missing("copy-source.bin")?;self.life_payload("copy-target.bin",data)?;
            take(8)?;let dir=self.life_create(2,"work",true,&[])?;
            if dir!=source{return Err(Error::Format);}
            let before=self.life_check()?;let len=self.len;
            if self.life_move_file(2,"copy-missing.bin",dir,"saved.bin")!=Err(Error::Missing)
                || self.life_move_file(2,"work",dir,"saved.bin")!=Err(Error::Unsupported)
                || self.life_move_file(2,"copy-target.bin",2,"saved.bin")!=Err(Error::Unsupported)
                || self.life_move_file(2,"copy-target.bin",dir,"..")!=Err(Error::Path)
                || self.len!=len || self.life_check()?!=before{return Err(Error::Format);}
            self.life_payload("copy-target.bin",data)?;
            take(15)?;if self.life_move_file(2,"copy-target.bin",dir,"saved.bin")?!=target{return Err(Error::Format);}
            self.life_missing("copy-target.bin")?;self.life_missing("copy-source.bin")?;
        }else{
            take(8)?;let dir=self.life_create(2,"work",true,&[])?;take(9)?;let file=self.life_create(dir,"draft.bin",false,data)?;
            if dir!=14 || file!=15{return Err(Error::Format);}take(10)?;self.life_rename(dir,"draft.bin","saved.bin")?;
        }
        self.life_missing("work/draft.bin")?;self.life_payload("work/saved.bin",data)?;
        if commands.next().is_some(){return Err(Error::Format);}Ok(())
    }
}
#[inline(never)]
pub(super) fn probe()->Result<(),Error>{
    let mut s=Scratch::new(1);if s.life_transaction()!=Err(Error::Full) || s.len!=0{return Err(Error::Format);}
    s.life_missing("work/saved.bin")?;s.limit=STAGE_SECTORS;s.life_transaction()?;
    let plan=s.life_check()?;if plan.blocks.iter().any(|&b|b) || plan.inodes.iter().filter(|&&b|b).count()!=43{return Err(Error::Format);}
    // Export actual RAM overlay sectors for offline reconstruction (not disk writes).
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");let hex=b"0123456789abcdef";
    for n in 0..2048u64{let Some(p)=s.pages[..s.len].iter().find(|p|p.lba==n) else{continue;};let off=p.lba as usize*512;if p.bytes[..]==raw[off..off+512]{continue;}
        serial::write("ZEROOS_P3_EXT2_LIFE_SECTOR LBA=");serial::number(p.lba);serial::write(" HEX=");
        for b in p.bytes{serial::write_byte(hex[(b>>4) as usize]);serial::write_byte(hex[(b&15) as usize]);}serial::line("");
    }
    serial::line("ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1");Ok(())
}

// Exercise a noncanonical namespace and a second transaction over the actual
// first staged image. No disk writes are made by this RAM regression.
#[inline(never)]
pub(super) fn namespace_probe()->Result<(),Error>{
    let mut first=Scratch::new(STAGE_SECTORS);
    let original=first.life_check()?;
    first.apply_mutation(Mutation::Create("source-7.bin",&[0,255,51]))?;
    first.apply_mutation(Mutation::Write("source-7.bin",1,&[153,0,129]))?;
    first.apply_mutation(Mutation::Copy("source-7.bin","second-9.bin"))?;
    first.apply_mutation(Mutation::RemoveFile("source-7.bin"))?;
    first.apply_mutation(Mutation::Mkdir("archive"))?;
    first.apply_mutation(Mutation::Rename("second-9.bin","archive/renamed.dat"))?;
    first.life_payload("archive/renamed.dat",&[0,153,0,129])?;
    first.life_missing("source-7.bin")?;first.life_missing("second-9.bin")?;
    let committed=first.life_check()?;
    if committed.blocks.iter().any(|&b|b){return Err(Error::Format);}
    namespace_repeat(&mut first,original,committed)?;
    // Export actual first-transaction sectors for a separate host oracle.
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let hex=b"0123456789abcdef";
    for n in 0..2048u64{
        let Some(page)=first.pages[..first.len].iter().find(|p|p.lba==n) else{continue;};
        let off=n as usize*512;if page.bytes[..]==raw[off..off+512]{continue;}
        serial::write("ZEROOS_P3_EXT2_NAMESPACE_SECTOR LBA=");serial::number(n);serial::write(" HEX=");
        for b in page.bytes{serial::write_byte(hex[(b>>4) as usize]);serial::write_byte(hex[(b&15) as usize]);}serial::line("");
    }
    serial::line("ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1");Ok(())
}
#[inline(never)]
fn namespace_repeat(first:&mut Scratch,original:FreePlan,committed:FreePlan)->Result<(),Error>{
    {
        let mut next=Scratch::with_source(&mut *first,STAGE_SECTORS)?;
        next.apply_mutation(Mutation::Create("archive/empty",&[]))?;
        if next.apply_mutation(Mutation::Write("archive/empty",0,&[1]))!=Err(Error::Full)
            || next.len!=0 || !next.aborted || next.apply_mutation(Mutation::RemoveFile("archive/renamed.dat"))!=Err(Error::Unsupported){return Err(Error::Format);}
        next.life_missing("archive/empty")?;next.life_payload("archive/renamed.dat",&[0,153,0,129])?;
        if next.life_check()?!=committed{return Err(Error::Format);}
    }
    {
        let mut next=Scratch::with_source(&mut *first,STAGE_SECTORS)?;
        if next.apply_mutation(Mutation::Create("archive/../escape",&[]))!=Err(Error::Path)
            || !next.aborted || next.len!=0{return Err(Error::Format);}
    }
    {
        let mut next=Scratch::with_source(&mut *first,STAGE_SECTORS)?;
        next.apply_mutation(Mutation::RemoveFile("archive/renamed.dat"))?;
        next.apply_mutation(Mutation::Mkdir("archive/sub"))?;
        next.apply_mutation(Mutation::Create("archive/sub/empty",&[]))?;
        next.apply_mutation(Mutation::Rename("archive/sub/empty","archive/sub/renamed"))?;
        next.apply_mutation(Mutation::RemoveFile("archive/sub/renamed"))?;
        next.apply_mutation(Mutation::RemoveDir("archive/sub"))?;
        next.apply_mutation(Mutation::RemoveDir("archive"))?;
        if next.life_check()?!=original{return Err(Error::Format);}
        let mut d=Device::new(&mut next).map_err(|_|Error::Io)?;
        let mut fs=Ext2::mount(&mut d)?;
        if !matches!(fs.lookup_entry("archive"),Err(Error::Missing)){return Err(Error::Format);}
    }
    // Neither success nor failure in a child transaction changes its base.
    if first.life_check()?!=committed{return Err(Error::Format);}
    first.life_payload("archive/renamed.dat",&[0,153,0,129])
}
