//! QEMU-only NVMe polling driver. Read queues persist across scoped BSP sessions; writes remain fixture-only.
use core::{arch::asm, ptr::{read_volatile, write_volatile}};
use crate::{block::{Backend, Device, Error, Geometry, WriteBackend}, memory::EarlyAllocator,
    paging::{self, MmioPage}, pci, serial, timer, uefi::MemoryMap};
const DEPTH: u32 = 4;
pub(crate) const BLOCKS: u64 = 145953;
const PAGE: u64 = 4096;
const SCRATCH_LBA: u64 = 8190;
const NOTE_LBA: u64 = 293;
const SETTINGS_LBA: u64 = 294;
// Unreachable namespace LBAs used only as explicit diagnostic session selectors.
const EXT2_WRITE_TARGET:u64=u64::MAX-1;
const EXT2_REOPEN_TARGET:u64=u64::MAX-2;
const EXT2_LIFE_RESET_TARGET:u64=u64::MAX-3;
const EXT2_LIFE_WRITE_TARGET:u64=u64::MAX-4;
const EXT2_LIFE_REOPEN_TARGET:u64=u64::MAX-5;
const EXT2_LIFE_CUT_TARGET:u64=u64::MAX-6;
const EXT2_LIFE_ROLLBACK_TARGET:u64=u64::MAX-7;
const EXT2_INTENT_TARGET:u64=u64::MAX-8;
const EXT2_INTENT_COMMIT_TARGET:u64=u64::MAX-9;
const EXT2_SECTOR_COLD_TARGET:u64=u64::MAX-10;
const EXT2_WORKSPACE_TARGET:u64=u64::MAX-11;
const EXT2_DOCUMENT_TARGET:u64=u64::MAX-12;
fn log(label: &str, value: u64) { serial::write(label); serial::number(value); serial::line(""); }
unsafe fn load(base: u64, offset: u64) -> u32 { read_volatile((base + offset) as *const u32) }
unsafe fn store(base: u64, offset: u64, v: u32) { write_volatile((base + offset) as *mut u32, v); }
unsafe fn byte(base: u64, offset: u64) -> u8 { read_volatile((base+offset) as *const u8) }
unsafe fn clear(base: u64) { for i in 0..PAGE/4 { store(base, i*4, 0); } }
unsafe fn fence() { asm!("mfence", options(nostack, preserves_flags)); }
#[derive(Clone,Copy,PartialEq,Eq)]
struct Pending {cid:u32,tail:u32,start:u64,timeout:u64}
struct Queue { sq: u64, cq: u64, id: u32, tail: u32, head: u32, phase: u32, cid: u32,
    pending:Option<Pending>, failed:bool }
impl Queue {
    fn new(sq:u64,cq:u64,id:u32)->Self {
        Self{sq,cq,id,tail:0,head:0,phase:1,cid:0,pending:None,failed:false}
    }
    fn quiescent(&self)->bool { !self.failed && self.pending.is_none() && self.head==self.tail }
    // A single reserved DMA buffer still limits this queue to one command.
    // Publish the ownership token before ringing SQ; duplicate begin is inert.
    unsafe fn begin(&mut self,regs:&MmioPage,db:&MmioPage,mut cmd:[u32;16])->bool {
        if !self.quiescent() {return false;}
        let rate=timer::calibrated_tsc_rate();
        if rate==0 || !regs.read32(0x1c).is_some_and(|s|s&3==1) {
            self.failed=true;return false;
        }
        self.cid=(self.cid+1)&0xffff;
        cmd[0]|=self.cid<<16;
        for (i,v) in cmd.iter().enumerate() {store(self.sq,u64::from(self.tail)*64+i as u64*4,*v);}
        fence();
        self.tail=(self.tail+1)%DEPTH;
        self.pending=Some(Pending{cid:self.cid,tail:self.tail,start:timer::tsc(),timeout:rate.saturating_mul(3)});
        if !db.write32(self.id as usize*8,self.tail) {self.failed=true;return false;}
        true
    }
    // One bounded observation; no busy wait here. A failed token is retained
    // until controller reset, so uncertain DMA ownership cannot be reused.
    unsafe fn poll(&mut self,regs:&MmioPage,db:&MmioPage)->Result<bool,()> {
        if self.failed {return Err(());}
        let Some(p)=self.pending else {return Err(());};
        if !regs.read32(0x1c).is_some_and(|s|s&3==1) {self.failed=true;return Err(());}
        if timer::tsc().wrapping_sub(p.start)>=p.timeout {
            self.failed=true;serial::line("NVME COMMAND TIMEOUT");return Err(());
        }
        let cqe=u64::from(self.head)*16;
        let status=load(self.cq,cqe+12);
        if (status>>16)&1!=self.phase {return Ok(false);}
        fence();
        let sq=load(self.cq,cqe+8);
        if status&0xffff!=p.cid || (status>>17)&0x7ff!=0 || sq>>16!=self.id || sq&0xffff!=p.tail
            || self.cid!=p.cid || self.tail!=p.tail {
            self.failed=true;
            log("NVME CQ STATUS: ",status as u64);log("NVME CQ SQ: ",sq as u64);
            return Err(());
        }
        let head=(self.head+1)%DEPTH;
        if !db.write32(self.id as usize*8+4,head) {self.failed=true;return Err(());}
        self.head=head;
        if self.head==0 {self.phase^=1;}
        self.pending=None;
        Ok(true)
    }
    unsafe fn wait(&mut self,regs:&MmioPage,db:&MmioPage)->bool {
        loop {
            match self.poll(regs,db) {
                Ok(true)=>return true,
                Ok(false)=>core::hint::spin_loop(),
                Err(())=>return false,
            }
        }
    }
    // Compatibility adapter until the terminal and task I/O paths can yield.
    unsafe fn submit(&mut self,regs:&MmioPage,db:&MmioPage,cmd:[u32;16])->bool {
        self.begin(regs,db,cmd) && self.wait(regs,db)
    }
}
fn command(op: u32, nsid: u32, prp: u64, dw10: u32, dw11: u32, dw12: u32) -> [u32;16] {
    let mut c = [0;16]; c[0]=op; c[1]=nsid; c[6]=prp as u32; c[7]=(prp>>32) as u32;
    c[10]=dw10; c[11]=dw11; c[12]=dw12; c
}
unsafe fn ready(regs: &MmioPage, enabled: bool) -> bool {
    let start=timer::tsc(); let rate=timer::calibrated_tsc_rate();
    if rate == 0 { return false; }
    while timer::tsc().wrapping_sub(start) < rate.saturating_mul(5) {
        let Some(s)=regs.read32(0x1c) else {return false;};
        if s==u32::MAX {return false;}
        if s & 2 != 0 && enabled { return false; }
        if (s & 1 != 0)==enabled { return true; }
        core::hint::spin_loop();
    }
    false
}
// No DMA buffer can be cleared or handed to a fresh queue until RDY=0.
unsafe fn stop_controller(regs:&MmioPage)->bool {
    regs.write32(0x14,0) && ready(regs,false)
}
unsafe fn reg64(regs: &MmioPage, offset: usize, value: u64) -> bool {
    regs.write32(offset,value as u32) && regs.write32(offset+4,(value>>32) as u32)
}
struct Nvme<'a> { regs:&'a MmioPage, db:&'a MmioPage, io:Queue, data:u64, commands:u32, failed:bool, write_target:u64,
    cache:Option<&'a mut [CacheEntry;CACHE_SLOTS]>, logical_reads:u32, cache_hits:u32 }
impl Backend for Nvme<'_> {
    fn geometry(&self)->Geometry { Geometry { blocks:BLOCKS,block_bytes:512,max_transfer:2 } }
    fn read_raw(&mut self,lba:u64,count:u32,dst:&mut [u8])->Result<(),Error> {
        if self.failed { return Err(Error::Io); }
        if count==0 || count>2 || lba>=BLOCKS || u64::from(count)>BLOCKS-lba || dst.len()!=count as usize*512 { return Err(Error::Range); }
        self.logical_reads+=1;
        // A two-sector read is a hit only when both sectors are present.
        // Partial hits preserve the existing one-command DMA transfer.
        if let Some(cache)=self.cache.as_ref() {
            if (0..u64::from(count)).all(|i|cache[cache_slot(lba+i)].lba==lba+i) {
                for (i,chunk) in dst.chunks_exact_mut(512).enumerate() {
                    chunk.copy_from_slice(&cache[cache_slot(lba+i as u64)].bytes);
                }
                self.cache_hits+=1;
                return Ok(());
            }
        }
        unsafe {
            for i in 0..PAGE { write_volatile((self.data+i) as *mut u8,0xa5); }
            self.commands+=1;
            let c=command(2,1,self.data,lba as u32,(lba>>32) as u32,count-1);
            if !self.io.submit(self.regs,self.db,c) || (dst.len() as u64..PAGE).any(|i|byte(self.data,i)!=0xa5) {
                self.failed=true; return Err(Error::Io);
            }
            for (i,b) in dst.iter_mut().enumerate() { *b=byte(self.data,i as u64); }
        }
        if let Some(cache)=self.cache.as_mut() {
            for (i,chunk) in dst.chunks_exact(512).enumerate() {
                let key=lba+i as u64;
                let mut bytes=[0u8;512];bytes.copy_from_slice(chunk);
                cache[cache_slot(key)]=CacheEntry{lba:key,bytes};
            }
        }
        Ok(())
    }
}
impl WriteBackend for Nvme<'_> {
    fn write_raw(&mut self,lba:u64,count:u32,src:&[u8])->Result<(),Error>{
        if self.failed {return Err(Error::Io);}
        // Only the explicitly selected fixture sector is writable.
        let permitted=if self.write_target==EXT2_WRITE_TARGET || self.write_target==EXT2_LIFE_RESET_TARGET{crate::ext2::fixture_write_allowed(lba)}
            else if matches!(self.write_target,EXT2_LIFE_WRITE_TARGET|EXT2_LIFE_CUT_TARGET|EXT2_LIFE_ROLLBACK_TARGET){crate::ext2::fixture_life_write_allowed(lba)}
            else if self.write_target==EXT2_INTENT_TARGET{crate::ext2::fixture_intent_write_allowed(lba)}
            else if self.write_target==EXT2_INTENT_COMMIT_TARGET{crate::ext2::fixture_sector_journal_write_allowed(lba)}
            else if self.write_target==EXT2_SECTOR_COLD_TARGET{crate::ext2::fixture_sector_journal_write_allowed(lba)}
            else if self.write_target==EXT2_WORKSPACE_TARGET{crate::ext2::fixture_workspace_write_allowed(lba)}
            else if self.write_target==EXT2_DOCUMENT_TARGET{crate::ext2::desktop_document_write_allowed(lba)}
            else {lba==self.write_target};
        if self.cache.is_some() || !permitted || count!=1 {return Err(Error::Range);}
        if src.len()!=512 {return Err(Error::Buffer);}
        unsafe {
            for i in 0..PAGE {write_volatile((self.data+i) as *mut u8,0xa5);}
            for (i,&v) in src.iter().enumerate(){write_volatile((self.data+i as u64) as *mut u8,v);}
            self.commands+=1;
            // NVM Write, namespace 1, one block, FUA. No PRP2 needed.
            if !self.io.submit(self.regs,self.db,command(1,1,self.data,lba as u32,(lba>>32) as u32,1<<30))
                || !src.iter().enumerate().all(|(i,&v)|byte(self.data,i as u64)==v)
                || (512..PAGE).any(|i|byte(self.data,i)!=0xa5){self.failed=true;return Err(Error::Io);}
        }
        Ok(())
    }
    fn flush_raw(&mut self)->Result<(),Error>{
        if self.failed || self.cache.is_some() {return Err(Error::Io);}
        self.commands+=1;
        if !unsafe {self.io.submit(self.regs,self.db,command(0,1,0,0,0,0))}{self.failed=true;return Err(Error::Io);}
        Ok(())
    }
}
#[inline(never)]
unsafe fn open<'a>(regs:&'a MmioPage,db:&'a MmioPage,p:[u64;5])->Option<Nvme<'a>> {
    let cap= u64::from(regs.read32(0).unwrap_or(0)) | (u64::from(regs.read32(4).unwrap_or(0))<<32);
    let vs=regs.read32(8).unwrap_or(0);
    log("NVME CAP: ",cap); log("NVME VERSION: ",vs as u64);
    // NVM command set, 4 KiB MPS, 4 byte doorbell stride, >=4 entries.
    if cap&0xffff < u64::from(DEPTH-1) || cap&(1<<37)==0 || (cap>>32)&15!=0 || (cap>>48)&15!=0 || vs>>16==0 { return None; }
    serial::line("NVME_CAP_SELF_TEST_OK");
    if !stop_controller(regs) { return None; }
    serial::line("NVME_RESET_SELF_TEST_OK");
    for &page in &p { clear(page); }
    let [asq,acq,iosq,iocq,data]=p;
    if !regs.write32(0x0c,u32::MAX) || !regs.write32(0x24,(DEPTH-1)|((DEPTH-1)<<16))
        || !reg64(regs,0x28,asq) || !reg64(regs,0x30,acq) { return None; }
    fence();
    if !regs.write32(0x14,0x0046_0001) || !ready(regs,true) { return None; }
    serial::line("NVME_ADMIN_QUEUE_SELF_TEST_OK");
    let mut admin=Queue::new(asq,acq,0);
    if !admin.submit(regs,db,command(6,0,data,1,0,0)) { return None; }
    let serial_ok=b"ZEROOSNVME".iter().enumerate().all(|(i,&b)| byte(data,4+i as u64)==b);
    let nn=load(data,516);
    log("NVME NAMESPACES: ",nn as u64);
    serial::write("NVME MODEL: "); for i in 24..64 { let b=byte(data,i); if !(32..=126).contains(&b) { return None; } serial::write_byte(b); } serial::line("");
    if !serial_ok || nn==0 { return None; }
    serial::line("NVME_IDENTIFY_CONTROLLER_SELF_TEST_OK");
    clear(data);
    if !admin.submit(regs,db,command(6,1,data,0,0,0)) { return None; }
    let nsze=u64::from(load(data,0)) | (u64::from(load(data,4))<<32);
    let flbas=byte(data,26);
    if flbas & 0xf0 !=0 || flbas&15 > byte(data,25) { return None; }
    let lbaf=load(data,128+u64::from(flbas&15)*4);
    log("NVME NAMESPACE BLOCKS: ",nsze); log("NVME LBA FORMAT: ",lbaf as u64);
    if nsze!=BLOCKS || lbaf&0xffff!=0 || (lbaf>>16)&255!=9 { return None; }
    serial::line("NVME_IDENTIFY_NAMESPACE_SELF_TEST_OK");
    // Set number of queues (one SQ and one CQ, zero based), create CQ/SQ.
    if !admin.submit(regs,db,command(9,0,0,7,0,0))
        || !admin.submit(regs,db,command(5,0,iocq,1|((DEPTH-1)<<16),1,0))
        || !admin.submit(regs,db,command(1,0,iosq,1|((DEPTH-1)<<16),0x0001_0001,0)) { return None; }
    if admin.phase!=0 || admin.head!=1 { return None; }
    serial::line("NVME_IO_QUEUE_SELF_TEST_OK");
    Some(Nvme { regs,db,io:Queue::new(iosq,iocq,1),data,commands:0,failed:false,write_target:u64::MAX,cache:None,logical_reads:0,cache_hits:0 })
}
// Diagnostic only. Exercise a real controller error, followed by an
// intentionally unserviced read deadline. Never send an out-of-range write.
// Runtime failures still fail closed: no automatic replay of ambiguous I/O.
unsafe fn recovery_test(regs:&MmioPage,db:&MmioPage,p:[u64;5])->bool {
    let Some(mut backend)=open(regs,db,p) else {return false;};
    let read=command(2,1,backend.data,7,0,0);
    for i in 0..PAGE {write_volatile((backend.data+i) as *mut u8,0xa5);}
    // Bypass the normal block range guard ONLY to observe a real NVMe
    // LBA Out Of Range completion on this disposable namespace.
    if !backend.io.begin(regs,db,command(2,1,backend.data,BLOCKS as u32,(BLOCKS>>32) as u32,0)) {return false;}
    let token=backend.io.pending;
    if backend.io.wait(regs,db) {return false;}
    let status=load(backend.io.cq,12);
    fence();
    let sq=load(backend.io.cq,8);
    if token.is_none() || !backend.io.failed || backend.io.pending!=token
        || backend.io.head!=0 || backend.io.tail!=1 || backend.io.cid!=1
        || status&0xffff!=1 || (status>>16)&1!=1 || (status>>17)&0x7ff!=0x80
        || sq>>16!=1 || sq&0xffff!=1
        || backend.io.begin(regs,db,read) || backend.io.poll(regs,db)!=Err(())
        || backend.io.pending!=token || (0..PAGE).any(|i|byte(backend.data,i)!=0xa5) {return false;}
    serial::line("ZEROOS_P3_NVME_ERROR SC=128 CID=1");
    // Discard the poisoned software queue. Stop and disable bus mastering
    // before any reserved DMA page is cleared by open().
    let stopped=stop_controller(regs);
    let disabled=pci::nvme_enable_dma(false);
    if !stopped || !disabled {return false;}
    serial::line("ZEROOS_P3_NVME_RECOVERY_STOP ERROR");
    if !pci::nvme_enable_dma(true) {return false;}
    let Some(mut backend)=open(regs,db,p) else {return false;};
    let mut out=[0u8;512];
    if backend.read_raw(7,1,&mut out)!=Ok(()) || backend.io.cid!=1 || !backend.io.quiescent()
        || !out.iter().enumerate().all(|(i,&v)|v==((7*31+i*17+(i>>8)*13) as u8)) {return false;}
    serial::line("ZEROOS_P3_NVME_AFTER_ERROR_READ_OK CID=1");
    // Deliberately defer polling a submitted valid read until the original
    // three-second production deadline. This is a deadline injection,
    // NOT evidence that the controller itself hung.
    if !backend.io.begin(regs,db,read) {return false;}
    let Some(token)=backend.io.pending else {return false;};
    let rate=timer::calibrated_tsc_rate();
    if rate==0 || token.timeout!=rate.saturating_mul(3) {return false;}
    while timer::tsc().wrapping_sub(token.start)<token.timeout {core::hint::spin_loop();}
    if backend.io.poll(regs,db)!=Err(()) || !backend.io.failed || backend.io.pending!=Some(token)
        || backend.io.head!=1 || backend.io.tail!=2 || backend.io.cid!=2
        || backend.io.begin(regs,db,read) || backend.io.poll(regs,db)!=Err(())
        || backend.io.pending!=Some(token) {return false;}
    let elapsed=timer::ticks_us(timer::tsc().wrapping_sub(token.start),rate)/1000;
    if elapsed<3000 {return false;}
    log("ZEROOS_P3_NVME_DEADLINE_MS: ",elapsed);
    let stopped=stop_controller(regs);
    let disabled=pci::nvme_enable_dma(false);
    if !stopped || !disabled {return false;}
    serial::line("ZEROOS_P3_NVME_RECOVERY_STOP DEADLINE");
    // run() opens a fresh controller and proves the real split read and
    // all subsequent filesystem fixtures. No old command is replayed.
    pci::nvme_enable_dma(true)
}
#[inline(never)]
unsafe fn run(regs:&MmioPage,db:&MmioPage,p:[u64;5], app:&mut [u8], app_len:&mut usize,catalog:&mut crate::files::Catalog)->bool {
    if !recovery_test(regs,db,p) {return false;}
    let Some(mut backend)=open(regs,db,p) else {return false;};
    // Exercise the real split API on the first existing fixture read.
    // A second begin must not overwrite the outstanding command or DMA.
    for i in 0..PAGE {write_volatile((backend.data+i) as *mut u8,0xa5);}
    if !backend.io.begin(regs,db,command(2,1,backend.data,7,0,0)) {return false;}
    backend.commands+=1;
    let token=backend.io.pending;
    if token.is_none() || backend.io.begin(regs,db,command(2,1,backend.data,23,0,0))
        || backend.io.pending!=token || backend.io.cid!=1 || backend.io.tail!=1 || backend.io.head!=0 {return false;}
    match backend.io.poll(regs,db) {
        Ok(true)=>{},
        Ok(false)=>{if !backend.io.wait(regs,db) {return false;}},
        Err(())=>return false,
    }
    if !backend.io.quiescent() || backend.io.head!=1 || backend.io.phase!=1
        || backend.io.poll(regs,db)!=Err(()) || !backend.io.quiescent()
        || (0..512).any(|i|byte(backend.data,i)!=((7*31+i*17+(i>>8)*13) as u8))
        || (512..PAGE).any(|i|byte(backend.data,i)!=0xa5) {return false;}
    serial::line("ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1");
    let Ok(mut dev)=Device::new(backend) else {return false;};
    let mut out=[0u8;1024]; let mut scratch=[0u8;512];
    if dev.capacity()!=Ok(74727936) { return false; }
    for lba in [23u64,7,24,7] {
        let count=if lba==23 {2} else {1}; let bytes=count as usize*512;
        if dev.read_blocks(lba,count,&mut out[..bytes]).is_err() { return false; }
        if !out[..bytes].iter().enumerate().all(|(i,&v)| v==((lba+i as u64/512)*31+(i as u64%512)*17+((i as u64%512)>>8)*13) as u8) { return false; }
    }
    if dev.read_at(23*512+500,&mut out[..40],&mut scratch).is_err() { return false; }
    if !out[..40].iter().enumerate().all(|(i,&v)| { let j=500+i as u64; v==((23+j/512)*31+(j%512)*17+((j%512)>>8)*13) as u8 }) { return false; }
    if dev.read_blocks(BLOCKS,1,&mut out[..512])!=Err(Error::Range) { return false; }
    let backend=dev.into_inner();
    log("NVME READ COMMANDS: ",backend.commands as u64);
    log("NVME IO CQ HEAD: ",backend.io.head as u64);
    if backend.commands!=7 || !backend.io.quiescent() || backend.io.head!=3 || backend.io.phase!=0 { return false; }
    serial::line("NVME_READ_SELF_TEST_OK"); serial::line("NVME_QUEUE_WRAP_SELF_TEST_OK"); serial::line("NVME_BLOCK_SELF_TEST_OK");
    let Ok(mut dev)=Device::new(backend) else {return false;};
    if !crate::fat16::self_test(&mut dev) {serial::line("FAT16_SELF_TEST_FAILED");return false;}
    if !crate::fat32::self_test(&mut dev) {serial::line("FAT32_SELF_TEST_FAILED");return false;}
    let Some(part)=crate::gpt::self_test(&mut dev) else {serial::line("GPT_SELF_TEST_FAILED");return false;};
    let Ok(mut dev)=crate::gpt::volume(&mut dev,part) else {return false;};
    let Some(n)=crate::vfs::boot_test(&mut dev,catalog,app) else {serial::line("VFS_SELF_TEST_FAILED");return false;};
    *app_len=n;
    log("DISK APP BYTES: ",n as u64);
    serial::line("DISK_APP_READ_SELF_TEST_OK");
    true
}
// Keep the same controller, DMA mappings, GPT validation, FAT16 and VFS.
// Normal boot reads only the required catalog and cached executable.
unsafe fn load_boot_data(regs:&MmioPage,db:&MmioPage,p:[u64;5],app:&mut[u8],catalog:&mut crate::files::Catalog)->Option<usize> {
    let backend=open(regs,db,p)?;
    let mut disk=Device::new(backend).ok()?;
    let part=crate::gpt::runtime_partition(&mut disk,0)?;
    let mut volume=crate::gpt::volume(&mut disk,part).ok()?;
    let mut fs=crate::fat16::Fat16::mount_at(&mut volume,0).ok()?;
    let mut vfs=crate::vfs::Vfs::new();
    vfs.mount("nvme",&mut fs).ok()?;
    let n=crate::vfs::load_catalog_app(&mut vfs,catalog,app)?;
    serial::line("NVME_NORMAL_BOOT_DATA_OK");
    Some(n)
}
pub unsafe fn self_test(map:&MemoryMap,allocator:&mut EarlyAllocator<'_>,app:&mut [u8],app_len:&mut usize,catalog:&mut crate::files::Catalog,diagnostic:bool)->Option<Runtime> {
    let Some(bar)=pci::nvme_bar(map) else { serial::line("NVME PCI BAR unavailable"); return None; };
    log("NVME MMIO BASE: ",bar);
    let mut pages=[0u64;5];
    for p in &mut pages { let Some(base)=allocator.reserve(1) else { return None; }; if !paging::dma_identity_page(base) { return None; } *p=base; }
    serial::line("NVME_DMA_FRAMES_SELF_TEST_OK");
    if !pci::nvme_enable_dma(true) {let _=pci::nvme_enable_dma(false);return None;}
    let ok=paging::with_nvme_mmio(bar,|regs,db| {
        let passed=if diagnostic { run(regs,db,pages,app,app_len,catalog) }
            else { load_boot_data(regs,db,pages,app,catalog).map(|n|{*app_len=n;}).is_some() };
        // Never release reserved DMA memory, even on failure.
        let stopped=stop_controller(regs);
        if stopped { serial::line("NVME_STOP_SELF_TEST_OK"); }
        passed && stopped
    });
    let disabled=pci::nvme_enable_dma(false);
    if !ok || !disabled {return None;}
    Some(Runtime {bar,pages,root:paging::current_cr3(),owner:(core::arch::x86_64::__cpuid(1).ebx>>24) as u8,failed:false,read_queue:None,async_read:None,error_probe_stopped:false,quiesced:false,cache:[CacheEntry::EMPTY;CACHE_SLOTS]})
}

/// BSP-owned disposable QEMU fixture. Persist only fully acknowledged
/// read queue state across calls. MMIO never spans a scheduler iteration.
/// Bus mastering stays enabled ONLY during a reserved-buffer async request.
/// Writes/readback use independent reset sessions.
pub struct Runtime { bar:u64, pages:[u64;5], root:u64, owner:u8, failed:bool, read_queue:Option<Queue>, async_read:Option<AsyncRead>, error_probe_stopped:bool, quiesced:bool, cache:[CacheEntry;CACHE_SLOTS] }
// Clean, direct-mapped, namespace-local sector cache; no dirty data.
const CACHE_SLOTS:usize=8;
fn cache_slot(lba:u64)->usize {(lba%CACHE_SLOTS as u64) as usize}
#[derive(Clone,Copy)]
struct CacheEntry {lba:u64,bytes:[u8;512]}
impl CacheEntry {const EMPTY:Self=Self{lba:u64::MAX,bytes:[0;512]};}
pub(crate) const ASYNC_MAX:usize=32;
pub(crate) struct AsyncSector {pub index:usize,pub lba:u64,pub cid:u32,pub bytes:[u8;512],pub last:bool}
struct AsyncRead {io:Queue,start:u32,done:usize,count:usize,lbas:[u64;ASYNC_MAX]}
impl AsyncRead {
    fn lba(&self)->u64 {self.lbas[self.done]}
    unsafe fn post(&mut self,regs:&MmioPage,db:&MmioPage,data:u64)->bool {
        if !self.io.quiescent() {return false;}
        for i in 0..PAGE {write_volatile((data+i) as *mut u8,0xa5);}
        let lba=self.lba();
        self.io.begin(regs,db,command(2,1,data,lba as u32,(lba>>32) as u32,0))
    }
}
impl Runtime {
    fn owns_controller(&self)->bool {
        let flags:u64;
        unsafe {asm!("pushfq","pop {}",out(reg) flags,options(preserves_flags));}
        flags&0x200==0 && unsafe {paging::current_cr3()}==self.root
            && (core::arch::x86_64::__cpuid(1).ebx>>24) as u8==self.owner
    }
    fn valid_read_queue(&self,regs:&MmioPage,io:&Queue)->bool {
        regs.read32(0x14)==Some(0x0046_0001)
            && regs.read32(0x1c).is_some_and(|s|s&3==1)
            && io.id==1 && io.sq==self.pages[2] && io.cq==self.pages[3]
            && io.head<DEPTH && io.quiescent() && io.phase<=1
    }
    pub(crate) fn async_active(&self)->bool {self.async_read.is_some()}
    // Kernel-owned bounded read list. Validate every LBA before changing
    // controller/DMA state. Caller memory is copied, never used for DMA.
    // Controller initialization can still be synchronous.
    pub(crate) fn start_async(&mut self,lbas:&[u64])->Result<u32,Error> {
        if lbas.is_empty() || lbas.iter().any(|&lba|lba>=BLOCKS) {return Err(Error::Range);}
        if lbas.len()>ASYNC_MAX {return Err(Error::TransferLimit);}
        self.start_async_inner(lbas)
    }
    // Explicit disposable-fixture diagnostic only; never expose this
    // out-of-range read to an ordinary caller or issue an invalid write.
    pub(crate) fn start_async_error_probe(&mut self)->Result<u32,Error> {
        if self.failed || self.async_active() || !self.owns_controller() || self.quiesced {return Err(Error::Io);}
        self.invalidate_cache();
        self.start_async_inner(&[BLOCKS])
    }
    pub(crate) fn error_probe_stopped(&self)->bool {
        self.failed && self.error_probe_stopped && !self.async_active()
    }
    // Only the precisely verified, stopped diagnostic error is recoverable.
    // The following fresh request must open/reset anew; no old I/O is replayed.
    pub(crate) fn reset_error_probe(&mut self)->bool {
        if !self.owns_controller() || !self.error_probe_stopped() || self.read_queue.is_some() {return false;}
        self.invalidate_cache();
        self.error_probe_stopped=false;
        self.failed=false;
        true
    }
    fn start_async_inner(&mut self,lbas:&[u64])->Result<u32,Error> {
        if self.failed || self.async_active() || !self.owns_controller() || self.quiesced {return Err(Error::Io);}
        let mut list=[0u64;ASYNC_MAX];list[..lbas.len()].copy_from_slice(lbas);
        if self.read_queue.is_none() {self.invalidate_cache();}
        let mut saved=self.read_queue.take();
        let mut request=None;
        let mapped=unsafe {
            if !pci::nvme_enable_dma(true) {
                self.failed=true;let _=pci::nvme_enable_dma(false);return Err(Error::Io);
            }
            paging::with_nvme_mmio(self.bar,|regs,db| {
                let io=match saved.take() {
                    Some(io) if self.valid_read_queue(regs,&io)=>Some(io),
                    Some(_)=>None,
                    None=>open(regs,db,self.pages).map(|b|b.io),
                };
                if let Some(io)=io {
                    let start=io.cid;
                    let mut state=AsyncRead{io,start,done:0,count:lbas.len(),lbas:list};
                    if state.post(regs,db,self.pages[4]) {
                        request=Some(state);return true;
                    }
                }
                let _=stop_controller(regs);false
            })
        };
        if !mapped || request.is_none() {
            self.failed=true;unsafe {let _=pci::nvme_enable_dma(false);}return Err(Error::Io);
        }
        let state=request.unwrap();
        let start=state.start;
        self.async_read=Some(state);
        Ok(start)
    }
    // Return at most one acknowledged sector per scheduler iteration.
    // The returned bytes are a kernel-owned copy, never a DMA alias.
    pub(crate) fn poll_async(&mut self)->Result<Option<AsyncSector>,Error> {
        if !self.owns_controller() || self.failed {return Err(Error::Io);}
        let Some(mut state)=self.async_read.take() else {return Err(Error::Io);};
        let mut completed=None;
        let mut verified_error=false;
        let mut stop_ok=false;
        let mapped=unsafe {paging::with_nvme_mmio(self.bar,|regs,db| {
            let ok=match state.io.poll(regs,db) {
                Ok(false)=>true,
                Ok(true)=>{
                    let lba=state.lba();
                    let data=self.pages[4];
                    if (512..PAGE).any(|i|byte(data,i)!=0xa5)
                        || state.io.cid!=(state.start+state.done as u32+1)&0xffff {false}
                    else {
                        let mut bytes=[0u8;512];
                        for (i,b) in bytes.iter_mut().enumerate() {*b=byte(data,i as u64);}
                        completed=Some(AsyncSector{index:state.done,lba,cid:state.io.cid,bytes,last:state.done+1==state.count});
                        state.done+=1;
                        if state.done==state.count {state.io.quiescent()}
                        else {state.post(regs,db,data)}
                    }
                },
                Err(())=>{
                    // Check the real CQE and entire untouched DMA buffer
                    // before reset; timeout or other failures are NOT accepted.
                    if state.count==1 && state.done==0 && state.lba()==BLOCKS {
                        if let Some(p)=state.io.pending {
                            let cqe=u64::from(state.io.head)*16;
                            let status=load(state.io.cq,cqe+12);
                            fence();
                            let sq=load(state.io.cq,cqe+8);
                            verified_error=state.io.failed && status&0xffff==p.cid
                                && (status>>16)&1==state.io.phase && (status>>17)&0x7ff==0x80
                                && sq>>16==state.io.id && sq&0xffff==p.tail
                                && p.cid==state.io.cid && p.tail==state.io.tail
                                && timer::tsc().wrapping_sub(p.start)<p.timeout
                                && (0..PAGE).all(|i|byte(self.pages[4],i)==0xa5);
                        }
                    }
                    false
                },
            };
            if !ok {stop_ok=stop_controller(regs);}
            ok
        })};
        if !mapped {
            self.failed=true;
            self.invalidate_cache();
            let disabled=unsafe {pci::nvme_enable_dma(false)};
            self.error_probe_stopped=verified_error && stop_ok && disabled;
            if self.error_probe_stopped {
                serial::line("");
                log("ZEROOS_P3_IO_ERROR_CQ SC=128 CID=",state.io.cid as u64);
            }
            return Err(Error::Io);
        }
        if state.done!=state.count {self.async_read=Some(state);return Ok(completed);}
        if !unsafe {pci::nvme_enable_dma(false)} {self.invalidate_cache();self.failed=true;return Err(Error::Io);}
        self.read_queue=Some(state.io);
        Ok(completed)
    }
    fn with_device<T>(&mut self, operation:impl FnOnce(&mut Device<Nvme<'_>>)->Result<T,crate::vfs::Error>)->Result<T,crate::vfs::Error> {
        self.with_device_mode(u64::MAX,operation)
    }
    fn with_device_mode<T>(&mut self,target:u64,operation:impl FnOnce(&mut Device<Nvme<'_>>)->Result<T,crate::vfs::Error>)->Result<T,crate::vfs::Error> {
        self.with_session(target,false,true,operation)
    }
    fn with_read_device<T>(&mut self,operation:impl FnOnce(&mut Device<Nvme<'_>>)->Result<T,crate::vfs::Error>)->Result<T,crate::vfs::Error> {
        self.with_session(u64::MAX,true,true,operation)
    }
    #[inline(never)]
    fn with_session<T>(&mut self,target:u64,persistent:bool,trace:bool,operation:impl FnOnce(&mut Device<Nvme<'_>>)->Result<T,crate::vfs::Error>)->Result<T,crate::vfs::Error> {
        use crate::vfs::Error as E;
        if self.failed || self.async_active() || !self.owns_controller() || self.quiesced
            || (persistent && target!=u64::MAX) {return Err(E::Io);}
        // Any reset/write session invalidates all clean entries before
        // access. Existing fixture writes retain FUA + explicit flush.
        if !persistent {self.invalidate_cache();}
        if self.read_queue.is_none() {self.invalidate_cache();}
        let cached=persistent && trace;
        let mut result=Err(E::Io);
        let mut transport_ok=false;
        let mut next_queue=None;
        let mut evidence=None;
        unsafe {
            if !pci::nvme_enable_dma(true) {self.failed=true;let _=pci::nvme_enable_dma(false);return Err(E::Io);}
            // Move, never duplicate, the saved queue. The write/reset path
            // deliberately discards it only after resetting the controller.
            let mut saved=self.read_queue.take();
            let reused=persistent && saved.is_some();
            let mapped=paging::with_nvme_mmio(self.bar,|regs,db| {
                let backend=if reused {
                    let io=saved.take().unwrap();
                    if self.valid_read_queue(regs,&io) {
                        Some(Nvme{regs,db,io,data:self.pages[4],commands:0,failed:false,write_target:u64::MAX,cache:None,logical_reads:0,cache_hits:0})
                    } else {None}
                } else {open(regs,db,self.pages)};
                if let Some(mut backend)=backend {
                    backend.write_target=target;
                    if cached {backend.cache=Some(&mut self.cache);}
                    let start=backend.io.cid;
                    if let Ok(mut dev)=Device::new(backend) {
                        result=operation(&mut dev);
                        let backend=dev.into_inner();
                        let accounted=if cached {
                            backend.logical_reads>0
                                && backend.logical_reads==backend.commands+backend.cache_hits
                        } else {backend.commands>0};
                        transport_ok=!backend.failed && accounted && backend.io.quiescent()
                            && regs.read32(0x1c).is_some_and(|s|s&3==1)
                            && backend.io.cid==(start+backend.commands)&0xffff;
                        if cached {
                            serial::write("ZEROOS_P3_VFS_CACHE REQUESTS=");serial::number(backend.logical_reads as u64);
                            serial::write(" HITS=");serial::number(backend.cache_hits as u64);
                            serial::write(" DMA=");serial::number(backend.commands as u64);serial::line("");
                        }
                        if trace {log("STORAGE LIVE DMA COMMANDS: ",backend.commands as u64);}
                        else if persistent {log("ZEROOS_P3_CACHE_DMA_CMDS: ",backend.commands as u64);}
                        else if target==EXT2_WRITE_TARGET {log("ZEROOS_P3_EXT2_COMMIT_DMA: ",backend.commands as u64);}
                        else if target==EXT2_REOPEN_TARGET {log("ZEROOS_P3_EXT2_REOPEN_DMA: ",backend.commands as u64);}
                        else if target==EXT2_LIFE_RESET_TARGET {log("ZEROOS_P3_EXT2_LIFE_RESET_DMA: ",backend.commands as u64);}
                        else if matches!(target,EXT2_LIFE_WRITE_TARGET|EXT2_INTENT_COMMIT_TARGET) {log("ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: ",backend.commands as u64);}
                        else if target==EXT2_LIFE_REOPEN_TARGET {log("ZEROOS_P3_EXT2_LIFE_REOPEN_DMA: ",backend.commands as u64);}
                        else if target==EXT2_LIFE_CUT_TARGET {log("ZEROOS_P3_EXT2_CUT_DMA: ",backend.commands as u64);}
                        else if target==EXT2_LIFE_ROLLBACK_TARGET {log("ZEROOS_P3_EXT2_ROLLBACK_DMA: ",backend.commands as u64);}
                        else if target==EXT2_INTENT_TARGET {log("ZEROOS_P3_EXT2_INTENT_DMA: ",backend.commands as u64);}
                        else if target==EXT2_SECTOR_COLD_TARGET {log("ZEROOS_P3_SECTOR_COLD_DMA: ",backend.commands as u64);}
                        else if target==EXT2_WORKSPACE_TARGET {log("ZEROOS_P3_WORKSPACE_DMA: ",backend.commands as u64);}
                        else if target==EXT2_DOCUMENT_TARGET {log("ZEROOS_P6_DOCUMENT_DMA: ",backend.commands as u64);}
                        else {log("ZEROOS_P3_COHERENCE_DMA_CMDS: ",backend.commands as u64);}
                        if persistent && transport_ok {
                            evidence=Some((reused,start,backend.io.cid,backend.commands,backend.io.head,backend.io.phase));
                            next_queue=Some(backend.io);
                            return true;
                        }
                    }
                }
                // Failed transport or an explicit write/readback session:
                // stop before leaving MMIO. Never reuse uncertain DMA pages.
                stop_controller(regs)
            });
            let disabled=pci::nvme_enable_dma(false);
            if !mapped || !disabled || !transport_ok {self.invalidate_cache();self.failed=true;return Err(E::Io);}
        }
        if persistent {
            let Some((reused,start,end,commands,head,phase))=evidence else {self.failed=true;return Err(E::Io);};
            self.read_queue=next_queue;
            if trace {
            serial::write("ZEROOS_P3_NVME_READ_QUEUE REUSED=");serial::number(reused as u64);
            serial::write(" START_CID=");serial::number(start as u64);
            serial::write(" END_CID=");serial::number(end as u64);
            serial::write(" CMDS=");serial::number(commands as u64);
            serial::write(" HEAD=");serial::number(head as u64);
            serial::write(" PHASE=");serial::number(phase as u64);serial::line("");
            serial::line("ZEROOS_P3_NVME_READ_QUIESCENT");
            }
        } else if trace {
            serial::line("STORAGE_LIVE_STOP_OK");
        } else if target==EXT2_WRITE_TARGET {
            serial::line("ZEROOS_P3_EXT2_COMMIT_STOP_OK");
        } else if target==EXT2_REOPEN_TARGET {
            serial::line("ZEROOS_P3_EXT2_REOPEN_STOP_OK");
        } else if target==EXT2_LIFE_RESET_TARGET {
            serial::line("ZEROOS_P3_EXT2_LIFE_RESET_STOP_OK");
        } else if matches!(target,EXT2_LIFE_WRITE_TARGET|EXT2_INTENT_COMMIT_TARGET) {
            serial::line("ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK");
        } else if target==EXT2_LIFE_CUT_TARGET {
            serial::line("ZEROOS_P3_EXT2_CUT_STOP_OK");
        } else if target==EXT2_LIFE_ROLLBACK_TARGET {
            serial::line("ZEROOS_P3_EXT2_ROLLBACK_STOP_OK");
        } else if target==EXT2_INTENT_TARGET {
            serial::line("ZEROOS_P3_EXT2_INTENT_STOP_OK");
        } else if target==EXT2_SECTOR_COLD_TARGET {
            serial::line("ZEROOS_P3_SECTOR_COLD_STOP_OK");
        } else if target==EXT2_DOCUMENT_TARGET {
            serial::line("ZEROOS_P6_DOCUMENT_STOP_OK");
        } else if target==EXT2_WORKSPACE_TARGET {
            serial::line("ZEROOS_P3_WORKSPACE_STOP_OK");
        } else if target==EXT2_LIFE_REOPEN_TARGET {
            serial::line("ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK");
        } else {
            serial::line("ZEROOS_P3_COHERENCE_STOP_OK");
        }
        result
    }
    // Clean-cache policy: never defer writes. Every authorized write uses
    // FUA and a successful explicit namespace Flush before reporting success.
    // Quiesce is a BSP lifecycle barrier, not ACPI suspend or PCI power-off.
    // Reject outstanding I/O without changing ownership or DMA state.
    pub(crate) fn quiesce(&mut self)->Result<(),Error> {
        self.quiesce_inner(false)
    }
    pub(crate) fn quiesce_mixed_reader(&mut self)->Result<(),Error>{
        // A live read queue after the writer's barrier is mandatory.
        if self.quiesced || self.read_queue.is_none(){return Err(Error::Io);}
        self.quiesce_inner(true)
    }
    fn quiesce_inner(&mut self,mixed_reader:bool)->Result<(),Error>{
        if self.failed || self.async_active() || !self.owns_controller() {return Err(Error::Io);}
        if self.quiesced {return Ok(());}
        self.invalidate_cache();
        let mut saved=self.read_queue.take();
        let mut flush_cid=None;
        let mut clean=false;
        let mapped=unsafe {
            if saved.is_some() && !pci::nvme_enable_dma(true) {
                self.failed=true;let _=pci::nvme_enable_dma(false);return Err(Error::Io);
            }
            paging::with_nvme_mmio(self.bar,|regs,db| {
                clean=if let Some(mut q)=saved.take() {
                    let start=q.cid;
                    let ok=self.valid_read_queue(regs,&q)
                        && q.submit(regs,db,command(0,1,0,0,0,0))
                        && q.quiescent() && q.cid==(start+1)&0xffff;
                    if ok {flush_cid=Some(q.cid);}
                    ok
                } else {
                    // No saved queue means no outstanding writes: all write
                    // sessions already flushed and stopped before returning.
                    regs.read32(0x14)==Some(0)
                        && regs.read32(0x1c).is_some_and(|s|s!=u32::MAX && s&3==0)
                };
                stop_controller(regs)
            })
        };
        let disabled=unsafe {pci::nvme_enable_dma(false)};
        if !mapped || !clean || !disabled {self.failed=true;return Err(Error::Io);}
        self.quiesced=true;
        serial::line("");
        if mixed_reader{
            let Some(cid)=flush_cid else{return Err(Error::Io);};
            log("ZEROOS_P3_MIX_FINAL_FLUSH CID=",cid as u64);
            serial::line("ZEROOS_P3_MIX_FINAL_STOP_OK");
        }else{
            if let Some(cid)=flush_cid {log("ZEROOS_P3_QUIESCE_FLUSH CID=",cid as u64);}
            else {serial::line("ZEROOS_P3_QUIESCE_ALREADY_STOPPED");}
            serial::line("ZEROOS_P3_QUIESCE_STOP_OK");
        }
        Ok(())
    }
    // Reopen lazily on the next request. No queue/DMA state is carried
    // across this boundary; a failed device cannot be resumed by this API.
    pub(crate) fn resume_storage(&mut self)->Result<(),Error> {
        if !self.owns_controller() || self.failed || !self.quiesced
            || self.async_active() || self.read_queue.is_some() {return Err(Error::Io);}
        self.invalidate_cache();
        self.quiesced=false;
        Ok(())
    }
    pub(crate) fn quiesce_probe(&mut self)->bool {
        if self.cache_cid()!=1 || self.quiesced {return false;}
        let mut before=[0u8;512];let mut actual:[u8;512];
        if self.read_cached_sector(SCRATCH_LBA,&mut before)!=Ok(true) {return false;}
        if self.start_async(&[7])!=Ok(1) {return false;}
        if self.quiesce()!=Err(Error::Io) || !self.async_active() || self.quiesced {return false;}
        serial::line("");serial::line("ZEROOS_P3_QUIESCE_BUSY_OK");
        // Actual pending request must complete with its original CID.
        loop {
            match self.poll_async() {
                Ok(None)=>core::hint::spin_loop(),
                Ok(Some(s))=>{
                    if s.cid!=2 || s.index!=0 || s.lba!=7 || !s.last
                        || !s.bytes.iter().enumerate().all(|(i,&b)|b==((7*31+i*17+(i>>8)*13) as u8)) {return false;}
                    break;
                },
                Err(_)=>return false,
            }
        }
        if self.cache_cid()!=2 || self.async_active() {return false;}
        serial::line("ZEROOS_P3_QUIESCE_DRAIN CID=2");
        if self.quiesce()!=Ok(()) || !self.quiesced || self.read_queue.is_some()
            || self.cache.iter().any(|e|e.lba!=u64::MAX) {return false;}
        // Repeated quiesce is idempotent and all entry points reject access.
        let untouched=[0x5au8;512];actual=untouched;
        if self.quiesce()!=Ok(()) || self.start_async(&[7])!=Err(Error::Io)
            || self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Err(Error::Io) || actual!=untouched
            || self.read("/nvme/hello.txt",&mut actual)!=Err(crate::vfs::Error::Io)
            || self.async_active() || self.read_queue.is_some() || !self.quiesced {return false;}
        serial::line("ZEROOS_P3_QUIESCE_BLOCKED_OK");
        if self.resume_storage()!=Ok(()) || self.resume_storage()!=Err(Error::Io)
            || self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Ok(false)
            || actual!=before || self.cache_cid()!=1
            || self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Ok(true)
            || actual!=before || self.cache_cid()!=1 {return false;}
        serial::line("ZEROOS_P3_QUIESCE_REOPEN CID=1");
        true
    }
    fn invalidate_cache(&mut self) {
        for entry in &mut self.cache {entry.lba=u64::MAX;}
    }
    fn cache_cid(&self)->u32 {self.read_queue.as_ref().map_or(0,|q|q.cid)}
    // Raw-sector read-through API, BSP only. A hit does not map
    // MMIO or enable bus mastering. A miss publishes bytes only after
    // the real CQ acknowledgement, guard and DMA-disable checks.
    pub(crate) fn read_cached_sector(&mut self,lba:u64,out:&mut [u8;512])->Result<bool,Error> {
        if lba>=BLOCKS {return Err(Error::Range);}
        if self.failed || self.async_active() || !self.owns_controller() || self.quiesced {return Err(Error::Io);}
        let slot=cache_slot(lba);
        if self.cache[slot].lba==lba {
            out.copy_from_slice(&self.cache[slot].bytes);
            return Ok(true);
        }
        let start=self.cache_cid();
        let mut bytes=[0u8;512];
        if self.with_session(u64::MAX,true,false,|disk| {
            disk.read_blocks(lba,1,&mut bytes).map_err(|_|crate::vfs::Error::Io)
        }).is_err() || self.cache_cid()!=(start+1)&0xffff {
            self.invalidate_cache();self.failed=true;return Err(Error::Io);
        }
        self.cache[slot]=CacheEntry{lba,bytes};
        out.copy_from_slice(&bytes);
        Ok(false)
    }
    // Real reads, not synthetic data: compare each byte and CQ sequence.
    pub(crate) fn cache_probe(&mut self)->bool {
        if self.failed || self.async_active() || !self.owns_controller() || self.read_queue.is_none() {return false;}
        self.invalidate_cache();
        let mut out=[0u8;512];
        let base=self.cache_cid();
        serial::line("");log("ZEROOS_P3_CACHE_BEGIN CID=",base as u64);
        for (index,(lba,hit)) in [(7u64,false),(7,true),(24,false),(7,true),(23,false),
            (23,true),(7,false),(24,true),(7,false),(7,true)].into_iter().enumerate() {
            if index==8 {
                self.invalidate_cache();
                log("ZEROOS_P3_CACHE_INVALIDATE CID=",self.cache_cid() as u64);
            }
            let start=self.cache_cid();
            if self.read_cached_sector(lba,&mut out)!=Ok(hit)
                || !out.iter().enumerate().all(|(i,&v)|v==((lba*31+i as u64*17+((i as u64)>>8)*13) as u8))
                || self.cache_cid()!=(start+u32::from(!hit))&0xffff {return false;}
            serial::write("ZEROOS_P3_CACHE_READ INDEX=");serial::number(index as u64);
            serial::write(" LBA=");serial::number(lba);
            serial::write(" HIT=");serial::number(hit as u64);
            serial::write(" START=");serial::number(start as u64);
            serial::write(" END=");serial::number(self.cache_cid() as u64);serial::line("");
        }
        let end=self.cache_cid();
        let before=out;
        if self.read_cached_sector(BLOCKS,&mut out)!=Err(Error::Range)
            || out!=before || end!=(base+5)&0xffff || self.cache_cid()!=end {return false;}
        serial::line("ZEROOS_P3_CACHE_BOUNDS_OK");
        log("ZEROOS_P3_CACHE_DONE CID=",end as u64);
        true
    }
    // Test only the existing authorized disposable scratch sector.
    // All writes remain uncached, FUA + flush, with full guard checks.
    fn coherence_write(&mut self,old:&[u8;512],new:&[u8;512])->Result<(),crate::vfs::Error> {
        use crate::vfs::Error as E;
        self.with_session(SCRATCH_LBA,false,false,|disk| {
            if !crate::gpt::scratch_allowed(disk) {return Err(E::Format);}
            scratch_guards(disk)?;
            let mut actual=[0u8;512];
            disk.read_blocks(SCRATCH_LBA,1,&mut actual).map_err(|_|E::Io)?;
            if &actual!=old || old==new {return Err(E::Format);}
            disk.write_blocks(SCRATCH_LBA,1,new).map_err(|_|E::Io)?;
            disk.flush().map_err(|_|E::Io)?;
            serial::line("ZEROOS_P3_COHERENCE_FLUSH_OK");
            scratch_guards(disk)?;
            Ok(())
        })
    }
    pub(crate) fn cache_coherence_probe(&mut self)->bool {
        if self.failed || self.async_active() || !self.owns_controller() || self.read_queue.is_none() {return false;}
        // No manual invalidation here: use the real write/reset path.
        let mut original=[0u8;512];let mut actual=[0u8;512];
        let base=self.cache_cid();
        serial::line("");log("ZEROOS_P3_COHERENCE_BEGIN CID=",base as u64);
        if self.read_cached_sector(SCRATCH_LBA,&mut original)!=Ok(false)
            || self.cache_cid()!=(base+1)&0xffff
            || self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Ok(true)
            || actual!=original || self.cache_cid()!=(base+1)&0xffff {return false;}
        let a=write_pattern(0x53);let b=write_pattern(0xb9);
        let next=if original==a {b} else if original==b || original==[0;512] {a} else {return false;};
        let digest=|bytes:&[u8;512]|bytes.iter().fold(2166136261u32,|h,&v|(h^u32::from(v)).wrapping_mul(16777619));
        log("ZEROOS_P3_COHERENCE_WARM FNV32=",digest(&original) as u64);
        for (index,(old,new)) in [(&original,&next),(&next,&original)].into_iter().enumerate() {
            if self.coherence_write(old,new).is_err() || self.read_queue.is_some()
                || self.cache.iter().any(|e|e.lba!=u64::MAX) {self.failed=true;return false;}
            // After the write has stopped, this read must reopen at CID0
            // and issue a real command; the next read must be a hit.
            if self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Ok(false) || self.cache_cid()!=1
                || &actual!=new || self.read_cached_sector(SCRATCH_LBA,&mut actual)!=Ok(true)
                || &actual!=new || self.cache_cid()!=1 {return false;}
            serial::write("ZEROOS_P3_COHERENCE_READ INDEX=");serial::number(index as u64);
            serial::write(" CID=1 FNV32=");serial::number(digest(&actual) as u64);serial::line("");
        }
        serial::line("ZEROOS_P3_COHERENCE_RESTORED");
        true
    }
    // Real mounted FAT16 session. Preserve legacy VFS and raw-cache
    // regressions; this separate session measures actual commands.
    pub(crate) fn file_api_probe(&mut self)->bool {
        use crate::vfs::{Vfs,Error as E};
        serial::line("");serial::line("ZEROOS_P3_FILE_API_BEGIN");
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,0).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0)?;
            let mut v=Vfs::new();v.mount("nvme",&mut fs)?;
            let path="/nvme/hello.txt";
            if v.stat(path)!=Ok(700) || v.stat("/nvme/missing.txt")!=Err(E::Missing)
                || v.open(path,true)!=Err(E::ReadOnly) || v.open("/nvme/../hello.txt",false)!=Err(E::Path)
                || v.open("/missing/hello.txt",false)!=Err(E::Mount) {return Err(E::Format);}
            let h=v.open(path,false)?;let peer=v.open(path,false)?;
            let empty=v.open("/nvme/empty.txt",false)?;
            let bad=v.open("/nvme/bad.bin",false)?;
            if v.open(path,false)!=Err(E::Full) || v.position(h)!=Ok(0) || v.position(peer)!=Ok(0) {return Err(E::Format);}
            serial::line("ZEROOS_P3_FILE_API_OPEN_OK SIZE=700 SLOTS=4");
            let mut out=[0xa5u8;256];
            if v.seek(h,500)!=Ok(500) || v.read_handle(h,&mut out)!=Ok(200)
                || v.position(h)!=Ok(700) || v.position(peer)!=Ok(0)
                || !out[..200].iter().enumerate().all(|(i,&b)|b==(((i+500)*17+31)&255) as u8)
                || out[200..].iter().any(|&b|b!=0xa5) {return Err(E::Format);}
            serial::line("ZEROOS_P3_FILE_API_RANGE_OK OFFSET=500 BYTES=200");
            out.fill(0xa5);
            if v.read_handle(h,&mut out)!=Ok(0) || v.read_handle(empty,&mut out)!=Ok(0)
                || v.seek(h,0x1_0000_0000)!=Ok(0x1_0000_0000)
                || v.read_handle(h,&mut out)!=Ok(0) || v.position(h)!=Ok(0x1_0000_0000)
                || out!=[0xa5;256] {return Err(E::Format);}
            serial::line("ZEROOS_P3_FILE_API_EOF_OK OFFSET=4294967296");
            if v.read_handle(peer,&mut out[..16])!=Ok(16) || v.position(peer)!=Ok(16)
                || !out[..16].iter().enumerate().all(|(i,&b)|b==((i*17+31)&255) as u8)
                || v.read_handle(bad,&mut out[..16])!=Err(E::Chain) || v.position(bad)!=Ok(0) {return Err(E::Format);}
            serial::line("ZEROOS_P3_FILE_API_CHAIN_OK");
            v.close(h)?;
            let replacement=v.open(path,false)?;
            if replacement==h || v.close(h)!=Err(E::Handle) || v.seek(h,0)!=Err(E::Handle)
                || v.read_handle(h,&mut out)!=Err(E::Handle) || v.position(replacement)!=Ok(0) {return Err(E::Format);}
            for id in [peer,empty,bad,replacement] {v.close(id)?;}
            serial::line("ZEROOS_P3_FILE_API_HANDLES_OK");
            Ok(())
        }).is_ok() && {serial::line("ZEROOS_P3_FILE_API_DONE");true}
    }
    pub(crate) fn file_api_fat32_probe(&mut self)->bool {
        use crate::vfs::{Vfs,Error as E};
        serial::line("");serial::line("ZEROOS_P3_FAT32_API_BEGIN");
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,1).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::fat32::Fat32::mount(&mut dev,0)?;
            let mut v=Vfs::new();v.mount("fat32",&mut fs)?;
            for (i,(name,size)) in [("HELLO.TXT",900u64),("EMPTY.TXT",0),("BAD.BIN",512)].into_iter().enumerate(){
                let e=v.root_entry("fat32",i)?.ok_or(E::Missing)?;
                if e.name()?!=name || e.size!=size{return Err(E::Format);}
            }
            // The pinned P3 disk has exactly three files. The private P4
            // derivative appends exactly five known files; do not accept
            // arbitrary extras, missing packages, or altered metadata.
            let packages=v.root_entry("fat32",3)?.is_some();
            if packages {
                const SHELL:u64=64+4096+include_bytes!("../apps/shell.bin").len() as u64;
                const CAT:u64=64+4096+include_bytes!("../apps/package_cat.bin").len() as u64;
                const SERVICE:u64=64+4096+include_bytes!("../apps/package_service.bin").len() as u64;
                for (i,(name,size)) in [("SHELL.ZPK",SHELL),("CAT.ZPK",CAT),("SERVICE.ZPK",SERVICE),("BAD.ZPK",SHELL),("PKGINFO.TXT",29)].into_iter().enumerate(){
                    let e=v.root_entry("fat32",i+3)?.ok_or(E::Missing)?;
                    if e.name()?!=name || e.size!=size{return Err(E::Format);}
                }
                if v.root_entry("fat32",8)?.is_some(){return Err(E::Format);}
            }
            if v.stat("/fat32/hello.txt")!=Ok(900)
                || v.stat("/fat32/missing.txt")!=Err(E::Missing)
                || v.open("/fat32/hello.txt",true)!=Err(E::ReadOnly){return Err(E::Format);}
            if packages{serial::line("ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8");}
            else{serial::line("ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3");}
            let h=v.open("/fat32/hello.txt",false)?;
            let peer=v.open("/fat32/HELLO.TXT",false)?;
            let empty=v.open("/fat32/empty.txt",false)?;
            let bad=v.open("/fat32/bad.bin",false)?;
            if v.open("/fat32/hello.txt",false)!=Err(E::Full){return Err(E::Format);}
            let mut out=[0xa5u8;256];
            if v.seek(h,500)!=Ok(500) || v.read_handle(h,&mut out)!=Ok(256)
                || v.position(h)!=Ok(756) || v.position(peer)!=Ok(0)
                || !out.iter().enumerate().all(|(i,&b)|b==(((i+500)*29+7)&255) as u8){return Err(E::Format);}
            serial::line("ZEROOS_P3_FAT32_API_RANGE_OK OFFSET=500 BYTES=256");
            out.fill(0xa5);
            if v.read_handle(h,&mut out)!=Ok(144) || v.position(h)!=Ok(900)
                || !out[..144].iter().enumerate().all(|(i,&b)|b==(((i+756)*29+7)&255) as u8)
                || out[144..].iter().any(|&b|b!=0xa5){return Err(E::Format);}
            serial::line("ZEROOS_P3_FAT32_API_TAIL_OK OFFSET=756 BYTES=144");
            out.fill(0xa5);
            if v.read_handle(h,&mut out)!=Ok(0) || v.read_handle(empty,&mut out)!=Ok(0)
                || v.seek(h,u64::MAX)!=Ok(u64::MAX) || v.read_handle(h,&mut out)!=Ok(0)
                || v.position(h)!=Ok(u64::MAX) || out!=[0xa5;256]{return Err(E::Format);}
            serial::line("ZEROOS_P3_FAT32_API_EOF_OK OFFSET=18446744073709551615");
            if v.read_handle(peer,&mut out[..16])!=Ok(16) || v.position(peer)!=Ok(16)
                || !out[..16].iter().enumerate().all(|(i,&b)|b==((i*29+7)&255) as u8)
                || v.read_handle(bad,&mut out[..16])!=Err(E::Chain) || v.position(bad)!=Ok(0){return Err(E::Format);}
            serial::line("ZEROOS_P3_FAT32_API_CHAIN_OK");
            v.close(h)?;
            let replacement=v.open("/fat32/hello.txt",false)?;
            if replacement==h || v.read_handle(h,&mut out)!=Err(E::Handle)
                || v.position(replacement)!=Ok(0){return Err(E::Format);}
            for id in [peer,empty,bad,replacement]{v.close(id)?;}
            serial::line("ZEROOS_P3_FAT32_API_HANDLES_OK");
            Ok(())
        }).is_ok() && {serial::line("ZEROOS_P3_FAT32_API_DONE");true}
    }
    pub(crate) fn file_api_ntfs_probe(&mut self)->bool {
        use crate::vfs::{Vfs,Error as E};
        serial::line("");serial::line("ZEROOS_P3_NTFS_API_BEGIN");
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,2).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::ntfs::Ntfs::mount(&mut dev)?;
            let mut v=Vfs::new();v.mount("ntfs",&mut fs)?;
            for (i,(name,size)) in [("FRAG.BIN",5000u64),("SMALL.TXT",18)].into_iter().enumerate(){
                let e=v.root_entry("ntfs",i)?.ok_or(E::Missing)?;
                if e.name()?!=name || e.size!=size{return Err(E::Format);}
            }
            if v.root_entry("ntfs",2)?.is_some() || v.stat("/ntfs/small.txt")!=Ok(18)
                || v.stat("/ntfs/frag.bin")!=Ok(5000) || v.stat("/ntfs/missing.txt")!=Err(E::Missing)
                || v.open("/ntfs/frag.bin",true)!=Err(E::ReadOnly){return Err(E::Format);}
            serial::line("ZEROOS_P3_NTFS_API_DIRECTORY_OK ENTRIES=2");
            let resident=v.open("/ntfs/small.txt",false)?;
            let h=v.open("/ntfs/FRAG.BIN",false)?;
            let peer=v.open("/ntfs/frag.bin",false)?;
            let extra=v.open("/ntfs/small.txt",false)?;
            if v.open("/ntfs/frag.bin",false)!=Err(E::Full){return Err(E::Format);}
            let mut out=[0xa5u8;256];
            if v.seek(resident,6)!=Ok(6) || v.read_handle(resident,&mut out)!=Ok(12)
                || &out[..12]!=b"from NTFS!\r\n" || out[12..].iter().any(|&b|b!=0xa5)
                || v.position(resident)!=Ok(18) || v.position(extra)!=Ok(0){return Err(E::Format);}
            serial::line("ZEROOS_P3_NTFS_API_RESIDENT_OK OFFSET=6 BYTES=12");
            out.fill(0xa5);
            if v.seek(h,4080)!=Ok(4080) || v.read_handle(h,&mut out)!=Ok(256)
                || v.position(h)!=Ok(4336) || v.position(peer)!=Ok(0)
                || !out.iter().enumerate().all(|(i,&b)|b==(((i+4080)*37+11)&255) as u8){return Err(E::Format);}
            serial::line("ZEROOS_P3_NTFS_API_RANGE_OK OFFSET=4080 BYTES=256");
            out.fill(0xa5);
            if v.seek(h,4900)!=Ok(4900) || v.read_handle(h,&mut out)!=Ok(100)
                || v.position(h)!=Ok(5000) || !out[..100].iter().enumerate().all(|(i,&b)|b==(((i+4900)*37+11)&255) as u8)
                || out[100..].iter().any(|&b|b!=0xa5){return Err(E::Format);}
            serial::line("ZEROOS_P3_NTFS_API_TAIL_OK OFFSET=4900 BYTES=100");
            out.fill(0xa5);
            if v.read_handle(h,&mut out)!=Ok(0) || v.read_handle(resident,&mut out)!=Ok(0)
                || v.seek(h,u64::MAX)!=Ok(u64::MAX) || v.read_handle(h,&mut out)!=Ok(0)
                || v.position(h)!=Ok(u64::MAX) || out!=[0xa5;256]{return Err(E::Format);}
            serial::line("ZEROOS_P3_NTFS_API_EOF_OK OFFSET=18446744073709551615");
            if v.read_handle(peer,&mut out[..16])!=Ok(16) || v.position(peer)!=Ok(16)
                || !out[..16].iter().enumerate().all(|(i,&b)|b==((i*37+11)&255) as u8){return Err(E::Format);}
            v.close(h)?;
            let replacement=v.open("/ntfs/frag.bin",false)?;
            if replacement==h || v.read_handle(h,&mut out)!=Err(E::Handle)
                || v.position(replacement)!=Ok(0){return Err(E::Format);}
            for id in [resident,peer,extra,replacement]{v.close(id)?;}
            serial::line("ZEROOS_P3_NTFS_API_HANDLES_OK");
            Ok(())
        }).is_ok() && {serial::line("ZEROOS_P3_NTFS_API_DONE");true}
    }
    pub(crate) fn file_api_exfat_probe(&mut self)->bool {
        use crate::vfs::{Vfs,Error as E};
        serial::line("");serial::line("ZEROOS_P3_EXFAT_API_BEGIN");
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,3).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::exfat::Exfat::mount(&mut dev)?;
            let mut v=Vfs::new();v.mount("exfat",&mut fs)?;
            for (i,(name,size)) in [("Fragmented data.bin",5000u64),("Contiguous file.bin",4200),("Empty.txt",0),("Broken.bin",5000),("Free.bin",64)].into_iter().enumerate(){
                let e=v.root_entry("exfat",i)?.ok_or(E::Missing)?;
                if e.name()?!=name || e.size!=size{return Err(E::Format);}
            }
            if v.stat("/exfat/fragmented data.bin")!=Ok(5000) || v.stat("/exfat/contiguous file.bin")!=Ok(4200)
                || v.stat("/exfat/empty.txt")!=Ok(0) || v.root_entry("exfat",5)?.is_some() || v.stat("/exfat/missing.txt")!=Err(E::Missing)
                || v.open("/exfat/fragmented data.bin",true)!=Err(E::ReadOnly){return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_DIRECTORY_OK ENTRIES=5");
            let h=v.open("/exfat/FRAGMENTED DATA.BIN",false)?;
            let peer=v.open("/exfat/contiguous file.bin",false)?;
            let bad=v.open("/exfat/broken.bin",false)?;
            let free=v.open("/exfat/free.bin",false)?;
            if v.open("/exfat/empty.txt",false)!=Err(E::Full){return Err(E::Format);}
            let mut out=[0xa5u8;256];
            if v.seek(h,4080)!=Ok(4080) || v.read_handle(h,&mut out)!=Ok(256)
                || v.position(h)!=Ok(4336) || v.position(peer)!=Ok(0)
                || !out.iter().enumerate().all(|(i,&b)|b==(((i+4080)*31+9)&255) as u8){return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_FRAGMENTED_OK OFFSET=4080 BYTES=256");
            out.fill(0xa5);
            if v.seek(peer,4080)!=Ok(4080) || v.read_handle(peer,&mut out)!=Ok(120)
                || v.position(peer)!=Ok(4200) || v.position(h)!=Ok(4336)
                || !out[..120].iter().enumerate().all(|(i,&b)|b==(((i+4080)*17+5)&255) as u8)
                || out[120..].iter().any(|&b|b!=0xa5){return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_CONTIGUOUS_OK OFFSET=4080 BYTES=120");
            out.fill(0xa5);
            if v.seek(h,4900)!=Ok(4900) || v.read_handle(h,&mut out)!=Ok(100)
                || v.position(h)!=Ok(5000) || !out[..100].iter().enumerate().all(|(i,&b)|b==(((i+4900)*31+9)&255) as u8)
                || out[100..].iter().any(|&b|b!=0xa5){return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_TAIL_OK OFFSET=4900 BYTES=100");
            out.fill(0xa5);
            if v.read_handle(h,&mut out)!=Ok(0) || v.read_handle(peer,&mut out)!=Ok(0)
                || v.seek(h,u64::MAX)!=Ok(u64::MAX) || v.read_handle(h,&mut out)!=Ok(0)
                || v.position(h)!=Ok(u64::MAX) || out!=[0xa5;256]{return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_EOF_OK OFFSET=18446744073709551615");
            // Reject invalid chains even for a request touching only the first cluster.
            if v.read_handle(bad,&mut out[..16])!=Err(E::Chain) || v.position(bad)!=Ok(0)
                || v.read_handle(free,&mut out[..16])!=Err(E::Chain) || v.position(free)!=Ok(0)
                || out!=[0xa5;256]{return Err(E::Format);}
            serial::line("ZEROOS_P3_EXFAT_API_CHAIN_OK");
            v.close(h)?;
            let empty=v.open("/exfat/empty.txt",false)?;
            if empty==h || v.read_handle(h,&mut out)!=Err(E::Handle) || v.position(empty)!=Ok(0)
                || v.read_handle(empty,&mut out)!=Ok(0) || out!=[0xa5;256]{return Err(E::Format);}
            for id in [peer,bad,free,empty]{v.close(id)?;}
            serial::line("ZEROOS_P3_EXFAT_API_HANDLES_OK");
            Ok(())
        }).is_ok() && {serial::line("ZEROOS_P3_EXFAT_API_DONE");true}
    }
    pub(crate) fn user_file_at(&mut self,path:&str,read:bool,offset:u64,out:&mut[u8])->Result<u64,crate::vfs::Error> {
        use crate::vfs::{Vfs,Error as E};
        let (mount,_)=crate::vfs::split_user(path)?;
        let index=match mount {"nvme"=>0,"fat32"=>1,"ntfs"=>2,"exfat"=>3,"ext2"=>4,_=>return Err(E::Unsupported)};
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,index).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            // Same scoped VFS contract on all five read-only volumes.
            let mut access=|name:&'static str,fs:&mut dyn crate::vfs::Filesystem|->Result<u64,E>{
                let mut v=Vfs::new();v.mount(name,fs)?;
                if !read {return v.stat(path);}
                let h=v.open(path,false)?;
                v.seek(h,offset)?;
                let result=v.read_handle(h,out);
                v.close(h)?;
                result.map(|n|n as u64)
            };
            match index {
                0=>access("nvme",&mut crate::fat16::Fat16::mount_at(&mut dev,0)?),
                1=>access("fat32",&mut crate::fat32::Fat32::mount(&mut dev,0)?),
                2=>access("ntfs",&mut crate::ntfs::Ntfs::mount(&mut dev)?),
                3=>access("exfat",&mut crate::exfat::Exfat::mount(&mut dev)?),
                4=>access("ext2",&mut crate::ext2::Ext2::mount(&mut dev)?),
                _=>Err(E::Unsupported),
            }
        })
    }
    // Metadata uses only the existing read-only transport and GPT volume.
    // Both explicitly admitted read-only clients and the workspace writer use this path.
    pub(crate) fn user_ext2_metadata(&mut self,path:&str,index:Option<usize>)->Result<Option<crate::vfs::EntryMetadata>,crate::vfs::Error>{
        use crate::vfs::Error as E;
        let relative=if path=="/ext2"{""}else{
            let (mount,name)=crate::vfs::split_user(path)?;
            if mount!="ext2"{return Err(E::Unsupported);}
            name
        };
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,4).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            crate::ext2::Ext2::mount(&mut dev)?.entry_metadata(relative,index)
        })
    }
    pub(crate) fn ext2_nvme_probe(&mut self)->bool {
        use crate::vfs::Error as E;
        serial::line("");serial::line("ZEROOS_P3_EXT2_NVME_BEGIN");
        self.with_session(u64::MAX,true,false,|disk|{
            let part=crate::gpt::runtime_partition(disk,4).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            crate::ext2::nvme_test(&mut dev)
        }).is_ok() && {serial::line("ZEROOS_P3_EXT2_NVME_DONE");true}
    }
    pub(crate) fn ext2_growth_probe(&mut self)->bool {
        let result=self.with_session(EXT2_WRITE_TARGET,false,false,|disk|crate::ext2::commit_fixture_growth(disk))
            .and_then(|_|self.with_session(EXT2_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_growth(disk)));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        serial::line("ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14");true
    }
    pub(crate) fn ext2_lifecycle_probe(&mut self)->bool {
        let result=self.with_session(EXT2_LIFE_RESET_TARGET,false,false,|disk|crate::ext2::restore_fixture_growth(disk))
            .and_then(|_|self.with_session(EXT2_LIFE_WRITE_TARGET,false,false,|disk|crate::ext2::commit_fixture_lifecycle(disk)))
            .and_then(|_|self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_lifecycle(disk)));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        serial::line("ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11");true
    }
    // Diagnostic-only cut and recovery sessions. Same sector allowlist as
    // lifecycle commit, independent controller stop and DMA disable.
    pub(crate) fn ext2_recovery_cut(&mut self,count:usize)->bool {
        let result=self.with_session(EXT2_LIFE_CUT_TARGET,false,false,|disk|crate::ext2::fixture_recovery_cut(disk,count));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        true
    }
    pub(crate) fn ext2_recovery_recut(&mut self)->bool {
        let result=self.with_session(EXT2_LIFE_ROLLBACK_TARGET,false,false,|disk|crate::ext2::fixture_recovery_recut(disk));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        true
    }
    pub(crate) fn ext2_recovery_rollback(&mut self,reject_probe:bool)->bool {
        let result=self.with_session(EXT2_LIFE_ROLLBACK_TARGET,false,false,|disk|crate::ext2::fixture_recovery_rollback(disk,reject_probe));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        self.quiesce().is_ok()
    }
    pub(crate) fn desktop_document(&mut self,write:bool,record:&mut [u8;crate::ext2::DOCUMENT_BYTES],cut:bool,home:bool)->Result<(),crate::vfs::Error>{
        if write && !crate::ext2::desktop_document_payload(record){return Err(crate::vfs::Error::Buffer);}
        if home && cut{return Err(crate::vfs::Error::Unsupported);}
        // Shared recovery has its own audited workspace transport. Actual
        // document I/O retains the narrow, three-journal-sector target.
        let result=(||{if home{self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::desktop_home_attach(disk))?;}
            self.with_session(EXT2_DOCUMENT_TARGET,false,false,|disk|crate::ext2::desktop_document(disk,write,record,cut,home))})();
        if matches!(result,Err(crate::vfs::Error::Io|crate::vfs::Error::Format)){self.invalidate_cache();self.failed=true;}
        result
    }
    pub(crate) fn desktop_files(&mut self,command:crate::vfs::DesktopFileCommand<'_>,out:&mut [u8;32],cut:bool,home:bool)->Result<usize,crate::vfs::Error>{
        let result=self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::desktop_files(disk,command,out,cut,home));
        if matches!(result,Err(crate::vfs::Error::Io|crate::vfs::Error::Format)){self.invalidate_cache();self.failed=true;}result
    }
    pub(crate) fn ext2_workspace_attach(&mut self)->bool{
        if self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::fixture_workspace_attach(disk)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }true
    }
    pub(crate) fn ext2_workspace_mutation<'a>(&mut self,ops:impl Iterator<Item=crate::vfs::Mutation<'a>>)->Result<usize,crate::vfs::Error>{
        let result=self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::fixture_workspace_commit(disk,ops));
        if matches!(result,Err(crate::vfs::Error::Io|crate::vfs::Error::Format)){
            self.invalidate_cache();self.failed=true;
        }result
    }
    pub(crate) fn ext2_workspace_readback(&mut self)->bool{
        if self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::fixture_workspace_readback(disk)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }self.quiesce().is_ok()
    }
    pub(crate) fn ext2_workspace_cut(&mut self,count:usize)->bool{
        if self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::fixture_workspace_cut(disk,count)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }true
    }
    pub(crate) fn ext2_workspace_recover(&mut self,reject:bool)->bool{
        if self.with_session(EXT2_WORKSPACE_TARGET,false,false,|disk|crate::ext2::fixture_workspace_recover(disk,reject)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }self.quiesce().is_ok()
    }
    pub(crate) fn ext2_sector_cold_cut(&mut self,count:usize)->bool{
        if self.with_session(EXT2_SECTOR_COLD_TARGET,false,false,|disk|crate::ext2::fixture_sector_cold_cut(disk,count)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }true
    }
    pub(crate) fn ext2_sector_cold_recover(&mut self,reject:bool)->bool{
        if self.with_session(EXT2_SECTOR_COLD_TARGET,false,false,|disk|crate::ext2::fixture_sector_cold_recover(disk,reject)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }self.quiesce().is_ok()
    }
    pub(crate) fn ext2_intent_cut(&mut self,count:usize)->bool{
        if self.with_session(EXT2_INTENT_TARGET,false,false,|disk|crate::ext2::fixture_binary_intent_cut(disk,count)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }
        true
    }
    pub(crate) fn ext2_intent_rollback(&mut self,reject:bool)->bool{
        if self.with_session(EXT2_INTENT_TARGET,false,false,|disk|crate::ext2::fixture_binary_intent_rollback(disk,reject)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }
        self.quiesce().is_ok()
    }
    // The binary path borrows exactly the same prevalidated diagnostic
    // partition and write target. Readback uses a separate read-only session.
    pub(crate) fn ext2_batch_mutation(&mut self,batch:&crate::vfs::MutationBatch<'_>)->Result<usize,crate::vfs::Error>{
        let result=self.with_session(EXT2_INTENT_COMMIT_TARGET,false,false,|disk|crate::ext2::commit_fixture_batch(disk,batch));
        if matches!(result,Err(crate::vfs::Error::Io|crate::vfs::Error::Format)){
            self.invalidate_cache();self.failed=true;
        }
        result
    }
    pub(crate) fn ext2_repeat_admit(&mut self)->bool{
        // A separate read-only session admits only the canonical previously
        // persisted diagnostic endpoint. Do not quiesce the controller yet.
        let result=self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_binary_cold(disk));
        if result.is_err(){self.invalidate_cache();self.failed=true;return false;}
        serial::line("ZEROOS_P3_REPEAT_ADMITTED");true
    }
    pub(crate) fn ext2_repeat_mutation<'a>(&mut self,ops:impl Iterator<Item=crate::vfs::Mutation<'a>>)->Result<usize,crate::vfs::Error>{
        let result=self.with_session(EXT2_INTENT_COMMIT_TARGET,false,false,|disk|crate::ext2::commit_fixture_repeat(disk,ops));
        if matches!(result,Err(crate::vfs::Error::Io|crate::vfs::Error::Format)){
            self.invalidate_cache();self.failed=true;
        }
        result
    }
    pub(crate) fn ext2_binary_mutation(&mut self,payload:&[u8],initial_len:usize)->bool{
        if self.with_session(EXT2_INTENT_COMMIT_TARGET,false,false,|disk|crate::ext2::commit_fixture_binary(disk,payload,initial_len)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }
        self.ext2_binary_read(payload)
    }
    pub(crate) fn ext2_binary_read(&mut self,payload:&[u8])->bool{
        if self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_binary(disk,payload)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }
        self.quiesce().is_ok()
    }
    // Cold boot: no in-memory or compiled-in expected file content.
    // The existing read-only target still denies all writes.
    pub(crate) fn ext2_binary_read_cold(&mut self)->bool{
        if self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_binary_cold(disk)).is_err(){
            self.invalidate_cache();self.failed=true;return false;
        }
        self.quiesce().is_ok()
    }
    // Explicit single-use CPL3 fixture transaction, not a generic write ABI.
    pub(crate) fn ext2_user_mutation(&mut self,payload:&[u8],steps:&[u8],copy_data:&[u8],names:(&str,&str),initial_len:usize)->bool {
        if payload!=b"ZeroOS lifecycle payload" {return false;}
        if self.with_session(EXT2_LIFE_WRITE_TARGET,false,false,|disk|crate::ext2::commit_fixture_lifecycle_plan(disk,payload,steps,copy_data,names,initial_len)).is_err() {
            self.invalidate_cache();self.failed=true;return false;
        }
        self.ext2_persistence_read()
    }
    // Second VM only opens/reads, no write capability.
    pub(crate) fn ext2_persistence_read(&mut self)->bool {
        if self.with_session(EXT2_LIFE_REOPEN_TARGET,false,false,|disk|crate::ext2::reopen_fixture_lifecycle(disk)).is_err() {
            self.invalidate_cache();self.failed=true;return false;
        }
        self.quiesce().is_ok()
    }
    pub fn read(&mut self,path:&str,out:&mut[u8])->Result<usize,crate::vfs::Error> {
        use crate::vfs::{self,Error as E};
        let (mount,_)=vfs::split(path)?;
        let index=match mount {"nvme"=>0,"fat32"=>1,"ntfs"=>2,"exfat"=>3,_=>return Err(E::Mount)};
        self.with_read_device(|disk| {
            let part=crate::gpt::runtime_partition(disk,index).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            // Exactly one volume is borrowed at a time; the VFS handles file names.
            match index {
                0=>{let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0)?;let mut v=crate::vfs::Vfs::new();v.mount("nvme",&mut fs)?;v.read(path,out)},
                1=>{let mut fs=crate::fat32::Fat32::mount(&mut dev,0)?;let mut v=crate::vfs::Vfs::new();v.mount("fat32",&mut fs)?;v.read(path,out)},
                2=>{let mut fs=crate::ntfs::Ntfs::mount(&mut dev)?;let mut v=crate::vfs::Vfs::new();v.mount("ntfs",&mut fs)?;v.read(path,out)},
                3=>{let mut fs=crate::exfat::Exfat::mount(&mut dev)?;let mut v=crate::vfs::Vfs::new();v.mount("exfat",&mut fs)?;v.read(path,out)},
                _=>Err(E::Mount)
            }
        })
    }
    pub fn refresh(&mut self)->Result<crate::files::Catalog,crate::vfs::Error> {
        use crate::vfs::Error as E;
        self.with_read_device(|disk| {
            let part=crate::gpt::runtime_partition(disk,0).ok_or(E::Format)?;
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0)?;
            let mut v=crate::vfs::Vfs::new();v.mount("nvme",&mut fs)?;
            let mut catalog=crate::files::Catalog::new();let mut buffer=[0;8192];
            if !crate::files::snapshot(&mut v,"nvme",&mut catalog,&mut buffer){return Err(E::Format);}
            Ok(catalog)
        })
    }
}

fn write_pattern(seed:u8)->[u8;512]{
    let mut b=[0;512];for (i,v) in b.iter_mut().enumerate(){*v=(i as u8).wrapping_mul(37).wrapping_add(seed);}b
}
fn scratch_guards<B:Backend>(disk:&mut Device<B>)->Result<(),crate::vfs::Error>{
    use crate::vfs::Error as E;
    let mut b=[0;512];
    for (lba,mul,seed) in [(SCRATCH_LBA-1,13u8,0x71u8),(SCRATCH_LBA+1,19u8,0xb3u8)]{
        disk.read_blocks(lba,1,&mut b).map_err(|_|E::Io)?;
        if !b.iter().enumerate().all(|(i,&v)|v==(i as u8).wrapping_mul(mul).wrapping_add(seed)){return Err(E::Format);}
    }
    Ok(())
}
impl Runtime {
    // Writes a known pattern to one sector of the disposable snapshot only.
    // Two separate controller sessions prove data survives a controller reset.
    pub fn write_check(&mut self)->Result<u32,crate::vfs::Error>{
        if self.async_active() || self.quiesced {return Err(crate::vfs::Error::Io);}
        let result=self.write_check_inner();
        if result.is_err(){self.failed=true;}
        result
    }
    fn write_check_inner(&mut self)->Result<u32,crate::vfs::Error>{
        use crate::vfs::Error as E;
        let expected=self.with_device_mode(SCRATCH_LBA,|disk|{
            if !crate::gpt::scratch_allowed(disk){return Err(E::Format);}
            scratch_guards(disk)?;
            let mut old=[0;512];disk.read_blocks(SCRATCH_LBA,1,&mut old).map_err(|_|E::Io)?;
            let a=write_pattern(0x53);let b=write_pattern(0xb9);
            let next=if old==[0;512] || old==b {a} else if old==a {b} else {return Err(E::Format);};
            serial::line("STORAGE_WRITE_TARGET_OK");
            // Both the block interface and backend must reject invalid requests.
            if disk.write_blocks(SCRATCH_LBA-1,1,&next)!=Err(Error::Range)
                || disk.write_blocks(SCRATCH_LBA+1,1,&next)!=Err(Error::Range)
                || disk.write_blocks(SCRATCH_LBA,2,&[0;1024])!=Err(Error::Range)
                || disk.write_blocks(SCRATCH_LBA,1,&next[..511])!=Err(Error::Buffer)
                || disk.write_blocks(BLOCKS,1,&next)!=Err(Error::Range){return Err(E::Io);}
            serial::line("STORAGE_WRITE_BOUNDS_OK");
            disk.write_blocks(SCRATCH_LBA,1,&next).map_err(|_|E::Io)?;
            serial::line("STORAGE_WRITE_DMA_OK");
            disk.flush().map_err(|_|E::Io)?;
            serial::line("STORAGE_WRITE_FLUSH_OK");
            Ok(next)
        })?;
        // First session has already disabled bus mastering and unmapped MMIO.
        self.with_device(|disk|{
            if !crate::gpt::scratch_allowed(disk){return Err(E::Format);}
            let mut actual=[0;512];disk.read_blocks(SCRATCH_LBA,1,&mut actual).map_err(|_|E::Io)?;
            if actual!=expected{return Err(E::Io);}
            serial::line("STORAGE_WRITE_REOPEN_OK");
            scratch_guards(disk)?;
            serial::line("STORAGE_WRITE_GUARDS_OK");
            let mut checksum=2166136261u32;
            for v in actual{checksum=(checksum^u32::from(v)).wrapping_mul(16777619);}
            Ok(checksum)
        })
    }
}

impl Runtime {
    /// Overwrite a single preallocated FAT16 file, fixed at 64 bytes.
    /// Never updates directory metadata or FAT allocation tables.
    pub fn save_note(&mut self,text:&[u8])->Result<u32,crate::vfs::Error>{
        if self.async_active() || self.quiesced {return Err(crate::vfs::Error::Io);}
        use crate::vfs::Error as E;
        if text.is_empty() || text.len()>64 || !text.iter().all(|b|(32..=126).contains(b)){return Err(E::Buffer);}
        let mut expected=[0u8;512];expected[..64].fill(b' ');expected[..text.len()].copy_from_slice(text);
        let result=self.save_note_inner(&expected);
        if result.is_err(){self.failed=true;} result
    }
    fn save_note_inner(&mut self,expected:&[u8;512])->Result<u32,crate::vfs::Error>{
        use crate::vfs::Error as E;
        self.with_device_mode(NOTE_LBA,|disk|{
            if !crate::gpt::scratch_allowed(disk) || crate::fat16::note_target(disk)?!=NOTE_LBA {return Err(E::Format);}
            let mut old=[0u8;512];disk.read_blocks(NOTE_LBA,1,&mut old).map_err(|_|E::Io)?;
            if old[64..].iter().any(|&v|v!=0) || !old[..64].iter().all(|v|(32..=126).contains(v)){return Err(E::Format);}
            serial::line("FILE_SAVE_TARGET_OK");
            if disk.write_blocks(NOTE_LBA-1,1,expected)!=Err(Error::Range) || disk.write_blocks(NOTE_LBA+1,1,expected)!=Err(Error::Range) || disk.write_blocks(SCRATCH_LBA,1,expected)!=Err(Error::Range){return Err(E::Io);}
            serial::line("FILE_SAVE_BOUNDS_OK");
            disk.write_blocks(NOTE_LBA,1,expected).map_err(|_|E::Io)?;
            disk.flush().map_err(|_|E::Io)?;
            serial::line("FILE_SAVE_FLUSH_OK");Ok(())
        })?;
        // Independent, read-only session: compare all 512 bytes and ordinary VFS file read.
        self.with_device(|disk|{
            let part=crate::gpt::runtime_partition(disk,0).ok_or(E::Format)?;
            let mut actual=[0u8;512];disk.read_blocks(NOTE_LBA,1,&mut actual).map_err(|_|E::Io)?;
            if &actual!=expected{return Err(E::Io);}
            let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
            let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0)?;let mut v=crate::vfs::Vfs::new();v.mount("nvme",&mut fs)?;
            let mut out=[0u8;64];if v.read("/nvme/SAVE.TXT",&mut out)!=Ok(64) || out[..]!=expected[..64]{return Err(E::Io);}
            serial::line("FILE_SAVE_REOPEN_OK");
            Ok(out.iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619)))
        })
    }
    pub fn save_settings(&mut self, value:crate::settings::Settings)->Result<(),crate::vfs::Error>{
        if self.async_active() || self.quiesced {return Err(crate::vfs::Error::Io);}
        use crate::vfs::Error as E;
        let expected=value.sector();
        let result:Result<(),E>=(|| {
            self.with_device_mode(SETTINGS_LBA,|disk|{
                if !crate::gpt::scratch_allowed(disk) || crate::fat16::settings_target(disk)?!=SETTINGS_LBA {return Err(E::Format);}
                let mut old=[0u8;512];disk.read_blocks(SETTINGS_LBA,1,&mut old).map_err(|_|E::Io)?;
                if old[64..].iter().any(|&v|v!=0) || crate::settings::Settings::decode(&old[..64]).is_none(){return Err(E::Format);}
                if disk.write_blocks(NOTE_LBA,1,&expected)!=Err(Error::Range) || disk.write_blocks(SETTINGS_LBA+1,1,&expected)!=Err(Error::Range){return Err(E::Io);}
                serial::line("SETTINGS_WRITE_BOUNDS_OK");
                disk.write_blocks(SETTINGS_LBA,1,&expected).map_err(|_|E::Io)?;
                disk.flush().map_err(|_|E::Io)?;
                Ok(())
            })?;
            self.with_device(|disk|{
                let part=crate::gpt::runtime_partition(disk,0).ok_or(E::Format)?;
                let mut actual=[0u8;512];disk.read_blocks(SETTINGS_LBA,1,&mut actual).map_err(|_|E::Io)?;
                if actual!=expected{return Err(E::Io);}
                let mut dev=crate::gpt::volume(disk,part).map_err(|_|E::Io)?;
                let mut fs=crate::fat16::Fat16::mount_at(&mut dev,0)?;let mut v=crate::vfs::Vfs::new();v.mount("nvme",&mut fs)?;
                let mut out=[0u8;64];if v.read("/nvme/CONFIG.TXT",&mut out)!=Ok(64) || crate::settings::Settings::decode(&out)!=Some(value){return Err(E::Io);}
                serial::line("SETTINGS_WRITE_REOPEN_OK");Ok(())
            })
        })();
        if result.is_err(){self.failed=true;} result
    }
    pub fn load_settings(&mut self)->Result<crate::settings::Settings,crate::vfs::Error>{
        let mut out=[0u8;64];
        if self.read("/nvme/CONFIG.TXT",&mut out)?!=64{return Err(crate::vfs::Error::Format);}
        crate::settings::Settings::decode(&out).ok_or(crate::vfs::Error::Format)
    }

}
