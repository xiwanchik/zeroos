//! Modern VirtIO GPU, bounded secondary QEMU compositor scanout; GOP stays primary.
use core::{arch::asm, ptr::{read_volatile,write_volatile}};
use crate::{memory::EarlyAllocator,paging::{self,MmioPage},pci,serial,timer,uefi::MemoryMap};

#[derive(Clone,Copy)]
struct Caps { base:u64, notify_len:u32, multiplier:u32, msi:u8, msix:u8 }
fn u32_at(b:&[u8],o:usize)->Option<u32> { Some(u32::from_le_bytes(b.get(o..o+4)?.try_into().ok()?)) }
// QEMU modern memory BAR4/5: common, ISR, device, notify. Reject any other
// layout rather than probe or resize a live BAR. No capability writes here.
fn parse(c:&[u8;256])->Option<Caps> {
    if c[..4] != [0xf4,0x1a,0x50,0x10] || c[6]&16==0 || c[11]!=3 || c[14]&0x7f!=0 {return None;}
    let low=u32_at(c,0x20)?;
    if low&7!=4 {return None;}
    let base=(u64::from(u32_at(c,0x24)?)<<32)|u64::from(low&!15);
    if base==0 || base&4095!=0 || base.checked_add(0x4000)? >= 1u64<<47 {return None;}
    let mut seen=0u64; let mut kinds=0u8;
    let mut out=Caps{base,notify_len:0,multiplier:0,msi:0,msix:0};
    let mut next=c[0x34];
    while next!=0 {
        if !(0x40..=0xfc).contains(&next) || next&3!=0 {return None;}
        let bit=1u64<<(next/4); if seen&bit!=0 {return None;} seen|=bit;
        let i=next as usize;
        match c[i] {
            0x05 => {if out.msi!=0{return None;}out.msi=next;},
            0x11 => {if out.msix!=0{return None;}out.msix=next;},
            0x09 => {
                let len=c[i+2] as usize;
                if len<16 || i+len>256 {return None;}
                let kind=c[i+3];
                if (1..=4).contains(&kind) && !(kind==2 && c[i+4]==2) {
                    let flag=1u8<<kind; if kinds&flag!=0 || c[i+4]!=4 {return None;} kinds|=flag;
                    let offset=u32_at(c,i+8)?;let size=u32_at(c,i+12)?;
                    let expected=match kind {1=>0,2=>0x3000,3=>0x1000,4=>0x2000,_=>return None};
                    let min=match kind {1=>56,2=>2,3=>1,4=>16,_=>return None};
                    if offset!=expected || size<min || size>(if kind==2 {0x400000} else {4096}) {return None;}
                    if kind==2 {
                        if len<20{return None;}
                        out.notify_len=size;out.multiplier=u32_at(c,i+16)?;
                        if out.multiplier>4096{return None;}
                    }
                }
            },
            _=>{},
        }
        next=c[i+1];
    }
    (kinds==0x1e).then_some(out)
}
const DESC:u64=0;
const AVAIL:u64=128;
const USED:u64=256;
const REQ:u64=512;
const RESP:u64=1024;
const RESPONSE:u64=408;
const QSIZE:u16=8;
unsafe fn w16(p:u64,o:u64,v:u16){write_volatile((p+o) as *mut u16,v);}
unsafe fn w32(p:u64,o:u64,v:u32){write_volatile((p+o) as *mut u32,v);}
unsafe fn w64(p:u64,o:u64,v:u64){write_volatile((p+o) as *mut u64,v);}
unsafe fn r16(p:u64,o:u64)->u16{read_volatile((p+o) as *const u16)}
unsafe fn r32(p:u64,o:u64)->u32{read_volatile((p+o) as *const u32)}
unsafe fn fence(){asm!("mfence",options(nostack,preserves_flags));}
fn log(label:&str,v:u64){serial::write(label);serial::number(v);serial::line("");}
unsafe fn reset(c:&MmioPage)->bool {
    serial::line("VIRTIO GPU RESET READ BEGIN");
    let Some(status)=c.read8(20) else{return false;};
    log("VIRTIO GPU RESET STATUS: ",u64::from(status));
    // Status zero already denotes a completed device reset; do not issue
    // a redundant synchronous reset to a quiescent device.
    if status==0 {serial::line("VIRTIO GPU RESET ALREADY ZERO");return true;}
    serial::line("VIRTIO GPU RESET WRITE BEGIN");
    if !c.write8(20,0){return false;}
    serial::line("VIRTIO GPU RESET WRITE DONE");
    let rate=timer::calibrated_tsc_rate(); if rate==0{return false;}
    let start=timer::tsc();
    while timer::tsc().wrapping_sub(start)<rate.saturating_mul(3) {
        if c.read8(20)==Some(0){serial::line("VIRTIO GPU RESET ACK");return true;}core::hint::spin_loop();
    }
    serial::line("VIRTIO GPU RESET TIMEOUT");false
}
unsafe fn addr(c:&MmioPage,o:usize,p:u64)->bool{c.write32(o,p as u32)&&c.write32(o+4,(p>>32) as u32)}
unsafe fn request(c:&MmioPage,n:&MmioPage,cap:Caps,p:u64,scanouts:u32)->bool {
    // Negotiate VERSION_1 only, split rings, no interrupts or optional features.
    if !c.write8(20,1)||!c.write8(20,3)||!c.write32(0,1)||c.read32(4).unwrap_or(0)&1==0
        || !c.write32(8,0)||!c.write32(12,0)||!c.write32(8,1)||!c.write32(12,1)
        || !c.write8(20,11)||c.read8(20)!=Some(11){return false;}
    serial::line("VIRTIO_GPU_FEATURES_OK");
    if c.read16(18).unwrap_or(0)<2 || !c.write16(22,0)||c.read16(24).unwrap_or(0)<QSIZE
        ||c.read16(28)!=Some(0)||!c.write16(24,QSIZE)||c.read16(24)!=Some(QSIZE){return false;}
    let Some(notify_off)=c.read16(30).and_then(|v|u32::from(v).checked_mul(cap.multiplier)) else{return false;};
    if notify_off&1!=0 || notify_off.checked_add(2).unwrap_or(u32::MAX)>cap.notify_len.min(4096){return false;}
    // One reserved, identity-mapped WB page, never returned to allocator.
    for i in 0..4096u64/4 {w32(p,i*4,0);}
    for i in 0..16 {w32(p,RESP+RESPONSE+i*4,0xa5a5a5a5);}
    // Descriptor 0: request (24-byte GPU control header), NEXT to descriptor 1.
    // Descriptor 1: exactly 408 writable bytes (header + 16 scanout modes).
    w64(p,DESC,p+REQ);w32(p,DESC+8,24);w16(p,DESC+12,1);w16(p,DESC+14,1);
    w64(p,DESC+16,p+RESP);w32(p,DESC+24,RESPONSE as u32);w16(p,DESC+28,2);
    w32(p,REQ,0x0100);w16(p,AVAIL,1); // VRING_AVAIL_F_NO_INTERRUPT
    w16(p,AVAIL+4,0);
    if !c.write16(16,0xffff)||!c.write16(26,0xffff)||!addr(c,32,p+DESC)
        ||!addr(c,40,p+AVAIL)||!addr(c,48,p+USED)||!c.write16(28,1)||c.read16(28)!=Some(1){return false;}
    serial::line("VIRTIO_GPU_QUEUE_OK");
    fence();
    if !pci::virtio_gpu_dma(true,cap.msi,cap.msix)||!c.write8(20,15)||c.read8(20)!=Some(15){return false;}
    w16(p,AVAIL+2,1);fence();
    if !n.write16(notify_off as usize,0){return false;}
    let rate=timer::calibrated_tsc_rate();if rate==0{return false;}
    let start=timer::tsc();
    while r16(p,USED+2)==0 {
        if timer::tsc().wrapping_sub(start)>=rate.saturating_mul(3) || c.read8(20).unwrap_or(0)&0xc0!=0 {serial::line("VIRTIO GPU TIMEOUT OR DEVICE ERROR");return false;}
        core::hint::spin_loop();
    }
    fence();
    let len=r32(p,USED+8);log("VIRTIO GPU RESPONSE BYTES: ",len as u64);
    if r16(p,USED+2)!=1||r32(p,USED+4)!=0||len!=RESPONSE as u32||r32(p,RESP)!=0x1101
        ||r32(p,REQ)!=0x0100||!(0..16).all(|i|r32(p,RESP+RESPONSE+i*4)==0xa5a5a5a5){return false;}
    let mut enabled=0;
    for i in 0..16u64 {
        let o=RESP+24+i*24;let active=r32(p,o+16);
        if active>1 || (active==1&&(i>=u64::from(scanouts)||r32(p,o+8)==0||r32(p,o+12)==0)){return false;}
        if active==1 {enabled+=1;log("VIRTIO GPU WIDTH: ",r32(p,o+8) as u64);log("VIRTIO GPU HEIGHT: ",r32(p,o+12) as u64);}
    }
    log("VIRTIO GPU ACTIVE SCANOUTS: ",enabled);
    serial::line("VIRTIO_GPU_DISPLAY_INFO_OK");true
}
pub unsafe fn self_test(map:&MemoryMap,a:&mut EarlyAllocator<'_>)->Option<Runtime> {
    let Some(cfg)=pci::virtio_gpu_config() else{serial::line("VIRTIO GPU PCI ID MISSING");return None;};
    let Some(cap)=parse(&cfg) else{serial::line("VIRTIO GPU CAPABILITY LAYOUT REJECTED");return None;};
    let end=cap.base+0x4000;
    for i in 0..map.len(){
        let Some(r)=map.region(i) else{return None;};
        let Some(r_end)=r.pages.checked_mul(4096).and_then(|v|v.checked_add(r.start)) else{return None;};
        if r.pages!=0&&cap.base<r_end&&r.start<end&&!matches!(r.kind,0|11){return None;}
    }
    serial::line("VIRTIO_GPU_PCI_CAPS_OK");
    if !pci::virtio_gpu_dma(false,cap.msi,cap.msix){return None;}
    let mut scanouts=0;
    if !paging::with_mmio_page(cap.base+0x2000,|d|{scanouts=d.read32(8).unwrap_or(0);(1..=16).contains(&scanouts)}){return None;}
    log("VIRTIO GPU SCANOUTS: ",scanouts as u64);
    let Some(p)=a.reserve(1) else{return None;};if !paging::dma_identity_page(p){return None;}
    serial::line("VIRTIO_GPU_MMIO_OK");
    let ok=paging::with_virtio_mmio(cap.base,cap.base+0x3000,|c,n|{
        let ran=reset(c)&&request(c,n,cap,p,scanouts);
        // The probe owns no scanout resources. Quiesce PCI bus mastering
        // before reset, then verify both reset and DMA-disabled state.
        // Reserved ring/backing are never released on a failed operation.
        serial::line("VIRTIO GPU BOOT DMA QUIESCE BEGIN");
        let dma_off_before=pci::virtio_gpu_dma(false,cap.msi,cap.msix);
        log("VIRTIO GPU BOOT DMA QUIESCE RESULT: ",dma_off_before as u64);
        let stopped=reset(c); // always reset, including timeout paths
        serial::line("VIRTIO GPU BOOT DMA VERIFY BEGIN");
        let dma_off=pci::virtio_gpu_dma(false,cap.msi,cap.msix);
        if stopped&&dma_off_before&&dma_off{serial::line("VIRTIO_GPU_DMA_STOP_OK");}
        ran&&stopped&&dma_off_before&&dma_off
    });
    let off=pci::virtio_gpu_dma(false,cap.msi,cap.msix);
    if !ok || !off {return None;}
    let backing=a.reserve(BACKING_PAGES)?;
    if !(0..BACKING_PAGES).all(|i|paging::dma_identity_page(backing+i*4096)){return None;}
    Some(Runtime{cap,p,backing,scanouts,root:paging::current_cr3(),active:false,poison:false,compositor:None,next_seq:6,scene3d:false,spin3d:false,live3d:false})
}

// Five serialized commands after GET_DISPLAY_INFO. Reuse descriptors only after
// an exact used-ring completion. Each command is fenced with a unique ID.
const SIDE:u32=64;
const MAX_WIDTH:u32=1280;
const MAX_HEIGHT:u32=800;
const BACKING_PAGES:u64=1000;
const BACKING_BYTES:usize=BACKING_PAGES as usize*4096;
unsafe fn submit(c:&MmioPage,n:&MmioPage,p:u64,notify:usize,seq:u64,kind:u32,len:u32)->bool {
    submit_inner(c,n,p,notify,seq,kind,len,true)
}
unsafe fn submit_inner(c:&MmioPage,n:&MmioPage,p:u64,notify:usize,seq:u64,kind:u32,len:u32,verbose:bool)->bool {
    if seq==0||seq==u64::MAX||len<24||len>64||r16(p,USED+2)!=seq as u16{return false;}
    w32(p,REQ,kind);w32(p,REQ+4,1);w64(p,REQ+8,seq);
    for i in 0..(24/4) {w32(p,RESP+i*4,0);}
    for i in 0..16 {w32(p,RESP+24+i*4,0xa5a5a5a5);}
    w32(p,DESC+8,len);w32(p,DESC+24,24);
    w16(p,AVAIL+4+2*(seq%u64::from(QSIZE)),0);fence();
    w16(p,AVAIL+2,(seq+1) as u16);fence();
    if !n.write16(notify,0){return false;}
    let rate=timer::calibrated_tsc_rate();if rate==0{return false;}
    let start=timer::tsc();
    while r16(p,USED+2)==seq as u16 {
        if timer::tsc().wrapping_sub(start)>=rate.saturating_mul(3)||c.read8(20)!=Some(15){return false;}
        core::hint::spin_loop();
    }
    fence();
    let used=USED+4+8*(seq%u64::from(QSIZE));
    let response=r32(p,RESP);if verbose||response!=0x1100{log("VIRTIO GPU 2D RESPONSE: ",response as u64);}
    r16(p,USED+2)==(seq+1) as u16&&r32(p,used)==0&&r32(p,used+4)==24&&response==0x1100
        &&r32(p,RESP+4)&1==1&&r32(p,RESP+8)==seq as u32&&r32(p,RESP+12)==(seq>>32) as u32
        &&(0..16).all(|i|r32(p,RESP+24+i*4)==0xa5a5a5a5)
}
unsafe fn clear_request(p:u64){for i in 0..16{w32(p,REQ+i*4,0);}}
unsafe fn rect(p:u64,w:u32,h:u32){w32(p,REQ+32,w);w32(p,REQ+36,h);}
// QEMU's 2D transfer reads rows from offset using the full resource stride.
// The full-width, zero-offset fast path copies the entire resource, so
// explicitly account for that case as a full transfer.
fn transfer_region(d:crate::screen::Region,w:u32,h:u32)->Option<(u32,u32,u32,u32,u64,u64)>{
    if w==0||h==0||w>MAX_WIDTH||h>MAX_HEIGHT{return None;}
    let x=d.x0.min(w as usize) as u32;let y=d.y0.min(h as usize) as u32;
    let rw=(d.x1.min(w as usize) as u32).checked_sub(x)?;
    let mut rh=(d.y1.min(h as usize) as u32).checked_sub(y)?;
    if rw==0||rh==0{return None;}
    if x==0&&y==0&&rw==w{rh=h;}
    let stride=u64::from(w)*4;
    let offset=u64::from(y)*stride+u64::from(x)*4;
    let end=offset+u64::from(rh-1)*stride+u64::from(rw)*4;
    if end>stride*u64::from(h)||end>BACKING_BYTES as u64{return None;}
    Some((x,y,rw,rh,offset,u64::from(rw)*u64::from(rh)*4))
}
unsafe fn damage_rect(p:u64,x:u32,y:u32,w:u32,h:u32){
    w32(p,REQ+24,x);w32(p,REQ+28,y);rect(p,w,h);
}
fn notify_offset(c:&MmioPage,cap:Caps)->Option<usize>{
    let off=c.read16(30).and_then(|v|u32::from(v).checked_mul(cap.multiplier))?;
    (off&1==0&&off.checked_add(2)?<=cap.notify_len.min(4096)).then_some(off as usize)
}
unsafe fn scanout(c:&MmioPage,n:&MmioPage,cap:Caps,p:u64,backing:u64,scanouts:u32,w:u32,h:u32)->bool {
    if w==0||h==0||w>MAX_WIDTH||h>MAX_HEIGHT{return false;}
    let bytes=w*h*4;
    if bytes as usize>BACKING_BYTES||!request(c,n,cap,p,scanouts){return false;}
    if r32(p,RESP+40)!=1||r32(p,RESP+32)<w||r32(p,RESP+36)<h{return false;}
    let Some(notify)=notify_offset(c,cap) else{return false;};
    clear_request(p);w32(p,REQ+24,1);w32(p,REQ+28,2);w32(p,REQ+32,w);w32(p,REQ+36,h);
    if !submit(c,n,p,notify,1,0x0101,40){return false;}serial::line("VIRTIO_GPU_RESOURCE_CREATE_OK");
    clear_request(p);w32(p,REQ+24,1);w32(p,REQ+28,1);w64(p,REQ+32,backing);w32(p,REQ+40,bytes);
    if !submit(c,n,p,notify,2,0x0106,48){return false;}serial::line("VIRTIO_GPU_BACKING_ATTACH_OK");
    clear_request(p);rect(p,w,h);w32(p,REQ+48,1);
    if !submit(c,n,p,notify,3,0x0105,56){return false;}serial::line("VIRTIO_GPU_TRANSFER_OK");
    clear_request(p);rect(p,w,h);w32(p,REQ+44,1);
    if !submit(c,n,p,notify,4,0x0103,48){return false;}serial::line("VIRTIO_GPU_SCANOUT_OK");
    clear_request(p);rect(p,w,h);w32(p,REQ+40,1);
    if !submit(c,n,p,notify,5,0x0104,48){return false;}serial::line("VIRTIO_GPU_FLUSH_OK");
    true
}

/// Exclusive BSP owner. Backing and ring remain reserved for the VM lifetime,
/// even on reset failure. Compositor DMA is enabled only during the exclusive
/// window session; the static pattern disables it after its sole flush.
pub struct Runtime {cap:Caps,p:u64,backing:u64,scanouts:u32,root:u64,active:bool,poison:bool,compositor:Option<(u32,u32)>,next_seq:u64,scene3d:bool,spin3d:bool,live3d:bool}
impl Runtime {
    unsafe fn context(&self)->bool {
        let flags:u64;asm!("pushfq", "pop {}",out(reg) flags,options(preserves_flags));
        flags&512==0&&paging::current_cr3()==self.root
    }
    fn available(&self)->bool{!self.active&&!self.poison&&unsafe{self.context()}}
    fn start(&mut self,w:u32,h:u32,keep_dma:bool)->bool {unsafe{
        if !self.available(){return false;}
        let cap=self.cap;let p=self.p;let backing=self.backing;let scanouts=self.scanouts;
        let ok=paging::with_virtio_mmio(cap.base,cap.base+0x3000,|c,n|{
            let ran=reset(c)&&scanout(c,n,cap,p,backing,scanouts,w,h);
            if !ran {let _=reset(c);let _=pci::virtio_gpu_dma(false,cap.msi,cap.msix);return false;}
            // QEMU clears DRIVER_OK when PCI bus mastering is disabled.
            // Keep the live queue enabled until the window session ends.
            keep_dma || pci::virtio_gpu_dma(false,cap.msi,cap.msix)
        });
        if !ok {self.abort_session();return false;}
        self.active=true;self.next_seq=6;true
    }}
    pub fn show_3d(&mut self)->bool {
        if !self.available(){return false;}
        let backing=self.backing;
        let side=crate::render3d::SIDE;
        if !crate::render3d::render(|x,y,rgb| unsafe{w32(backing,u64::from((y*side+x)*4),rgb)}) {return false;}
        serial::line("GPU3D_DEPTH_OK");
        if !self.start(side,side,false){return false;}
        self.scene3d=true;
        serial::line("GPU3D_SCANOUT_OK");true
    }
    // One warm-up frame, then eight synchronous CPU-render + transfer samples.
    // Leave the final scanout visible until the caller explicitly stops it.
    pub fn spin_3d(&mut self)->Option<u64>{unsafe{
        use crate::{render3d,screen::Region};
        if !self.available(){return None;}
        let side=render3d::SIDE;let backing=self.backing;
        let draw=|phase|render3d::render_spin(phase,|x,y,rgb|w32(backing,u64::from((y*side+x)*4),rgb));
        draw(0)?;
        let hz=timer::calibrated_tsc_rate();if hz==0{return None;}
        if !self.start(side,side,true){return None;}
        self.spin3d=true;
        let mut total=0u64;let mut hashes=[0u32;render3d::SPIN_FRAMES];
        let mut samples=[0u64;render3d::SPIN_FRAMES];
        for i in 0..render3d::SPIN_FRAMES {
            let start=timer::tsc();
            let Some(hash)=draw((i+1)%render3d::SPIN_FRAMES) else{let _=self.stop();return None;};
            let Some((bytes,_))=self.transfer(Region::new(0,0,side as usize,side as usize),side,side,false) else{if self.active{let _=self.stop();}return None;};
            let ticks=timer::tsc().wrapping_sub(start);
            if bytes!=u64::from(side)*u64::from(side)*4||ticks==0{let _=self.stop();return None;}
            let Some(sum)=total.checked_add(ticks) else{let _=self.stop();return None;};
            total=sum;hashes[i]=hash;samples[i]=ticks;
        }
        for i in 0..render3d::SPIN_FRAMES {
            log("GPU3D SPIN RGB FNV32: ",u64::from(hashes[i]));
            log("GPU3D SPIN FRAME TSC: ",samples[i]);
        }
        log("GPU3D SPIN FRAMES: ",render3d::SPIN_FRAMES as u64);
        log("GPU3D SPIN TOTAL TSC: ",total);log("GPU3D SPIN TSC HZ: ",hz);
        let Some(scaled)=hz.checked_mul(8000) else{let _=self.stop();return None;};
        let fps_milli=scaled/total;
        log("GPU3D SPIN FPS MILLI: ",fps_milli);
        serial::line("GPU3D_SPIN_SCANOUT_OK");Some(fps_milli)
    }}
    pub fn begin_live_3d(&mut self)->bool {
        if !self.available(){return false;}
        let side=crate::render3d::LIVE_SIDE;let backing=self.backing;
        if !crate::render3d::render_live(0,|x,y,rgb|unsafe{w32(backing,u64::from((y*side+x)*4),rgb)}){return false;}
        if !self.start(side,side,true){return false;}
        self.live3d=true;serial::line("GPU3D_LIVE_HD_OK");serial::line("GPU3D_LIVE_START_OK");true
    }
    pub fn live_3d_frame(&mut self,phase:usize,material:bool,asset:bool)->bool {unsafe{
        use crate::{render3d,screen::Region};
        if !self.active||!self.live3d||self.poison||!self.context(){return false;}
        let side=render3d::LIVE_SIDE;let backing=self.backing;
        let put=|x,y,rgb|w32(backing,u64::from((y*side+x)*4),rgb);
        let ok=if asset{render3d::render_asset(phase,put)}else if material{render3d::render_material(phase,put)}else{render3d::render_live(phase,put)};
        if !ok{return false;}
        self.transfer(Region::new(0,0,side as usize,side as usize),side,side,false).is_some_and(|(bytes,_)|bytes==u64::from(side)*u64::from(side)*4)
    }}
    pub fn show(&mut self)->bool {unsafe{
        if !self.available(){return false;}
        for y in 0..SIDE {for x in 0..SIDE {
            let rgb=match (x<SIDE/2,y<SIDE/2){(true,true)=>0x00ff0000,(false,true)=>0x0000ff00,(true,false)=>0x000000ff,(false,false)=>0x00ffffff};
            w32(self.backing,u64::from((y*SIDE+x)*4),rgb);
        }}
        if !self.start(SIDE,SIDE,false){return false;}
        serial::line("VIRTIO_GPU_2D_READY_OK");true
    }}
    fn frame(&self,w:u32,h:u32)->Option<crate::screen::Frame>{
        if w==0||h==0||w>MAX_WIDTH||h>MAX_HEIGHT{return None;}
        crate::screen::Frame::new(self.backing as usize,BACKING_BYTES,w as usize,h as usize,w as usize,1)
    }
    pub fn begin_compositor(&mut self,manager:&crate::windows::Manager,w:usize,h:usize,free_mib:u64)->bool{
        if !self.available(){return false;}
        let (Ok(w),Ok(h))=(u32::try_from(w),u32::try_from(h)) else{return false;};
        let Some(f)=self.frame(w,h) else{return false;};
        if !manager.draw(f,free_mib)||!self.start(w,h,true){return false;}
        self.compositor=Some((w,h));true
    }
    pub fn compositor_active(&self)->bool{self.active&&self.compositor.is_some()&&!self.poison}
    pub fn update_compositor(&mut self,manager:&crate::windows::Manager,damage:crate::screen::Region,free_mib:u64)->bool{unsafe{
        let Some((w,h))=self.compositor else{return false;};
        if !self.compositor_active()||!self.context(){return false;}
        let Some(f)=self.frame(w,h) else{self.abort_session();return false;};
        if !manager.draw(f.clipped(damage),free_mib){let _=self.stop();return false;}
        let Some((bytes,ticks))=self.transfer(damage,w,h,true) else{return false;};
        log("VIRTIO GPU UPDATE BYTES: ",bytes);
        log("VIRTIO GPU UPDATE TSC: ",ticks);
        if bytes<u64::from(w)*u64::from(h)*4{serial::line("VIRTIO_GPU_PARTIAL_TRANSFER_OK");}
        true
    }}
    // Shared, synchronous transfer/flush path. Benchmark excludes CPU drawing
    // and successful serial output, but includes MMIO mapping and completion.
    unsafe fn transfer(&mut self,damage:crate::screen::Region,w:u32,h:u32,verbose:bool)->Option<(u64,u64)>{
        if !self.active||self.poison||!self.context(){return None;}
        let Some((x,y,rw,rh,offset,bytes))=transfer_region(damage,w,h) else{let _=self.stop();return None;};
        let cap=self.cap;let p=self.p;let seq=self.next_seq;
        let started=timer::tsc();
        let ok=paging::with_virtio_mmio(cap.base,cap.base+0x3000,|c,n|{
            let ran=(||{
                let status=c.read8(20);
                if seq>u64::MAX-2||status!=Some(15){log("VIRTIO GPU UPDATE DEVICE STATUS: ",u64::from(status.unwrap_or(255)));return false;}
                let Some(notify)=notify_offset(c,cap) else{return false;};
                // Transfer only the clipped damage with the correct byte offset.
                clear_request(p);damage_rect(p,x,y,rw,rh);w64(p,REQ+40,offset);w32(p,REQ+48,1);
                if !submit_inner(c,n,p,notify,seq,0x0105,56,verbose){log("VIRTIO GPU UPDATE TRANSFER FAILED SEQ: ",seq);return false;}
                clear_request(p);damage_rect(p,x,y,rw,rh);w32(p,REQ+40,1);
                if !submit_inner(c,n,p,notify,seq+1,0x0104,48,verbose){log("VIRTIO GPU UPDATE FLUSH FAILED SEQ: ",seq+1);return false;}
                true
            })();
            if !ran{let _=reset(c);let _=pci::virtio_gpu_dma(false,cap.msi,cap.msix);}
            ran
        });
        if !ok{self.abort_session();return None;}
        self.next_seq+=2;
        Some((bytes,timer::tsc().wrapping_sub(started)))
    }
    pub fn benchmark(&mut self)->Option<[u64;2]>{unsafe{
        use crate::screen::Region;
        if !self.available(){return None;}
        let (w,h)=(MAX_WIDTH,MAX_HEIGHT);
        let f=self.frame(w,h)?;
        let full=Region::new(0,0,w as usize,h as usize);
        let partial=Region::new(50,100,290,160);
        f.rect(0,0,w as usize,h as usize,0x101c2c);
        if !self.start(w,h,true){return None;}
        let mut totals=[0u64;2];let mut bytes=[0u64;2];
        // Two warm-up pairs then eight measured pairs. Reverse order each pair.
        for pair in 0..10usize {
            for step in 0..2usize {
                let mode=(pair+step)%2;
                let color=if (pair*2+step)%2==0{0x32766c}else{0x30465a};
                f.rect(50,100,290,160,color);
                let region=if mode==0{full}else{partial};
                let Some((n,ticks))=self.transfer(region,w,h,false) else{if self.active{let _=self.stop();}return None;};
                if n!=[4096000,185600][mode]||ticks==0{let _=self.stop();return None;}
                if pair>=2 {
                    totals[mode]+=ticks;bytes[mode]+=n;
                    log(if mode==0{"GPU BENCH FULL TSC: "}else{"GPU BENCH PARTIAL TSC: "},ticks);
                }
            }
        }
        if !self.stop(){return None;}
        log("GPU BENCH SAMPLES PER MODE: ",8);
        log("GPU BENCH FULL BYTES: ",bytes[0]);log("GPU BENCH PARTIAL BYTES: ",bytes[1]);
        log("GPU BENCH FULL TOTAL TSC: ",totals[0]);log("GPU BENCH PARTIAL TOTAL TSC: ",totals[1]);
        log("GPU BENCH TSC HZ: ",timer::calibrated_tsc_rate());
        serial::line("VIRTIO_GPU_BENCHMARK_OK");Some(totals)
    }}
    // Never return reserved backing to the allocator, even if reset fails.
    // If bus mastering cannot be disabled, do not enter another context.
    unsafe fn abort_session(&mut self){
        let cap=self.cap;
        let stopped=paging::with_virtio_mmio(cap.base,cap.base+0x3000,|c,_|reset(c));
        let off=pci::virtio_gpu_dma(false,cap.msi,cap.msix);
        self.active=false;self.compositor=None;self.scene3d=false;self.spin3d=false;self.live3d=false;self.poison=true;
        if !stopped{serial::line("VIRTIO GPU RESET FAILED; backing quarantined");}
        if !off{serial::line("VIRTIO GPU DMA DISABLE FAILED");crate::halt();}
    }
    pub fn stop(&mut self)->bool {unsafe{
        if !self.active||self.poison||!self.context(){return false;}
        let cap=self.cap;
        let stopped=paging::with_virtio_mmio(cap.base,cap.base+0x3000,|c,_|reset(c));
        let off=pci::virtio_gpu_dma(false,cap.msi,cap.msix);
        let was_compositor=self.compositor.take().is_some();
        let was_3d=core::mem::replace(&mut self.scene3d,false);
        let was_spin=core::mem::replace(&mut self.spin3d,false);
        let was_live=core::mem::replace(&mut self.live3d,false);
        self.active=false;self.poison=!(stopped&&off);
        if !off{serial::line("VIRTIO GPU DMA DISABLE FAILED");crate::halt();}
        if self.poison{serial::line("VIRTIO GPU RESET FAILED; backing quarantined");return false;}
        serial::line(if was_compositor{"VIRTIO_GPU_COMPOSITOR_STOP_OK"}else{"VIRTIO_GPU_2D_STOP_OK"});if was_3d{serial::line("GPU3D_STOP_OK");}if was_spin{serial::line("GPU3D_SPIN_STOP_OK");}if was_live{serial::line("GPU3D_LIVE_STOP_OK");}true
    }}
}
