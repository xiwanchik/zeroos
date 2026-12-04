//! First framebuffer desktop, owned by the BSP console; no windows or GPU acceleration.
use crate::{screen::Frame, serial};
const BG: u32 = 0x101c2c;
const BAR: u32 = 0x192a40;
const TILE: u32 = 0x27445a;
const ACCENT: u32 = 0x65efbd;
const WHITE: u32 = 0xe4edf7;
#[derive(Clone, Copy)]
struct Rect { x: usize, y: usize, w: usize, h: usize }
impl Rect {
    fn contains(self, x: usize, y: usize) -> bool {
        x >= self.x && y >= self.y && x-self.x < self.w && y-self.y < self.h
    }
    fn paint(self, f: Frame, color: u32) { f.rect(self.x,self.y,self.w,self.h,color); }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action { None, Info, Terminal }
#[derive(Clone, Copy)]
pub struct Layout { info: Rect, terminal: Rect }
impl Layout {
    pub fn new(w: usize, h: usize) -> Option<Self> {
        if w < 640 || h < 480 { return None; }
        let x = w/2-140; let y = h/2;
        Some(Self { info: Rect { x,y:y-30,w:280,h:64 }, terminal: Rect { x,y:y+64,w:280,h:64 } })
    }
    pub fn hit(self, x: usize, y: usize) -> Action {
        if self.info.contains(x,y) { Action::Info }
        else if self.terminal.contains(x,y) { Action::Terminal }
        else { Action::None }
    }
    pub fn draw(self, f: Frame, show_info: bool, free_mib: u64) -> bool {
        let (w,h) = f.dimensions();
        f.rect(0,0,w,h,BG);
        f.rect(0,0,w,48,BAR);
        f.rect(0,48,w,2,ACCENT);
        f.text(20,14,b"ZEROOS",3,ACCENT);
        f.text(w-126,20,b"0.28.1",2,WHITE);
        f.text(w/2-120,h/2-130,b"WORKSPACE",3,WHITE);
        f.text(w/2-150,h/2-88,b"SELECT AN APPLICATION",2,0xa2b9cb);
        self.info.paint(f,TILE);
        f.rect(self.info.x,self.info.y,4,self.info.h,ACCENT);
        f.text(self.info.x+20,self.info.y+12,b"SYSTEM INFO",2,WHITE);
        if show_info {
            f.text(self.info.x+20,self.info.y+40,b"FREE MIB:",1,ACCENT);
            let mut digits=[0u8;20]; let mut i=20; let mut n=free_mib;
            loop { i-=1; digits[i]=b'0'+(n%10) as u8; n/=10; if n==0 { break; } }
            f.text(self.info.x+80,self.info.y+40,&digits[i..],1,WHITE);
        } else { f.text(self.info.x+20,self.info.y+40,b"VIEW AVAILABLE MEMORY",1,0xa2b9cb); }
        self.terminal.paint(f,TILE);
        f.rect(self.terminal.x,self.terminal.y,4,self.terminal.h,ACCENT);
        f.text(self.terminal.x+20,self.terminal.y+12,b"TERMINAL",2,WHITE);
        f.text(self.terminal.x+20,self.terminal.y+40,b"OPEN COMMAND CONSOLE",1,0xa2b9cb);
        f.rect(0,h-40,w,40,BAR);
        f.text(16,h-25,b"ESC - TERM / W - WIN / A - APPS / F - FILES / S - SETTINGS",1,WHITE);
        f.text(w-156,h-25,b"UEFI FRAMEBUFFER",1,0xa2b9cb);
        // Read actual mapped framebuffer pixels, outside the cursor and glyphs.
        f.rgb_at(0,0)==Some(BAR) && f.rgb_at(0,48)==Some(ACCENT)
            && f.rgb_at(self.info.x+8,self.info.y+8)==Some(TILE)
            && f.rgb_at(w-1,h-1)==Some(BAR)
    }
}
pub fn self_test() -> bool {
    let Some(l)=Layout::new(640,480) else { return false; };
    if Layout::new(639,480).is_some() || Layout::new(640,479).is_some()
        || l.hit(320,240)!=Action::Info || l.hit(345,255)!=Action::Info
        || l.hit(345,345)!=Action::Terminal || l.hit(180,210)!=Action::Info
        || l.hit(460,210)!=Action::None || l.hit(180,274)!=Action::None
        || l.hit(0,0)!=Action::None { return false; }
    serial::line("DESKTOP_LAYOUT_SELF_TEST_OK"); true
}
