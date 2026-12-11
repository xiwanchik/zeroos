//! Explicit BSP-owned native GUI capability. Copied pixels and queued events.
use super::*;

pub(crate) const COLS:usize=16;
pub(crate) const ROWS:usize=12;
pub(crate) const PIXELS:usize=COLS*ROWS;
const BYTES:u64=(PIXELS*4) as u64;
const _:()=assert!(PIXELS==abi::GUI_PIXELS);
const COLORS:[u32;3]=[0x65b59a,0x8c9bc8,0xd9b78c];
static A:[u8;4096+SIZE]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_a.bin"));
static B:[u8;4096+SIZE]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_b.bin"));
static C:[u8;4096+SIZE]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_c.bin"));
const SIZE:usize=include_bytes!("../apps/alpha_a.bin").len();
static NOTE:[u8;4096+include_bytes!("../apps/alpha_note.bin").len()]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_note.bin"));
static FILES:[u8;4096+include_bytes!("../apps/alpha_files.bin").len()]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_files.bin"));
static FILE_DATA:[u8;4096+include_bytes!("../apps/alpha_file_data.bin").len()]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_file_data.bin"));
const CLIENTS:[&[u8];5]=[&A,&B,&C,&NOTE,&FILES];
static DOCUMENT:[u8;4096+include_bytes!("../apps/alpha_document.bin").len()]=crate::vfs::lifecycle_elf(include_bytes!("../apps/alpha_document.bin"));
pub(crate) const TEXT_COLS:usize=32;
pub(crate) const TEXT_ROWS:usize=6;
pub(crate) const TEXT_CELLS:usize=TEXT_COLS*TEXT_ROWS;
const _:()=assert!(TEXT_CELLS==abi::GUI_TEXT_CELLS);
pub(crate) fn text_digest(cells:&[u8;TEXT_CELLS])->u64{
    cells.iter().fold(0xcbf29ce484222325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x100000001b3))
}

pub(crate) struct Surface {
    pixels:[u32;PIXELS], text:Option<[u8;TEXT_CELLS]>, revision:u64,
    events:[u64;8], head:usize, len:usize, document:bool, document_cut:bool, namespace:bool, namespace_cut:bool, home:bool,
}
impl Surface {
    fn new(text:bool)->Self{Self{pixels:[0;PIXELS],text:if text{Some([b' ';TEXT_CELLS])}else{None},revision:0,events:[0;8],head:0,len:0,document:false,document_cut:false,namespace:false,namespace_cut:false,home:false}}
    fn push(&mut self,event:u64)->bool{
        if self.len==self.events.len(){return false;}
        self.events[(self.head+self.len)%self.events.len()]=event;self.len+=1;true
    }
    fn request(&mut self,space:&paging::UserSpace,ptr:u64,len:u64)->Option<i64>{
        if len!=abi::GUI_REQUEST_BYTES{return Some(-22);}
        let Some(alias)=file_stack_alias(space,ptr,len) else{return Some(-14);};
        let mut raw=[0u8;32];
        for (i,b) in raw.iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
        let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
        let (op,buffer,count,reserved)=(word(0),word(8),word(16),word(24));
        if reserved!=0{return Some(-22);}
        match op {
            abi::GUI_PRESENT if count==BYTES && self.text.is_none()=>{
                let Some(data)=file_stack_alias(space,buffer,count) else{return Some(-14);};
                if data<alias+len && alias<data+count{return Some(-22);}
                let mut next=[0u32;PIXELS];
                for (i,pixel) in next.iter_mut().enumerate(){
                    let mut b=[0u8;4];
                    for (j,v) in b.iter_mut().enumerate(){*v=unsafe{read_volatile((data+(i*4+j) as u64) as *const u8)};}
                    *pixel=u32::from_le_bytes(b);if *pixel>0xffffff{return Some(-22);}
                }
                let Some(rev)=self.revision.checked_add(1) else{return Some(-75);};
                self.pixels=next;self.revision=rev;Some(0)
            },
            abi::GUI_TEXT if count==TEXT_CELLS as u64 && self.text.is_some()=>{
                let Some(data)=file_stack_alias(space,buffer,count) else{return Some(-14);};
                if data<alias+len && alias<data+count{return Some(-22);}
                let mut next=[0u8;TEXT_CELLS];
                for (i,b) in next.iter_mut().enumerate(){
                    *b=unsafe{read_volatile((data+i as u64) as *const u8)};
                    if !(32..=126).contains(b){return Some(-22);}
                }
                let Some(rev)=self.revision.checked_add(1) else{return Some(-75);};
                self.text=Some(next);self.revision=rev;Some(0)
            },
            abi::GUI_WAIT if buffer==0 && count==0=>{
                if self.len==0{return None;}
                let event=self.events[self.head];self.events[self.head]=0;
                self.head=(self.head+1)%self.events.len();self.len-=1;Some(event as i64)
            },
            _=>Some(-22),
        }
    }
    pub(super) fn home(&self)->bool{self.home}
    pub(super) fn namespace(&self)->bool{self.namespace}
    pub(super) fn namespace_cut(&self)->bool{self.namespace_cut}
    pub(super) fn document(&self)->bool{self.document}
    pub(super) fn document_cut(&self)->bool{self.document_cut}
    pub(crate) fn revision(&self)->u64{self.revision}
    pub(crate) fn pixels(&self)->&[u32;PIXELS]{&self.pixels}
    pub(crate) fn text(&self)->Option<&[u8;TEXT_CELLS]>{self.text.as_ref()}
}
impl TaskTable {
    pub(crate) fn spawn_alpha_client(&mut self,frames:&mut crate::allocator::Frames,role:usize)->Option<u64>{
        self.guard();let raw=*CLIENTS.get(role)?;
        let pid=self.spawn_runtime_elf(frames,raw)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        t.surface=Some(Surface::new(role>=3));
        // Only Files receives the existing explicit read-only file ABI.
        // No workspace mutation plan, device mapping or AP placement.
        if role==4{t.file_probe=true;}
        Some(pid)
    }
    pub(crate) fn spawn_alpha_file_data(&mut self,frames:&mut crate::allocator::Frames,cut:bool,home:bool)->Option<u64>{
        self.guard();if self.slots.iter().flatten().any(|t|t.surface.as_ref().is_some_and(|s|s.namespace())){return None;}
        let pid=self.spawn_runtime_elf(frames,&FILE_DATA)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut surface=Surface::new(true);surface.namespace=true;surface.namespace_cut=cut;surface.home=home;t.surface=Some(surface);t.file_probe=true;Some(pid)
    }
    pub(crate) fn spawn_alpha_document(&mut self,frames:&mut crate::allocator::Frames,cut:bool,home:bool)->Option<u64>{
        self.guard();if self.slots.iter().flatten().any(|t|t.surface.as_ref().is_some_and(|s|s.document())){return None;}
        let pid=self.spawn_runtime_elf(frames,&DOCUMENT)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut surface=Surface::new(true);surface.document=true;surface.document_cut=cut;surface.home=home;t.surface=Some(surface);t.file_probe=true;Some(pid)
    }
    pub(crate) fn gui_surface(&self,pid:u64)->Option<&Surface>{
        self.guard();self.slots.iter().flatten().find(|t|t.process.pid==pid && t.owner.is_none() && !finished(t.process.state))?.surface.as_ref()
    }
    pub(crate) fn gui_event(&mut self,pid:u64,event:u64)->bool{
        self.guard();
        if !matches!(event>>32,1|2) || (event>>32==1 && (event&0xffffffff)>255)
            || (event>>32==2 && (((event>>16)&0xffff)>=COLS as u64 || (event&0xffff)>=ROWS as u64)){return false;}
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid && t.owner.is_none() && !finished(t.process.state))
            .and_then(|t|t.surface.as_mut()).is_some_and(|s|s.push(event))
    }
    pub(super) fn service_gui(&mut self){
        for t in self.slots.iter_mut().flatten(){
            let Some(Block::Gui(token))=t.blocked else{continue;};
            if token==0 || t.owner.is_some() || t.ap_runtime || t.process.uid!=abi::UID_GUEST || t.process.state!=ProcessState::Blocked{crate::halt();}
            let Some(c)=t.context.as_mut() else{crate::halt();};
            if !c.valid(&t.process) || c.frame[14]!=0{crate::halt();}
            let Some(surface)=t.surface.as_mut() else{crate::halt();};
            let Some(result)=surface.request(&t.process.space,c.frame[12],c.frame[7]) else{continue;};
            c.frame[14]=result as u64;t.blocked=None;t.process.state=ProcessState::Ready;t.ready_since=unsafe{crate::timer::tsc()};
        }
    }
    pub(super) fn gui_self_test(&mut self,frames:&mut crate::allocator::Frames)->bool{
        let before=frames.remaining();let Some(allocated)=frames.audit_allocated() else{return false;};
        if self.list().next().is_some(){return false;}
        self.next_pid=24000;
        for i in 0..3{if self.spawn_alpha_client(frames,i)!=Some(24000+i as u64){return false;}}
        if self.spawn_runtime_elf(frames,&A)!=Some(24003) || frames.remaining()!=before-24{return false;}
        for _ in 0..128{
            self.wake_blocked();
            if self.slots[..3].iter().flatten().all(|t|matches!(t.blocked,Some(Block::Gui(_)))) && self.console_finished(24003)==Some(("EXITED",Some(77))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if self.console_finished(24003)!=Some(("EXITED",Some(77))) || self.reap_for(frames,Some(24003))!=1{return false;}
        for (i,&color) in COLORS.iter().enumerate(){
            let Some(s)=self.gui_surface(24000+i as u64) else{return false;};
            if s.revision!=1 || s.pixels.iter().any(|&p|p!=color) || s.len!=0{return false;}
        }
        if !self.slots[..3].iter().flatten().all(|t|matches!(t.blocked,Some(Block::Gui(_))))
            || self.gui_event(24003,1u64<<32|120) || self.gui_event(24000,3u64<<32) || self.gui_event(24000,2u64<<32|16<<16){return false;}
        if !self.gui_event(24000,1u64<<32|120) || !self.gui_event(24001,1u64<<32|102){return false;}
        for _ in 0..32{
            self.wake_blocked();
            if self.gui_surface(24000).is_some_and(|s|s.revision==2) && self.console_finished(24001)==Some(("FAULTED",None)) && matches!(self.slots[0].as_ref().unwrap().blocked,Some(Block::Gui(_))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if self.console_finished(24001)!=Some(("FAULTED",None)) || self.gui_surface(24001).is_some()
            || self.reap_for(frames,Some(24001))!=1 || self.gui_event(24001,1u64<<32|120){return false;}
        if !self.gui_surface(24000).is_some_and(|s|s.revision==2 && s.pixels[0]==(COLORS[0]^120) && s.pixels[1]==COLORS[0])
            || !self.gui_surface(24002).is_some_and(|s|s.revision==1 && s.pixels[0]==COLORS[2]){return false;}
        // Bounded queue and FIFO; full queue cannot overwrite older events.
        for n in 0..8{if !self.gui_event(24002,1u64<<32|n){return false;}}
        if self.gui_event(24002,1u64<<32|99){return false;}
        let mut observed=1;
        for _ in 0..64{
            self.wake_blocked();
            let Some(s)=self.gui_surface(24002) else{return false;};
            if s.revision!=observed{
                if s.revision!=observed+1 || s.pixels[0]!=(COLORS[2]^((s.revision-2) as u32)){return false;}
                observed=s.revision;
            }
            if self.gui_surface(24002).is_some_and(|s|s.revision==9) && matches!(self.slots[2].as_ref().unwrap().blocked,Some(Block::Gui(_))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if observed!=9 || !self.gui_surface(24002).is_some_and(|s|s.revision==9 && s.pixels[0]==(COLORS[2]^7) && s.len==0){return false;}
        if !self.gui_event(24000,1u64<<32|113){return false;}
        for _ in 0..8{if self.dispatch()==Some((24000,"EXITED")){break;}}
        if self.console_finished(24000)!=Some(("EXITED",Some(0))) || self.reap_for(frames,Some(24000))!=1
            || !self.cancel(24002) || self.gui_surface(24002).is_some() || self.reap_for(frames,Some(24002))!=1
            || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        // A real text client plus the same unadmitted ELF exercises the new
        // copied-cell capability without changing the existing RGB gate.
        if self.spawn_alpha_client(frames,3)!=Some(24004) || self.spawn_runtime_elf(frames,&NOTE)!=Some(24005) || frames.remaining()!=before-12{return false;}
        let mut blank=[b' ';TEXT_CELLS];blank[..18].copy_from_slice(b"NOTEPAD / VOLATILE");
        for _ in 0..64{
            self.wake_blocked();
            if self.gui_surface(24004).is_some_and(|s|s.revision()==1) && self.console_finished(24005)==Some(("EXITED",Some(77))) && matches!(self.slots[0].as_ref().unwrap().blocked,Some(Block::Gui(_))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if !self.gui_surface(24004).is_some_and(|s|s.revision()==1 && s.text()==Some(&blank)) || self.console_finished(24005)!=Some(("EXITED",Some(77))) || self.reap_for(frames,Some(24005))!=1 || self.gui_event(24005,1u64<<32|97){return false;}
        if !self.gui_event(24004,1u64<<32|97) || !self.gui_event(24004,1u64<<32|98) || !self.gui_event(24004,1u64<<32|8){return false;}
        blank[32]=b'a';
        for _ in 0..32{
            self.wake_blocked();
            if self.gui_surface(24004).is_some_and(|s|s.revision()==4) && matches!(self.slots[0].as_ref().unwrap().blocked,Some(Block::Gui(_))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if !self.gui_surface(24004).is_some_and(|s|s.revision()==4 && s.text()==Some(&blank) && s.len==0) || !self.cancel(24004) || self.gui_surface(24004).is_some() || self.reap_for(frames,Some(24004))!=1 || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        // The very same file client without explicit admission must not
        // enumerate the disk. Its first metadata syscall returns ENOSYS.
        if self.spawn_runtime_elf(frames,&FILES)!=Some(24006){return false;}
        for _ in 0..16{if self.dispatch()==Some((24006,"EXITED")){break;}}
        if self.console_finished(24006)!=Some(("EXITED",Some(77))) || self.reap_for(frames,Some(24006))!=1
            || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        // The same disk editor with no explicit document grant must exit 77.
        if self.spawn_runtime_elf(frames,&DOCUMENT)!=Some(24007){return false;}
        for _ in 0..16{if self.dispatch()==Some((24007,"EXITED")){break;}}
        if self.console_finished(24007)!=Some(("EXITED",Some(77))) || self.reap_for(frames,Some(24007))!=1
            || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        // The scoped writer cannot be enabled by loading the same ELF directly.
        if self.spawn_runtime_elf(frames,&FILE_DATA)!=Some(24008){return false;}
        for _ in 0..16{if self.dispatch()==Some((24008,"EXITED")){break;}}
        if self.console_finished(24008)!=Some(("EXITED",Some(77))) || self.reap_for(frames,Some(24008))!=1
            || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        use crate::vfs::DesktopFileCommand as C;
        if !matches!(C::parse(b"c user-a hello"),Ok(C::Create("user-a",data)) if data==b"hello") || !matches!(C::parse(b"p user-a user-b"),Ok(C::Copy("user-a","user-b")))
            || !matches!(C::parse(b"r user-b user-c"),Ok(C::Rename("user-b","user-c"))) || !matches!(C::parse(b"d user-a"),Ok(C::Delete("user-a")))
            || !matches!(C::parse(b"o user-c"),Ok(C::Open("user-c"))) || !matches!(C::parse(b"l 0"),Ok(C::List(0))){return false;}
        for bad in [b"d hello.bin".as_slice(),b"d user-a/../hello.bin",b"p user-a user-a",b"r user-a desktop.txt",b"l 100",b"o USER-A",b"d user-",b"c user-a\x00"]{if C::parse(bad).is_ok(){return false;}}
        // HOME requires three RGB clients plus independent Notepad and Files.
        // Execute all five before any storage I/O; the two file clients block
        // on their first request. The fifth task must enter via its own TSS
        // stack, not share another task's stack or silently evict a client.
        if self.home_capacity || !self.set_home_capacity(true){return false;}
        let first=self.next_pid;
        for i in 0..3{if self.spawn_alpha_client(frames,i)!=Some(first+i as u64){return false;}}
        if self.spawn_alpha_document(frames,false,true)!=Some(first+3) || self.spawn_alpha_file_data(frames,false,true)!=Some(first+4)
            || frames.remaining()!=before-30 || self.list().count()!=5 || self.set_home_capacity(false)
            || self.spawn_runtime_elf(frames,&A).is_some() || self.next_pid!=first+5{return false;}
        for (i,a) in self.slots.iter().enumerate(){
            let Some(a)=a else{return false;};
            if a.owner.is_some() || a.ap_runtime || a.process.uid!=abi::UID_GUEST{return false;}
            for (j,b) in self.slots.iter().enumerate().skip(i+1){
                let Some(b)=b else{return false;};
                if a.process.space.root==b.process.space.root || a.process.space.pages.iter().chain(a.process.space.extra.iter()).filter(|&&p|p!=0).any(|p|b.process.space.pages.contains(p)||b.process.space.extra.contains(p))
                    || cpu::task_entry_stack_top(j).abs_diff(cpu::task_entry_stack_top(i))<32*1024{return false;}
            }
        }
        for _ in 0..128{
            if self.slots[..3].iter().flatten().all(|t|matches!(t.blocked,Some(Block::Gui(_)))) && self.slots[3..].iter().flatten().all(|t|matches!(t.blocked,Some(Block::FileRead(_)))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if !self.slots[..3].iter().flatten().all(|t|matches!(t.blocked,Some(Block::Gui(_))))
            || !self.slots[3..].iter().flatten().all(|t|matches!(t.blocked,Some(Block::FileRead(_))))
            || !self.gui_surface(first+3).is_some_and(|s|s.document()&&s.home()&&!s.namespace())
            || !self.gui_surface(first+4).is_some_and(|s|s.namespace()&&s.home()&&!s.document())
            || !cpu::default_entry_stack_selected(){return false;}
        for pid in first..first+5{if !self.cancel(pid){return false;}}
        if self.reap(frames)!=5 || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated)
            || !self.set_home_capacity(false) || self.home_capacity || self.list().next().is_some(){return false;}
        serial::line("ZEROOS_P6_HOME_FIVE_TASKS_OK");
        serial::line("ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK");true
    }
}
