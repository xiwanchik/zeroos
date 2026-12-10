//! Bounded sector undo journal; old/new bytes, not a compiled fixture recipe.
//! One exclusive 1 MiB volume and 65 reserved sectors. Whole-sector crash
//! model; CRC is corruption detection, not authentication or torn-sector repair.
use super::*;
const COUNT:usize=32;
const PART:u64=2048;
const END:u64=PART+1+2*COUNT as u64;
const MAGIC:&[u8;8]=b"ZOSSECJ1";
type Header=[u8;512];
const CRC_TABLE:[u32;16]=[0,0x1db71064,0x3b6e20c8,0x26d930ac,0x76dc4190,0x6b6b51f4,0x4db26158,0x5005713c,0xedb88320,0xf00f9344,0xd6d6a3e8,0xcb61b38c,0x9b64c2b0,0x86d3d2d4,0xa00ae278,0xbdbdf21c];
fn update(mut crc:u32,bytes:&[u8])->u32{
    for &b in bytes{
        crc^=u32::from(b);
        crc=(crc>>4)^CRC_TABLE[(crc&15) as usize];
        crc=(crc>>4)^CRC_TABLE[(crc&15) as usize];
    }crc
}
fn crc(bytes:&[u8])->u32{!update(u32::MAX,bytes)}
fn put(h:&mut Header,at:usize,n:u32){h[at..at+4].copy_from_slice(&n.to_le_bytes());}
fn count(h:&Header)->usize{u16at(h,8) as usize}
fn entry(h:&Header,i:usize)->(u64,u32,u32){
    let at=20+i*12;(u64::from(u32at(h,at)),u32at(h,at+4),u32at(h,at+8))
}
fn full(n:usize)->u32{u32::MAX>>(32-n)}
fn geometry<Bk:Backend>(disk:&Device<Bk>)->Result<(),Error>{
    let g=disk.geometry();
    if g.blocks!=END || g.block_bytes!=512 || g.max_transfer<2{return Err(Error::Unsupported);}Ok(())
}
fn get<Bk:Backend>(disk:&mut Device<Bk>,lba:u64,dst:&mut [u8])->Result<(),Error>{
    disk.read_blocks(lba,(dst.len()/512) as u32,dst).map_err(|_|Error::Io)
}
fn put_sector<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,lba:u64,src:&[u8])->Result<(),Error>{
    disk.write_blocks(lba,1,src).map_err(|_|Error::Io)
}
fn flush<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{disk.flush().map_err(|_|Error::Io)}
fn parse(h:&Header)->Result<(),Error>{
    let n=count(h);
    if &h[..8]!=MAGIC || !(1..=COUNT).contains(&n) || h[10..12]!=[0;2]
        || h[20+12*n..508].iter().any(|&b|b!=0) || u32at(h,508)!=crc(&h[..508]){return Err(Error::Format);}
    for i in 0..n{
        let lba=entry(h,i).0;
        if lba>=PART || (i>0 && entry(h,i-1).0>=lba){return Err(Error::Format);}
    }Ok(())
}
fn pair<Bk:Backend>(disk:&mut Device<Bk>,h:&Header,i:usize,buf:&mut [u8;1024])->Result<(),Error>{
    get(disk,PART+1+2*i as u64,buf)?;
    let (_,a,b)=entry(h,i);
    if crc(&buf[..512])!=a || crc(&buf[512..])!=b || buf[..512]==buf[512..]{return Err(Error::Format);}Ok(())
}
// Validate every changed and unchanged sector before allowing rollback.
// Reconstruct both complete endpoint checksums from actual disk + record.
fn inspect<Bk:Backend>(disk:&mut Device<Bk>)->Result<Option<(Header,u32)>,Error>{
    geometry(disk)?;
    let mut h=[0;512];get(disk,PART,&mut h)?;
    if h==[0;512]{return Ok(None);}
    parse(&h)?;
    let mut state=[u32::MAX;2];let mut i=0;let mut mask=0;let mut volume=[0;1024];let mut row=[0;1024];
    for start in (0..PART).step_by(2){
        get(disk,start,&mut volume)?;
        for (k,current) in volume.chunks_exact(512).enumerate(){
            let lba=start+k as u64;
            if i<count(&h) && entry(&h,i).0==lba{
                pair(disk,&h,i,&mut row)?;
                if current==&row[512..]{mask|=1u32<<i;}
                else if current!=&row[..512]{return Err(Error::Format);}
                state[0]=update(state[0],&row[..512]);state[1]=update(state[1],&row[512..]);i+=1;
            }else{state[0]=update(state[0],current);state[1]=update(state[1],current);}
        }
    }
    if i!=count(&h) || !state[0]!=u32at(&h,12) || !state[1]!=u32at(&h,16){return Err(Error::Format);}
    Ok(Some((h,mask)))
}
fn prepare<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,changes:&[StagedSector])->Result<Header,Error>{
    geometry(disk)?;
    if changes.is_empty() || changes.len()>COUNT{return Err(Error::Unsupported);}
    for (i,p) in changes.iter().enumerate(){
        if p.lba>=PART || changes[..i].iter().any(|q|q.lba==p.lba){return Err(Error::Format);}
    }
    let mut h=[0;512];get(disk,PART,&mut h)?;
    if h!=[0;512]{return Err(Error::Format);}
    h[..8].copy_from_slice(MAGIC);
    let mut state=[u32::MAX;2];let mut i=0;let mut volume=[0;1024];
    for start in (0..PART).step_by(2){
        get(disk,start,&mut volume)?;
        for (k,old) in volume.chunks_exact(512).enumerate(){
            let lba=start+k as u64;
            state[0]=update(state[0],old);
            if let Some(p)=changes.iter().find(|p|p.lba==lba).filter(|p|p.bytes[..]!=*old){
                let at=20+i*12;put(&mut h,at,lba as u32);put(&mut h,at+4,crc(old));put(&mut h,at+8,crc(&p.bytes));
                put_sector(disk,PART+1+2*i as u64,old)?;
                put_sector(disk,PART+2+2*i as u64,&p.bytes)?;
                state[1]=update(state[1],&p.bytes);i+=1;
            }else{state[1]=update(state[1],old);}
        }
    }
    if i==0{return Err(Error::Unsupported);}
    h[8..10].copy_from_slice(&(i as u16).to_le_bytes());
    put(&mut h,12,!state[0]);put(&mut h,16,!state[1]);let check=crc(&h[..508]);put(&mut h,508,check);
    // Data records must be durable before the active header is published.
    flush(disk)?;put_sector(disk,PART,&h)?;flush(disk)?;
    if inspect(disk)?!=Some((h,0)){return Err(Error::Format);}Ok(h)
}
fn apply_prefix<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,h:&Header,n:usize)->Result<(),Error>{
    if n>count(h){return Err(Error::Format);}
    let mut row=[0;1024];
    for i in 0..n{pair(disk,h,i,&mut row)?;put_sector(disk,entry(h,i).0,&row[512..])?;}Ok(())
}
fn recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<Option<(u32,u32,usize)>,Error>{
    let Some((h,before))=inspect(disk)? else{return Ok(None);};
    let n=count(&h);let after=if before==full(n){before}else{0};
    let mut row=[0;1024];
    if before!=after{
        for i in 0..n{
            if before&(1u32<<i)!=0{pair(disk,&h,i,&mut row)?;put_sector(disk,entry(&h,i).0,&row[..512])?;}
        }
    }
    flush(disk)?;
    if inspect(disk)?!=Some((h,after)){return Err(Error::Format);}
    // Invalidate only after a flushed and verified endpoint. Unpublished
    // body bytes cannot authorize disk writes.
    let zero=[0;512];put_sector(disk,PART,&zero)?;flush(disk)?;
    for i in 0..2*n{put_sector(disk,PART+1+i as u64,&zero)?;}
    flush(disk)?;
    let mut header=[0xa5;512];get(disk,PART,&mut header)?;
    if header!=zero{return Err(Error::Format);}
    for i in 0..n{get(disk,PART+1+2*i as u64,&mut row)?;if row!=[0;1024]{return Err(Error::Format);}}
    Ok(Some((before,after,n)))
}
// Physical integration is deliberately still restricted to the old eleven
// filesystem sectors, plus a disjoint 65-sector GPT fixture gap.
const GAP:u64=110976;
pub(super) fn allowed(lba:u64)->bool{
    fixture_life_write_allowed(lba) || (GAP..GAP+END-PART).contains(&lba)
}
// Separate diagnostic authority for a complete admitted ext2 partition.
// The legacy eleven-sector target remains exactly unchanged.
pub(super) fn workspace_allowed(lba:u64)->bool{
    (NVME_EXT2_FIRST..NVME_EXT2_FIRST+PART).contains(&lba)
        || (GAP..GAP+END-PART).contains(&lba)
}
struct Volume<'a,Bk>{disk:&'a mut Device<Bk>,workspace:bool,reject_only:bool,writes:u32,flushes:u32}
impl<Bk:Backend> Backend for Volume<'_,Bk>{
    fn geometry(&self)->Geometry{let mut g=self.disk.geometry();g.blocks=END;g}
    fn read_raw(&mut self,lba:u64,n:u32,dst:&mut [u8])->Result<(),BlockError>{
        let physical=if lba<PART && u64::from(n)<=PART-lba{NVME_EXT2_FIRST+lba}
            else if lba>=PART && lba<END && u64::from(n)<=END-lba{GAP+lba-PART}
            else{return Err(BlockError::Range);};
        self.disk.read_blocks(physical,n,dst)
    }
}
impl<Bk:crate::block::WriteBackend> crate::block::WriteBackend for Volume<'_,Bk>{
    fn write_raw(&mut self,lba:u64,n:u32,src:&[u8])->Result<(),BlockError>{
        let physical=if lba<PART{NVME_EXT2_FIRST+lba}else if lba<END{GAP+lba-PART}else{return Err(BlockError::Range);};
        let permitted=if self.workspace{workspace_allowed(physical)}else{allowed(physical)};
        if self.reject_only || n!=1 || !permitted{return Err(BlockError::Range);}
        self.disk.write_blocks(physical,n,src)?;self.writes+=1;Ok(())
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{
        if self.reject_only{return Err(BlockError::Range);}
        self.disk.flush()?;self.flushes+=1;Ok(())
    }
}
#[inline(never)]
pub(super) fn commit<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,stage:&Scratch)->Result<(),Error>{
    if stage.aborted{return Err(Error::Format);}
    // Caller has already verified the full fixture and both GPT tables.
    // Require a virgin journal area; never overwrite an active/unknown record.
    let mut volume=Device::new(Volume{disk,workspace:false,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    virgin(&mut volume)?;
    let h=prepare(&mut volume,&stage.pages[..stage.len])?;
    serial::line("ZEROOS_P3_EXT2_BINARY_JOURNAL_PREPARED");
    serial::write("ZEROOS_P3_EXT2_SECTOR_JOURNAL_RECORDS=");serial::number(count(&h) as u64);serial::line("");
    apply_prefix(&mut volume,&h,count(&h))?;flush(&mut volume)?;
    serial::write("ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=");serial::number(count(&h) as u64);serial::line("");
    let mask=full(count(&h));
    if recover(&mut volume)?!=Some((mask,mask,count(&h))){return Err(Error::Format);}
    serial::line("ZEROOS_P3_EXT2_BINARY_JOURNAL_CLEARED");Ok(())
}
fn virgin<Bk:Backend>(volume:&mut Device<Bk>)->Result<(),Error>{
    let mut buf=[0;1024];
    for lba in (PART..END).step_by(2){
        let n=(END-lba).min(2) as usize*512;get(volume,lba,&mut buf[..n])?;
        if buf[..n].iter().any(|&b|b!=0){return Err(Error::Format);}
    }Ok(())
}
// Recover only the explicitly admitted disposable volume. Unlike the
// generic CRC classifier, physical admission checks the entire old endpoint
// byte-for-byte, all current sectors against old/new, and every target LBA
// against the hardware scope before *any* recovery write.
fn physical_record<Bk:Backend>(volume:&mut Device<Bk>)->Result<(),Error>{
    let mut h=[0;512];get(volume,PART,&mut h)?;parse(&h)?;
    for i in 0..count(&h){if !fixture_life_write_allowed(NVME_EXT2_FIRST+entry(&h,i).0){return Err(Error::Format);}}
    let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
    let mut actual=[0;1024];let mut row=[0;1024];let mut i=0;
    for start in (0..PART).step_by(2){
        get(volume,start,&mut actual)?;
        for (k,current) in actual.chunks_exact(512).enumerate(){
            let lba=start+k as u64;let at=lba as usize*512;let old=&raw[at..at+512];
            if i<count(&h) && entry(&h,i).0==lba{
                pair(volume,&h,i,&mut row)?;
                if row[..512]!=*old || (current!=old && current!=&row[512..]){return Err(Error::Format);}
                i+=1;
            }else if current!=old{return Err(Error::Format);}
        }
    }
    if i!=count(&h){return Err(Error::Format);}Ok(())
}
#[inline(never)]
pub(super) fn cold_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,n:usize)->Result<(),Error>{
    if !matches!(n,0|5|11){return Err(Error::Unsupported);}
    intent_nvme_admit(disk)?;compare_disk(disk,None)?;
    let mut data=[0u8;404];
    for (i,b) in data[..193].iter_mut().enumerate(){*b=7u8.wrapping_add((i as u8).wrapping_mul(29));}
    for (i,b) in data[193..].iter_mut().enumerate(){*b=203u8.wrapping_add((i as u8).wrapping_mul(17));}
    let mut stage=Scratch::new(STAGE_SECTORS);lifecycle_stage_binary(&mut stage,&data,193)?;
    let mut volume=Device::new(Volume{disk,workspace:false,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    virgin(&mut volume)?;
    let h=prepare(&mut volume,&stage.pages[..stage.len])?;
    if count(&h)!=11{return Err(Error::Format);}
    serial::line("ZEROOS_P3_SECTOR_COLD_PREPARED RECORDS=11");
    apply_prefix(&mut volume,&h,n)?;
    let adapter=volume.into_inner();
    if adapter.writes!=23+n as u32 || adapter.flushes!=2{return Err(Error::Format);}
    serial::write("ZEROOS_P3_SECTOR_COLD_CUT MASK=");serial::number(((1u32<<n)-1) as u64);
    serial::write(" WRITES=");serial::number(adapter.writes as u64);serial::line(" FLUSHES=2");Ok(())
}
#[inline(never)]
pub(super) fn cold_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject:bool)->Result<(),Error>{
    intent_nvme_admit(disk)?;
    let mut volume=Device::new(Volume{disk,workspace:false,reject_only:reject,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    // Reject even a structurally valid but out-of-scope journal before
    // touching any ext2 or journal sector. Negative mode cannot write.
    let result=physical_record(&mut volume).and_then(|_|recover(&mut volume));
    let adapter=volume.into_inner();
    if reject{
        if result!=Err(Error::Format) || adapter.writes!=0 || adapter.flushes!=0{return Err(Error::Format);}
        serial::line("ZEROOS_P3_SECTOR_COLD_REJECT WRITES=0 FLUSHES=0");return Ok(());
    }
    let (before,after,n)=result?.ok_or(Error::Format)?;
    let writes=match (before,after,n){(0,0,11)|(2047,2047,11)=>23,(31,0,11)=>28,_=>return Err(Error::Format)};
    if adapter.writes!=writes || adapter.flushes!=3{return Err(Error::Format);}
    serial::write("ZEROOS_P3_SECTOR_COLD_RECOVER BEFORE=");serial::number(before as u64);
    serial::write(" AFTER=");serial::number(after as u64);serial::write(" WRITES=");serial::number(writes as u64);serial::line(" FLUSHES=3");Ok(())
}
// Read-only reconstruction of either journal endpoint. The recovery
// operation must never mount a partially updated namespace directly.
struct Endpoint<'a,Bk>{volume:&'a mut Device<Bk>,header:&'a Header,new:bool}
impl<Bk:Backend> Backend for Endpoint<'_,Bk>{
    fn geometry(&self)->Geometry{Geometry{blocks:PART,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,n:u32,dst:&mut [u8])->Result<(),BlockError>{
        if n==0 || n>2 || lba>=PART || u64::from(n)>PART-lba || dst.len()!=n as usize*512{return Err(BlockError::Range);}
        self.volume.read_blocks(lba,n,dst)?;
        let mut row=[0;1024];
        for i in 0..count(self.header){
            let at=entry(self.header,i).0;
            if at>=lba && at-lba<u64::from(n){
                pair(self.volume,self.header,i,&mut row).map_err(|_|BlockError::Io)?;
                let k=(at-lba) as usize*512;
                let start=if self.new{512}else{0};
                dst[k..k+512].copy_from_slice(&row[start..start+512]);
            }
        }Ok(())
    }
}
#[inline(never)]
fn audit_endpoint<Bk:Backend>(volume:&mut Device<Bk>,h:&Header,new:bool)->Result<(),Error>{
    let mut view=Device::new(Endpoint{volume,header:h,new}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut view)?;
    fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;
    Ok(())
}
#[inline(never)]
fn workspace_inspect<Bk:Backend>(volume:&mut Device<Bk>)->Result<(Header,u32),Error>{
    let (h,mask)=inspect(volume)?.ok_or(Error::Format)?;
    // Unused journal sectors must remain zero. Do not silently clear an
    // unknown trailing record, even when the published prefix is valid.
    let mut tail=[0;512];
    for lba in PART+1+2*count(&h) as u64..END{
        get(volume,lba,&mut tail)?;
        if tail!=[0;512]{return Err(Error::Format);}
    }
    // All physical journal targets are relative to the admitted partition.
    // Reject malformed endpoints before any recovery write or flush.
    serial::line("ZEROOS_P3_WORKSPACE_CLASSIFIED");
    audit_endpoint(volume,&h,false)?;
    serial::line("ZEROOS_P3_WORKSPACE_OLD_AUDIT_OK");
    audit_endpoint(volume,&h,true)?;
    serial::line("ZEROOS_P3_WORKSPACE_NEW_AUDIT_OK");
    Ok((h,mask))
}
#[inline(never)]
pub(super) fn workspace_cut<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,n:usize)->Result<(),Error>{
    if !matches!(n,0|1|3){return Err(Error::Unsupported);}
    intent_nvme_admit(disk)?;
    // First admission must prove a known persisted prior transaction, not
    // just a plausible ext2 superblock. Subsequent recovery reads only
    // the record and does not regenerate the prior transaction.
    reopen_fixture_binary_cold(disk)?;
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let stage={
        let mut stage=Scratch::with_source(crate::gpt::volume(disk,part).map_err(|_|Error::Io)?.into_inner(),STAGE_SECTORS)?;
        stage.apply_mutation(crate::vfs::Mutation::Rename("work/saved.bin","work/other.bin"))?;
        stage.apply_mutation(crate::vfs::Mutation::Write("hello.bin",4090,&[0x5a;12]))?;
        let mut n=0;let mut old=[0;512];
        for i in 0..stage.len{
            let page=stage.pages[i];stage.source.read_raw(page.lba,1,&mut old).map_err(|_|Error::Io)?;
            if page.bytes==old{continue;}
            if page.lba>=PART{return Err(Error::Format);}
            stage.pages[n]=page;n+=1;
        }
        if n!=3 || stage.aborted || stage.pages[..n].iter().filter(|p|!fixture_life_write_allowed(NVME_EXT2_FIRST+p.lba)).count()!=2{return Err(Error::Format);}
        Scratch{source:DoubleFixture{fault:0},pages:stage.pages,len:n,limit:STAGE_SECTORS,aborted:false}
    };
    let guard=[0;512];
    // The widened target is still strictly partition+reserved journal:
    // neither GPT, neighbouring filesystems nor old journal is writable.
    for lba in [0,1,8128,8190,GAP-1,GAP+END-PART,NVME_EXT2_FIRST-1,NVME_EXT2_FIRST+PART,crate::nvme::BLOCKS-1]{
        if disk.write_blocks(lba,1,&guard)!=Err(BlockError::Range){return Err(Error::Io);}
    }
    let mut volume=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    virgin(&mut volume)?;
    let h=prepare(&mut volume,&stage.pages[..stage.len])?;
    if workspace_inspect(&mut volume)?!=(h,0){return Err(Error::Format);}
    serial::line("ZEROOS_P3_WORKSPACE_PREPARED RECORDS=3 EXPANDED=2");
    apply_prefix(&mut volume,&h,n)?;
    let v=volume.into_inner();
    if v.writes!=7+n as u32 || v.flushes!=2{return Err(Error::Format);}
    serial::write("ZEROOS_P3_WORKSPACE_CUT MASK=");serial::number(((1u32<<n)-1) as u64);
    serial::write(" WRITES=");serial::number(v.writes as u64);serial::line(" FLUSHES=2");Ok(())
}
#[inline(never)]
pub(super) fn workspace_recover<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,reject:bool)->Result<(),Error>{
    intent_nvme_admit(disk)?;
    let mut volume=Device::new(Volume{disk,workspace:true,reject_only:reject,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let result=workspace_inspect(&mut volume).and_then(|_|recover(&mut volume));
    let v=volume.into_inner();
    if reject{
        if result!=Err(Error::Format) || v.writes!=0 || v.flushes!=0{return Err(Error::Format);}
        serial::line("ZEROOS_P3_WORKSPACE_REJECT WRITES=0 FLUSHES=0");return Ok(());
    }
    let (before,after,n)=result?.ok_or(Error::Format)?;
    // The test scenario uses three records, but recovery must account for
    // every valid bounded mask, not special-case its diagnostic cut points.
    if !(1..=COUNT).contains(&n) || before&!full(n)!=0{return Err(Error::Format);}
    let expected_after=if before==full(n){before}else{0};
    let writes=1+2*n as u32+if before!=expected_after{before.count_ones()}else{0};
    if after!=expected_after || v.writes!=writes || v.flushes!=3{return Err(Error::Format);}
    serial::write("ZEROOS_P3_WORKSPACE_RECOVER BEFORE=");serial::number(before as u64);
    serial::write(" AFTER=");serial::number(after as u64);serial::write(" WRITES=");serial::number(writes as u64);
    serial::line(" FLUSHES=3");Ok(())
}
// Attach is restricted to the explicitly selected disposable namespace.
// Recover an active record before admitting a user capability. A zero
// header with nonzero body is ambiguous; reject rather than erase it.
#[inline(never)]
pub(super) fn workspace_attach<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    intent_nvme_admit(disk)?;
    let mut legacy=[0;1024];
    disk.read_blocks(8128,2,&mut legacy).map_err(|_|Error::Io)?;
    if legacy!=[0;1024]{return Err(Error::Format);}
    let active={
        let mut volume=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        let mut header=[0;512];get(&mut volume,PART,&mut header)?;
        let active=if header==[0;512]{virgin(&mut volume)?;false}else{true};
        let adapter=volume.into_inner();
        if adapter.writes!=0 || adapter.flushes!=0{return Err(Error::Format);}
        active
    };
    if active{workspace_recover(disk,false)?;}
    workspace_audit_clean(disk)?;
    serial::write("ZEROOS_P3_WORKSPACE_ATTACH RECOVERED=");serial::number(active as u64);serial::line("");
    Ok(())
}
#[inline(never)]
fn workspace_audit_clean<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    intent_nvme_admit(disk)?;
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut d)?;
    fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;
    Ok(())
}
// Generic user-supplied operations, one exclusive bounded transaction.
// The full overlay is audited before publishing the durable journal.
#[inline(never)]
pub(super) fn workspace_commit<'a,Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,ops:impl Iterator<Item=crate::vfs::Mutation<'a>>,cut:u8)->Result<usize,Error>{
    intent_nvme_admit(disk)?;
    let mut legacy=[0;1024];disk.read_blocks(8128,2,&mut legacy).map_err(|_|Error::Io)?;
    if legacy!=[0;1024]{return Err(Error::Format);}
    {
        let mut volume=Device::new(Volume{disk,workspace:true,reject_only:true,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        virgin(&mut volume)?;
    }
    workspace_audit_clean(disk)?;
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let (stage,op_count)={
        let mut stage=Scratch::with_source(crate::gpt::volume(disk,part).map_err(|_|Error::Io)?.into_inner(),STAGE_SECTORS)?;
        let mut count=0usize;
        for op in ops{
            if count==crate::vfs::BATCH_OPS{return Err(Error::Unsupported);}
            if let Err(e)=stage.apply_mutation(op){
                // No journal/header/data writes have occurred; all changes were staged.
                if !stage.aborted || stage.len!=0{return Err(Error::Format);}
                if e==Error::Full{
                    serial::write("ZEROOS_P3_WORKSPACE_USER_ABORT OPS=");serial::number(count as u64);serial::line(" ERRNO=28");
                }
                return Err(e);
            }
            count+=1;
        }
        if count==0 || stage.aborted{return Err(Error::Unsupported);}
        {
            let mut view=Device::new(&mut stage).map_err(|_|Error::Io)?;
            let mut fs=Ext2::mount(&mut view)?;
            fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;
        }
        let mut n=0;let mut old=[0;512];
        for i in 0..stage.len{
            let page=stage.pages[i];stage.source.read_raw(page.lba,1,&mut old).map_err(|_|Error::Io)?;
            if page.bytes==old{continue;}
            if page.lba>=PART{return Err(Error::Format);}
            stage.pages[n]=page;n+=1;
        }
        if n==0{return Err(Error::Unsupported);}
        (Scratch{source:DoubleFixture{fault:0},pages:stage.pages,len:n,limit:STAGE_SECTORS,aborted:false},count)
    };
    let mut volume=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    virgin(&mut volume)?;
    serial::write("ZEROOS_P3_WORKSPACE_USER_STAGED OPS=");serial::number(op_count as u64);
    serial::write(" RECORDS=");serial::number(stage.len as u64);serial::line("");
    if cut!=0 && (!matches!(cut,1|2) || stage.len!=9 || op_count!=1){return Err(Error::Unsupported);}
    let h=prepare(&mut volume,&stage.pages[..stage.len])?;
    if count(&h)!=stage.len || workspace_inspect(&mut volume)?!=(h,0){return Err(Error::Format);}
    if cut!=0{
        let n=if cut==1{3}else{9};let mask=(1u32<<n)-1;
        apply_prefix(&mut volume,&h,n)?;flush(&mut volume)?;
        if workspace_inspect(&mut volume)?!=(h,mask){return Err(Error::Format);}
        let v=volume.into_inner();if v.writes!=19+n as u32 || v.flushes!=3{return Err(Error::Format);}
        serial::write("ZEROOS_P6_FILES_CUT MASK=");serial::number(mask as u64);
        serial::write(" WRITES=");serial::number(v.writes as u64);serial::line(" FLUSHES=3");crate::halt();
    }
    apply_prefix(&mut volume,&h,count(&h))?;flush(&mut volume)?;
    let mask=full(count(&h));
    if recover(&mut volume)?!=Some((mask,mask,count(&h))){return Err(Error::Format);}
    let v=volume.into_inner();
    if v.writes!=2+5*count(&h) as u32 || v.flushes!=6{return Err(Error::Format);}
    // Report the audited header endpoints only after the actual durable
    // recovery/clear protocol and exact write/flush accounting succeed.
    serial::write("ZEROOS_P3_WORKSPACE_USER_ENDPOINT OLD=");serial::number(u32at(&h,12) as u64);
    serial::write(" NEW=");serial::number(u32at(&h,16) as u64);serial::line("");
    serial::write("ZEROOS_P3_WORKSPACE_USER_COMMITTED RECORDS=");serial::number(count(&h) as u64);serial::line("");
    Ok(op_count)
}
#[inline(never)]
pub(super) fn workspace_readback<Bk:Backend>(disk:&mut Device<Bk>)->Result<(),Error>{
    // Read-only diagnostic oracle, not the general attach implementation.
    workspace_audit_clean(disk)?;
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut d)?;let mut bytes=[0;404];
    if fs.stat_file("work/saved.bin")!=Err(Error::Missing)
        || fs.stat_file("work/other.bin")!=Ok(404)
        || fs.read_range("work/other.bin",0,&mut bytes)!=Ok(404)
        || bytes.iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619))!=4046591636
        || fs.read_range("hello.bin",4090,&mut bytes[..12])!=Ok(12) || bytes[..12]!=[0x5a;12]{return Err(Error::Format);}
    serial::line("ZEROOS_P3_WORKSPACE_USER_READBACK_OK");Ok(())
}
// Sector-accurate fault model: two actual changed sectors from the ext2
// overwrite path, outside the old lifecycle allowlist. No physical writes.
struct Ram<'a>{stage:&'a Scratch,mask:u32,journal:[[u8;512];5],bad:bool,writes:u32,flushes:u32}
impl Backend for Ram<'_>{
    fn geometry(&self)->Geometry{Geometry{blocks:END,block_bytes:512,max_transfer:2}}
    fn read_raw(&mut self,lba:u64,n:u32,dst:&mut [u8])->Result<(),BlockError>{
        if n==0 || n>2 || lba>=END || u64::from(n)>END-lba || dst.len()!=n as usize*512{return Err(BlockError::Range);}
        let raw=include_bytes!("../fixtures/ext2-nvme-double.img");
        for (i,out) in dst.chunks_exact_mut(512).enumerate(){
            let at=lba+i as u64;
            if at<PART{
                out.copy_from_slice(&raw[at as usize*512..(at as usize+1)*512]);
                if let Some((j,p))=self.stage.pages[..self.stage.len].iter().enumerate().find(|(_,p)|p.lba==at){
                    if self.mask&(1u32<<j)!=0{out.copy_from_slice(&p.bytes);}
                }
                if self.bad && at==2047{out[0]^=1;}
            }else if at<PART+5{out.copy_from_slice(&self.journal[(at-PART) as usize]);}
            else{out.fill(0);}
        }Ok(())
    }
}
impl crate::block::WriteBackend for Ram<'_>{
    fn write_raw(&mut self,lba:u64,n:u32,src:&[u8])->Result<(),BlockError>{
        if n!=1 || src.len()!=512{return Err(BlockError::Range);}
        if (PART..PART+5).contains(&lba){self.journal[(lba-PART) as usize].copy_from_slice(src);}
        else if let Some((i,p))=self.stage.pages[..self.stage.len].iter().enumerate().find(|(_,p)|p.lba==lba){
            let raw=include_bytes!("../fixtures/ext2-nvme-double.img");let at=lba as usize*512;
            if src==&raw[at..at+512]{self.mask&=!(1u32<<i);}
            else if src==p.bytes{self.mask|=1u32<<i;}
            else{return Err(BlockError::Range);}
        }else{return Err(BlockError::Range);}
        self.writes+=1;Ok(())
    }
    fn flush_raw(&mut self)->Result<(),BlockError>{self.flushes+=1;Ok(())}
}
#[inline(never)]
fn probe_inner(stage:&Scratch)->Result<(),Error>{
    for cut in 0..=2{
        let mut d=Device::new(Ram{stage,mask:0,journal:[[0;512];5],bad:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        let h=prepare(&mut d,&stage.pages[..stage.len])?;
        if count(&h)!=2 || (0..2).any(|i|fixture_life_write_allowed(NVME_EXT2_FIRST+entry(&h,i).0)){return Err(Error::Format);}
        apply_prefix(&mut d,&h,cut)?;
        // Drop the prepared header from the caller: recovery reads the record.
        let expected=(1u32<<cut)-1;
        if recover(&mut d)?!=Some((expected,if cut==2{3}else{0},2)) || recover(&mut d)?.is_some(){return Err(Error::Format);}
        let r=d.into_inner();if r.journal!=[[0;512];5] || (cut<2 && r.mask!=0){return Err(Error::Format);}
    }
    for fault in 0..3{
        let mut d=Device::new(Ram{stage,mask:0,journal:[[0;512];5],bad:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        let h=prepare(&mut d,&stage.pages[..stage.len])?;apply_prefix(&mut d,&h,1)?;
        let mut r=d.into_inner();match fault{0=>r.journal[0][0]^=1,1=>r.journal[1][0]^=1,_=>r.bad=true}
        let (writes,flushes,mask,journal)=(r.writes,r.flushes,r.mask,r.journal);
        let mut d=Device::new(r).map_err(|_|Error::Io)?;
        if recover(&mut d)!=Err(Error::Format){return Err(Error::Format);}
        let r=d.into_inner();if (r.writes,r.flushes,r.mask,r.journal)!=(writes,flushes,mask,journal){return Err(Error::Format);}
    }Ok(())
}
#[inline(never)]
pub(super) fn probe()->Result<(),Error>{
    if crc(b"123456789")!=0xcbf43926{return Err(Error::Format);}
    let mut stage=Scratch::new(STAGE_SECTORS);stage.stage_direct(11,4090,&[0x5a;12])?;
    probe_inner(&stage)?;document_cut_probe()?;desktop_files_cut_probe()?;home_marker_probe()?;
    serial::line("ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3");Ok(())
}

// Desktop data is an explicitly provisioned private QEMU image, never the
// original fixture. A single ext2 file is preallocated; no namespace grant.
// This marker is a format discriminator, not authentication.
const DOCUMENT_MARKER_LBA:u64=111041;
const DOCUMENT_MARKER:&[u8]=b"ZEROOS DESKTOP DATA V1";
const HOME_MARKER:&[u8]=b"ZEROOS DESKTOP HOME V1";
const DOCUMENT_CUT_OLD:&[u8]=b"ZEROOS DESKTOP CUT OLD V1";
const DOCUMENT_CUT_NEW:&[u8]=b"ZEROOS DESKTOP CUT NEW V1";
const DOCUMENT_SECTOR:u64=254*8;
const DOCUMENT_SIZE:usize=176;
const DOCUMENT_MAGIC:&[u8;8]=b"ZOSDOC01";
pub(super) fn document_allowed(lba:u64)->bool{
    lba==NVME_EXT2_FIRST+DOCUMENT_SECTOR || (GAP..GAP+3).contains(&lba)
}
pub(super) fn document_payload(raw:&[u8;DOCUMENT_BYTES])->bool{
    let cursor=u16at(raw,0) as usize;
    cursor<=160 && raw[2..].iter().all(|b|(32..=126).contains(b)) && raw[2+cursor..].iter().all(|&b|b==b' ')
}
fn document_encode(raw:&[u8;DOCUMENT_BYTES])->Result<[u8;512],Error>{
    if !document_payload(raw){return Err(Error::Buffer);}
    let mut out=[0u8;512];out[..8].copy_from_slice(DOCUMENT_MAGIC);
    out[8..10].copy_from_slice(&raw[..2]);out[12..172].copy_from_slice(&raw[2..]);
    let sum=crc(&out[..172]);put(&mut out,172,sum);Ok(out)
}
fn document_decode(raw:&[u8;512])->Result<[u8;DOCUMENT_BYTES],Error>{
    if &raw[..8]!=DOCUMENT_MAGIC || raw[10..12]!=[0;2] || u32at(raw,172)!=crc(&raw[..172]) || raw[DOCUMENT_SIZE..].iter().any(|&b|b!=0){return Err(Error::Format);}
    let mut result=[0u8;DOCUMENT_BYTES];result[..2].copy_from_slice(&raw[8..10]);result[2..].copy_from_slice(&raw[12..172]);
    if !document_payload(&result){return Err(Error::Format);}Ok(result)
}
fn document_cut_mode(marker:&[u8;512],cut_enabled:bool)->Result<u8,Error>{
    // Explicit operator diagnostic admission AND a distinct exact test marker.
    // Normal document sessions cannot use a cut image; cut sessions cannot
    // interrupt a normal document image. User ABI cannot select a cut.
    let matches_marker=|name:&[u8]| &marker[..name.len()]==name && marker[name.len()..].iter().all(|&b|b==0);
    let cut=if !cut_enabled && matches_marker(DOCUMENT_MARKER){0}
        else if cut_enabled && matches_marker(DOCUMENT_CUT_OLD){1}
        else if cut_enabled && matches_marker(DOCUMENT_CUT_NEW){2}
        else{return Err(Error::Unsupported);};
    Ok(cut)
}
fn document_cut_probe()->Result<(),Error>{
    for (index,name) in [DOCUMENT_MARKER,DOCUMENT_CUT_OLD,DOCUMENT_CUT_NEW].into_iter().enumerate(){
        let mut marker=[0u8;512];marker[..name.len()].copy_from_slice(name);
        for enabled in [false,true]{
            let expected=if enabled==(index!=0){Ok(index as u8)}else{Err(Error::Unsupported)};
            if document_cut_mode(&marker,enabled)!=expected{return Err(Error::Format);}
        }
        // A nonzero suffix cannot be used to smuggle a new cut mode.
        marker[511]=1;
        if document_cut_mode(&marker,false)!=Err(Error::Unsupported)||document_cut_mode(&marker,true)!=Err(Error::Unsupported){return Err(Error::Format);}
    }
    if document_cut_mode(&[0;512],false)!=Err(Error::Unsupported)||document_cut_mode(&[0;512],true)!=Err(Error::Unsupported){return Err(Error::Format);}
    Ok(())
}
fn document_admit<Bk:Backend>(disk:&mut Device<Bk>,cut_enabled:bool,home:bool)->Result<u8,Error>{
    intent_nvme_admit(disk)?;
    let mut marker=[0u8;512];get(disk,DOCUMENT_MARKER_LBA,&mut marker)?;
    let cut=if home{if cut_enabled || !home_marker(&marker){return Err(Error::Unsupported);}0}else{document_cut_mode(&marker,cut_enabled)?};
    let mut legacy=[0;1024];get(disk,8128,&mut legacy)?;if legacy!=[0;1024]{return Err(Error::Format);}
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut d)?;fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;
    let (ino,file)=fs.lookup_entry("desktop.txt")?;
    if ino!=14 || file.mode!=0x8000 || file.links!=1 || file.size!=DOCUMENT_SIZE as u64 || file.used!=1 || file.blocks[0]!=254 || file.indirect!=0{return Err(Error::Format);}
    Ok(cut)
}
fn document_journal<Bk:Backend>(v:&mut Device<Bk>,h:&Header)->Result<(),Error>{
    parse(h)?;
    // Reject a foreign workspace record BEFORE any flush or recovery write.
    if count(h)!=1 || entry(h,0).0!=DOCUMENT_SECTOR{return Err(Error::Format);}
    let mut row=[0;1024];pair(v,h,0,&mut row)?;
    let old:&[u8;512]=row[..512].try_into().unwrap();let new:&[u8;512]=row[512..].try_into().unwrap();
    document_decode(old)?;document_decode(new)?;Ok(())
}
#[inline(never)]
pub(super) fn document_io<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,write:bool,record:&mut [u8;DOCUMENT_BYTES],cut_enabled:bool,home:bool)->Result<(),Error>{
    // Reject malformed user data before any I/O. Only a copied payload arrives.
    let next=if write{Some(document_encode(record)?)}else{None};
    let cut=document_admit(disk,cut_enabled,home)?;
    let expected={
        let mut v=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        let mut h=[0;512];get(&mut v,PART,&mut h)?;
        let recovered=if h==[0;512]{virgin(&mut v)?;None}
        else{
            document_journal(&mut v,&h)?;
            let (_,before)=workspace_inspect(&mut v)?;
            if recover(&mut v)?!=Some((before,before,1)){return Err(Error::Format);}
            Some(before)
        };
        let mut old=[0;512];get(&mut v,DOCUMENT_SECTOR,&mut old)?;document_decode(&old)?;
        let changed=next.is_some_and(|new|old!=new);
        let expected=if let Some(new)=next.filter(|_|changed){
                let h=prepare(&mut v,&[StagedSector{lba:DOCUMENT_SECTOR,bytes:new}])?;
                document_journal(&mut v,&h)?;
                if workspace_inspect(&mut v)?!=(h,0){return Err(Error::Format);}
                // Test-only interruption of the actual editor save path. The
                // prepared journal is durable. For NEW, flush and independently
                // reclassify the written endpoint before announcing the cut.
                if cut!=0{
                    let mask=u32::from(cut==2);
                    if mask==1{apply_prefix(&mut v,&h,1)?;flush(&mut v)?;}
                    if workspace_inspect(&mut v)?!=(h,mask){return Err(Error::Format);}
                    let adapter=v.into_inner();
                    if adapter.writes!=3+mask || adapter.flushes!=2+mask{return Err(Error::Format);}
                    serial::line(if mask==0{"ZEROOS_P6_DOCUMENT_CUT MASK=0 WRITES=3 FLUSHES=2"}else{"ZEROOS_P6_DOCUMENT_CUT MASK=1 WRITES=4 FLUSHES=3"});
                    crate::halt();
                }
                apply_prefix(&mut v,&h,1)?;flush(&mut v)?;
                if recover(&mut v)?!=Some((1,1,1)){return Err(Error::Format);}new
        }else{old};
        let adapter=v.into_inner();
        if adapter.writes!=3*(recovered.is_some() as u32)+7*(changed as u32)
            || adapter.flushes!=3*(recovered.is_some() as u32)+6*(changed as u32){return Err(Error::Format);}
        if let Some(mask)=recovered{serial::write("ZEROOS_P6_DOCUMENT_RECOVERED MASK=");serial::number(mask as u64);serial::line("");}
        if changed{serial::line("ZEROOS_P6_DOCUMENT_COMMITTED WRITES=7 FLUSHES=6");}
        else if write{serial::line("ZEROOS_P6_DOCUMENT_UNCHANGED");}
        expected
    };
    // Read through the mounted ext2 file, not just the raw target sector.
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
    let mut actual=[0u8;512];if fs.read_range("desktop.txt",0,&mut actual[..DOCUMENT_SIZE])?!=DOCUMENT_SIZE || actual!=expected{return Err(Error::Io);}
    let verified=document_decode(&actual)?;if write && verified!=*record{return Err(Error::Io);}*record=verified;
    serial::line(if write{"ZEROOS_P6_DOCUMENT_SAVE_VERIFIED"}else{"ZEROOS_P6_DOCUMENT_OPEN_VERIFIED"});Ok(())
}

// A valid CRC/geometry and two consistent ext2 endpoints are not sufficient
// to grant a GUI recovery write: the record must be reproducible by exactly
// one legal scoped command. Reconstruct the old endpoint read-only, infer the
// namespace delta and replay the existing mutation engine in scratch RAM.
#[derive(Clone,Copy,PartialEq,Eq)]
struct DesktopEntry{ name:[u8;16],name_len:usize,data:[u8;32],data_len:usize }
impl DesktopEntry{
    const EMPTY:Self=Self{name:[0;16],name_len:0,data:[0;32],data_len:0};
    fn name(&self)->Result<&str,Error>{core::str::from_utf8(&self.name[..self.name_len]).map_err(|_|Error::Format)}
    fn data(&self)->&[u8]{&self.data[..self.data_len]}
}
#[inline(never)]
fn desktop_endpoint<Bk:Backend>(volume:&mut Device<Bk>,h:&Header,new:bool,entries:&mut [DesktopEntry;64])->Result<usize,Error>{
    let mut view=Device::new(Endpoint{volume,header:h,new}).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut view)?;let root=fs.inode(2)?;
    let mut len=0;let mut bad=false;
    fs.scan_dir(2,2,&root,|bytes,_,kind|{
        let Ok(name)=core::str::from_utf8(bytes) else{bad=true;return true;};
        if !crate::vfs::desktop_file_name(name){return false;}
        if kind!=0x8000 || len==entries.len(){bad=true;return true;}
        entries[len].name[..bytes.len()].copy_from_slice(bytes);entries[len].name_len=bytes.len();len+=1;false
    })?;
    if bad{return Err(Error::Format);}
    for i in 0..len{
        let mut entry=entries[i];
        // Copy the name to a local value so the destination buffer can be
        // borrowed mutably without aliasing the entry's name borrow.
        let names=entry.name;let name=core::str::from_utf8(&names[..entry.name_len]).map_err(|_|Error::Format)?;
        let size=fs.stat_file(name)?;if size>32{return Err(Error::Format);}
        if fs.read_range(name,0,&mut entry.data[..size as usize])?!=size as usize{return Err(Error::Format);}
        entry.data_len=size as usize;entries[i]=entry;
    }
    Ok(len)
}
#[inline(never)]
fn desktop_replay<Bk:Backend>(volume:&mut Device<Bk>,h:&Header,old:&[DesktopEntry],new:&[DesktopEntry])->Result<(),Error>{
    use crate::vfs::Mutation as M;
    let mut removed=None;let mut added=None;
    for entry in old{
        match new.iter().find(|e|e.name==entry.name){
            Some(e) if e==entry=>{},Some(_)=>return Err(Error::Format),
            None=>{if removed.replace(entry).is_some(){return Err(Error::Format);}}
        }
    }
    for entry in new{
        if !old.iter().any(|e|e.name==entry.name){if added.replace(entry).is_some(){return Err(Error::Format);}}
    }
    let op=match (removed,added){
        (None,Some(a))=>{
            let name=a.name()?;let data=a.data();
            let create=2+name.len()+(if data.is_empty(){0}else{1+data.len()})<=32 && data.iter().all(|v|(32..=126).contains(v));
            if !create && !old.iter().any(|e|e.data()==data && 3+e.name_len+a.name_len<=32){return Err(Error::Format);}
            // life_copy uses life_create with the exact source bytes. Once a
            // legal source is established, both generate the same sectors.
            M::Create(name,data)
        },
        (Some(r),None)=>M::RemoveFile(r.name()?),
        (Some(r),Some(a)) if r.data()==a.data() && 3+r.name_len+a.name_len<=32=>M::Rename(r.name()?,a.name()?),
        _=>return Err(Error::Format),
    };
    let mut stage=Scratch::with_source(Endpoint{volume,header:h,new:false},STAGE_SECTORS)?;
    stage.apply_mutation(op).map_err(|_|Error::Format)?;
    let mut changed=0;let mut before=[0u8;512];let mut row=[0u8;1024];
    for i in 0..stage.len{
        let p=stage.pages[i];stage.source.read_raw(p.lba,1,&mut before).map_err(|_|Error::Io)?;
        if p.bytes==before{continue;}
        let j=(0..count(h)).find(|&j|entry(h,j).0==p.lba).ok_or(Error::Format)?;
        pair(&mut *stage.source.volume,h,j,&mut row)?;
        if row[..512]!=before || row[512..]!=p.bytes{return Err(Error::Format);}
        changed+=1;
    }
    if changed!=count(h){return Err(Error::Format);}
    Ok(())
}
#[inline(never)]
fn desktop_namespace_attach<Bk:crate::block::WriteBackend>(volume:&mut Device<Bk>)->Result<Option<(u32,u32,usize)>,Error>{
    let mut header=[0u8;512];get(volume,PART,&mut header)?;
    if header==[0;512]{virgin(volume)?;return Ok(None);}
    // Existing inspector checks sorted targets, all CRCs and current bytes,
    // zero tail and both reconstructed endpoint ownership/metadata audits.
    let (h,before)=workspace_inspect(volume)?;
    let mut old=[DesktopEntry::EMPTY;64];let mut new=[DesktopEntry::EMPTY;64];
    let n=desktop_endpoint(volume,&h,false,&mut old)?;let m=desktop_endpoint(volume,&h,true,&mut new)?;
    desktop_replay(volume,&h,&old[..n],&new[..m])?;
    serial::line("ZEROOS_P6_FILES_RECOVERY_SCOPE_OK");
    let target=if before==full(count(&h)){before}else{0};
    if recover(volume)?!=Some((before,target,count(&h))){return Err(Error::Format);}
    virgin(volume)?;
    Ok(Some((before,target,count(&h))))
}

fn home_marker(marker:&[u8;512])->bool{
    &marker[..HOME_MARKER.len()]==HOME_MARKER && marker[HOME_MARKER.len()..].iter().all(|&b|b==0)
}
fn home_marker_probe()->Result<(),Error>{
    let mut m=[0;512];m[..HOME_MARKER.len()].copy_from_slice(HOME_MARKER);
    if !home_marker(&m) || document_cut_mode(&m,false).is_ok() || desktop_files_cut_mode(&m,false).is_ok(){return Err(Error::Format);}
    m[511]=1;if home_marker(&m) || home_marker(&[0;512]){return Err(Error::Format);}
    for name in [DOCUMENT_MARKER,DOCUMENT_CUT_OLD,DOCUMENT_CUT_NEW,b"ZEROOS DESKTOP FILES V1".as_slice(),b"ZEROOS DESKTOP FILES CUT OLD V1",b"ZEROOS DESKTOP FILES CUT NEW V1"]{
        let mut m=[0;512];m[..name.len()].copy_from_slice(name);if home_marker(&m){return Err(Error::Format);}
    }Ok(())
}
// Check the fixed document mapping and its entire record in either read-only
// endpoint. The namespace capability may never alter this protected record.
#[inline(never)]
fn home_document<Bk:Backend>(fs:&mut Ext2<'_,Bk>,raw:&[u8;512])->Result<(),Error>{
    let (ino,file)=fs.lookup_entry("desktop.txt")?;
    if ino!=14 || file.mode!=0x8000 || file.links!=1 || file.size!=DOCUMENT_SIZE as u64 || file.used!=1 || file.blocks[0]!=254 || file.indirect!=0{return Err(Error::Format);}
    let mut actual=[0u8;DOCUMENT_SIZE];if fs.read_range("desktop.txt",0,&mut actual)?!=DOCUMENT_SIZE || actual[..]!=raw[..DOCUMENT_SIZE]{return Err(Error::Format);}
    document_decode(raw)?;Ok(())
}
#[inline(never)]
fn home_recover<Bk:crate::block::WriteBackend>(v:&mut Device<Bk>)->Result<Option<(bool,u32,u32,usize)>,Error>{
    let mut h=[0;512];get(v,PART,&mut h)?;
    if h==[0;512]{virgin(v)?;return Ok(None);}
    let (h,before)=workspace_inspect(v)?;
    for new in [false,true]{
        let mut view=Device::new(Endpoint{volume:&mut *v,header:&h,new}).map_err(|_|Error::Io)?;
        let mut raw=[0;512];get(&mut view,DOCUMENT_SECTOR,&mut raw)?;
        let mut fs=Ext2::mount(&mut view)?;home_document(&mut fs,&raw)?;
    }
    let doc=count(&h)==1 && entry(&h,0).0==DOCUMENT_SECTOR;
    if doc{document_journal(v,&h)?;}
    else{
        let mut old=[DesktopEntry::EMPTY;64];let mut new=[DesktopEntry::EMPTY;64];
        let n=desktop_endpoint(v,&h,false,&mut old)?;let m=desktop_endpoint(v,&h,true,&mut new)?;
        desktop_replay(v,&h,&old[..n],&new[..m])?;
    }
    let n=count(&h);let after=if before==full(n){before}else{0};
    if recover(v)?!=Some((before,after,n)){return Err(Error::Format);}virgin(v)?;
    Ok(Some((doc,before,after,n)))
}
#[inline(never)]
pub(super) fn home_attach<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>)->Result<(),Error>{
    intent_nvme_admit(disk)?;let mut marker=[0;512];get(disk,DOCUMENT_MARKER_LBA,&mut marker)?;
    if !home_marker(&marker){return Err(Error::Unsupported);}
    let mut legacy=[0;1024];get(disk,8128,&mut legacy)?;if legacy!=[0;1024]{return Err(Error::Format);}
    let mut v=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
    let recovery=home_recover(&mut v);let adapter=v.into_inner();
    if recovery.is_err() && adapter.writes==0 && adapter.flushes==0{serial::line("ZEROOS_P6_HOME_REJECT WRITES=0 FLUSHES=0");}
    let receipt=recovery?;
    if let Some((_,before,after,n))=receipt{
        let writes=1+2*n as u32+if before!=after{before.count_ones()}else{0};
        if adapter.writes!=writes || adapter.flushes!=3{return Err(Error::Format);}
    }else if adapter.writes!=0 || adapter.flushes!=0{return Err(Error::Format);}
    let disk=adapter.disk;let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    let mut raw=[0;512];get(disk,NVME_EXT2_FIRST+DOCUMENT_SECTOR,&mut raw)?;
    let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;
    let mut fs=Ext2::mount(&mut d)?;fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;home_document(&mut fs,&raw)?;
    if let Some((doc,before,after,_))=receipt{
        serial::write(if doc{"ZEROOS_P6_HOME_RECOVER DOCUMENT BEFORE="}else{"ZEROOS_P6_HOME_RECOVER FILES BEFORE="});serial::number(before as u64);
        serial::write(" AFTER=");serial::number(after as u64);serial::line("");
    }
    serial::line("ZEROOS_P6_HOME_ATTACHED");Ok(())
}

fn desktop_files_cut_mode(marker:&[u8;512],enabled:bool)->Result<u8,Error>{
    let matches_marker=|name:&[u8]| &marker[..name.len()]==name && marker[name.len()..].iter().all(|&b|b==0);
    if !enabled && matches_marker(b"ZEROOS DESKTOP FILES V1"){Ok(0)}
    else if enabled && matches_marker(b"ZEROOS DESKTOP FILES CUT OLD V1"){Ok(1)}
    else if enabled && matches_marker(b"ZEROOS DESKTOP FILES CUT NEW V1"){Ok(2)}
    else{Err(Error::Unsupported)}
}
fn desktop_files_cut_probe()->Result<(),Error>{
    let modes:[&[u8];3]=[b"ZEROOS DESKTOP FILES V1",b"ZEROOS DESKTOP FILES CUT OLD V1",b"ZEROOS DESKTOP FILES CUT NEW V1"];
    for (i,name) in modes.into_iter().enumerate(){
        let mut marker=[0u8;512];marker[..name.len()].copy_from_slice(name);
        for enabled in [false,true]{
            let expected=if enabled==(i!=0){Ok(i as u8)}else{Err(Error::Unsupported)};
            if desktop_files_cut_mode(&marker,enabled)!=expected{return Err(Error::Format);}
        }
        marker[511]=1;
        if desktop_files_cut_mode(&marker,false)!=Err(Error::Unsupported)||desktop_files_cut_mode(&marker,true)!=Err(Error::Unsupported){return Err(Error::Format);}
    }
    if desktop_files_cut_mode(&[0;512],false)!=Err(Error::Unsupported)||desktop_files_cut_mode(&[0;512],true)!=Err(Error::Unsupported){return Err(Error::Format);}
    Ok(())
}
// GUI namespace admission is separate from document and diagnostic cut modes.
// Recover only a fully audited and exactly replayable scoped mutation.
#[inline(never)]
pub(super) fn desktop_files<Bk:crate::block::WriteBackend>(disk:&mut Device<Bk>,command:crate::vfs::DesktopFileCommand<'_>,out:&mut [u8;32],cut_enabled:bool,home:bool)->Result<usize,Error>{
    use crate::vfs::{DesktopFileCommand as C,Mutation as M,desktop_file_name};
    intent_nvme_admit(disk)?;
    let mut marker=[0u8;512];get(disk,DOCUMENT_MARKER_LBA,&mut marker)?;
    let cut=if home{if cut_enabled || !home_marker(&marker){return Err(Error::Unsupported);}home_attach(disk)?;0}else{desktop_files_cut_mode(&marker,cut_enabled)?};
    if cut!=0{match command{
        C::Open(_)|C::List(_)=>{},
        C::Create(name,data) if name=="user-a" && data==b"hello"=>{},
        _=>return Err(Error::Unsupported),
    }}
    let mut legacy=[0;1024];get(disk,8128,&mut legacy)?;if legacy!=[0;1024]{return Err(Error::Format);}
    {
        let mut volume=Device::new(Volume{disk,workspace:true,reject_only:false,writes:0,flushes:0}).map_err(|_|Error::Io)?;
        let result=desktop_namespace_attach(&mut volume);let v=volume.into_inner();
        if result.is_err() && v.writes==0 && v.flushes==0{serial::line("ZEROOS_P6_FILES_RECOVERY_REJECT WRITES=0 FLUSHES=0");}
        if let Some((before,after,n))=result?{
            let writes=1+2*n as u32+if before!=after{before.count_ones()}else{0};
            if v.writes!=writes || v.flushes!=3{return Err(Error::Format);}
            serial::write("ZEROOS_P6_FILES_RECOVERED BEFORE=");serial::number(before as u64);
            serial::write(" AFTER=");serial::number(after as u64);serial::write(" WRITES=");serial::number(writes as u64);serial::line(" FLUSHES=3");
        }else if v.writes!=0 || v.flushes!=0{return Err(Error::Format);}
    }
    let part=crate::gpt::runtime_partition(disk,4).ok_or(Error::Format)?;
    {
        let mut d=crate::gpt::volume(disk,part).map_err(|_|Error::Io)?;let mut fs=Ext2::mount(&mut d)?;
        fs.audit_ownership()?;fs.audit_backup_metadata()?;fs.free_plan()?;
        match command{
            C::List(index)=>{
                let mut n=0usize;
                for i in 0..64{
                    let Some(entry)=fs.entry_metadata("",Some(i))? else{break;};let raw=entry.encode();
                    let bytes=&raw[16..16+raw[9] as usize];let Ok(s)=core::str::from_utf8(bytes) else{continue;};
                    if raw[8]==1 && desktop_file_name(s){if n==index{out[..bytes.len()].copy_from_slice(bytes);return Ok(bytes.len());}n+=1;}
                }return Ok(0);
            },
            C::Open(path)=>{let size=fs.stat_file(path)?;if size>32{return Err(Error::Unsupported);}let n=fs.read_range(path,0,&mut out[..size as usize])?;if n!=size as usize || !out[..n].iter().all(|v|(32..=126).contains(v)){return Err(Error::Format);}return Ok(n);},
            C::Copy(path,_)|C::Rename(path,_)|C::Delete(path)=>{let size=fs.stat_file(path)?;if size>32{return Err(Error::Unsupported);}},
            C::Create(_,_)=>{},
        }
    }
    let op=match command{C::Create(a,b)=>M::Create(a,b),C::Copy(a,b)=>M::Copy(a,b),C::Rename(a,b)=>M::Rename(a,b),C::Delete(a)=>M::RemoveFile(a),_=>return Err(Error::Unsupported)};
    if workspace_commit(disk,core::iter::once(op),cut)?!=1{return Err(Error::Format);}
    serial::line("ZEROOS_P6_FILES_MUTATION_VERIFIED");Ok(0)
}
