//! BSP-only launcher for the verified, previously disk-loaded executable.
use crate::{allocator::Frames, screen::{Frame,Region}, serial, user};
pub const NAME: &str = "DISKAPP.ELF";
const BG:u32=0x101c2c;
const BAR:u32=0x192a40;
const TILE:u32=0x27445a;
const ACCENT:u32=0x65efbd;
const WHITE:u32=0xe4edf7;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action { None, Run, Back }
#[derive(Clone, Copy)]
pub struct Layout { run:Region, back:Region }
impl Layout {
    pub fn new(w:usize,h:usize)->Option<Self> {
        if w<640 || h<480 {return None;}
        Some(Self {run:Region::new(w/2-140,h/2-30,280,64),back:Region::new(w/2-140,h/2+64,280,64)})
    }
    pub fn hit(self,x:usize,y:usize)->Action {
        if self.run.contains(x,y) {Action::Run} else if self.back.contains(x,y) {Action::Back} else {Action::None}
    }
    pub fn draw(self,f:Frame,registry:&Registry)->bool {
        let (w,h)=f.dimensions();
        f.rect(0,0,w,h,BG);f.rect(0,0,w,48,BAR);
        f.text(16,14,b"ZEROOS / APPLICATIONS",3,ACCENT);
        f.text(w/2-138,h/2-116,b"INSTALLED: 1",2,WHITE);
        f.text(w/2-138,h/2-88,b"CACHED NVME ELF / RING 3",1,WHITE);
        for (r,title,detail) in [(self.run,NAME.as_bytes(),b"CLICK TO RUN" as &[u8]),(self.back,b"TERMINAL" as &[u8],b"RETURN TO CONSOLE" as &[u8])] {
            f.rect(r.x0,r.y0,280,64,TILE);f.rect(r.x0,r.y0,4,64,ACCENT);
            f.text(r.x0+20,r.y0+12,title,2,WHITE);f.text(r.x0+20,r.y0+40,detail,1,WHITE);
        }
        f.text(w/2-140,h/2+140,b"COMPLETED:",2,WHITE);
        let mut n=registry.completed;let mut digits=[0u8;20];let mut i=20;
        loop {i-=1;digits[i]=b'0'+(n%10) as u8;n/=10;if n==0{break;}}
        f.text(w/2-8,h/2+140,&digits[i..],1,ACCENT);
        if registry.completed!=0 {f.text(w/2-140,h/2+160,b"LAST EXIT: 73 / MEMORY RECLAIMED",1,ACCENT);}
        f.rect(0,h-40,w,40,BAR);f.text(16,h-25,b"ESC - TERMINAL / ENTER - RUN",2,WHITE);
        f.rgb_at(0,0)==Some(BAR) && f.rgb_at(self.run.x0+8,self.run.y0+8)==Some(TILE)
            && f.rgb_at(self.back.x0+8,self.back.y0+8)==Some(TILE)
    }
}
pub struct Registry { completed:u64 }
impl Registry {
    pub fn new()->Self {Self{completed:0}}
    pub fn completed(&self)->u64 {self.completed}
    pub fn contains(name:&[u8])->bool {name.eq_ignore_ascii_case(NAME.as_bytes())}
    pub fn launch(&mut self,frames:&mut Frames,app:&[u8],diagnostic:bool)->bool {
        let Some(next)=self.completed.checked_add(1) else {return false;};
        let before=frames.remaining();
        if !unsafe {user::disk_app_self_test(frames, app, diagnostic)} || frames.remaining()!=before {return false;}
        self.completed=next;
        if diagnostic { serial::write("APPS LIVE LAUNCHES: ");serial::number(next);serial::line(""); }
        if diagnostic { serial::line("APPS_LIVE_RECLAIM_OK"); }
        true
    }
}
pub fn self_test()->bool {
    let Some(l)=Layout::new(640,480) else {return false;};
    if Layout::new(639,480).is_some() || Layout::new(640,479).is_some()
        || l.hit(320,240)!=Action::Run || l.hit(345,345)!=Action::Back
        || l.hit(460,210)!=Action::None || l.hit(180,274)!=Action::None
        || l.hit(0,0)!=Action::None {return false;}
    serial::line("APPS_LAYOUT_SELF_TEST_OK");
    if !Registry::contains(b"DiskApp.elf") || !Registry::contains(b"DISKAPP.ELF")
        || Registry::contains(b"other.elf") || Registry::contains(b"../DISKAPP.ELF") || Registry::new().completed()!=0 {return false;}
    serial::line("APPS_REGISTRY_SELF_TEST_OK");true
}
