//! BSP-only bounded command buffer for a trusted Ring-3 graphics demo.
use crate::{screen::{Frame,Region},serial};
pub const SYSCALL:u64=0x100;
pub const WIDTH:u32=320;
pub const HEIGHT:u32=200;
pub const CAPACITY:usize=4;
pub const REQUEST_SIZE:u64=20;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Rect { x:u32,y:u32,w:u32,h:u32,rgb:u32 }
const EMPTY:Rect=Rect{x:0,y:0,w:0,h:0,rgb:0};
#[derive(Clone,Copy)]
pub struct Batch { rects:[Rect;CAPACITY],len:usize,pub rejected:u32 }
impl Batch {
    pub const fn new()->Self {Self{rects:[EMPTY;CAPACITY],len:0,rejected:0}}
    pub fn reject(&mut self,code:i64)->u64 {self.rejected=self.rejected.saturating_add(1);code as u64}
    pub fn push(&mut self,raw:[u8;20])->u64 {
        let word=|i:usize|u32::from_le_bytes([raw[i],raw[i+1],raw[i+2],raw[i+3]]);
        let r=Rect{x:word(0),y:word(4),w:word(8),h:word(12),rgb:word(16)};
        if r.w==0 || r.h==0 || r.x.checked_add(r.w).is_none_or(|v|v>WIDTH)
            || r.y.checked_add(r.h).is_none_or(|v|v>HEIGHT) || r.rgb>0xffffff {return self.reject(-22);}
        if self.len==CAPACITY{return self.reject(-28);}
        self.rects[self.len]=r;self.len+=1;0
    }
    pub fn demo_verified(&self)->bool { self.len==4 && self.rejected==4 && self.rects==[
        Rect{x:0,y:0,w:320,h:200,rgb:0x192a40},Rect{x:16,y:16,w:288,h:168,rgb:0x27445a},
        Rect{x:32,y:32,w:120,h:100,rgb:0x65efbd},Rect{x:168,y:32,w:120,h:100,rgb:0x315b91}] }
    pub fn present(&self,f:Frame)->bool {
        let (w,h)=f.dimensions();if w<640||h<480{return false;}
        let x=(w-WIDTH as usize)/2;let y=(h-HEIGHT as usize)/2;
        f.rect(0,0,w,h,0x101c2c);f.text(16,14,b"ZEROOS / USER GRAPHICS",2,0x65efbd);
        f.text(16,h-28,b"RING 3 DRAW COMMANDS / ESC - TERMINAL",1,0xe4edf7);
        let clipped=f.clipped(Region::new(x,y,WIDTH as usize,HEIGHT as usize));
        for r in &self.rects[..self.len]{clipped.rect(x+r.x as usize,y+r.y as usize,r.w as usize,r.h as usize,r.rgb);}
        let ok=f.rgb_at(x,y)==Some(0x192a40)&&f.rgb_at(x+20,y+20)==Some(0x27445a)
            && f.rgb_at(x+40,y+40)==Some(0x65efbd)&&f.rgb_at(x+180,y+40)==Some(0x315b91)
            && f.rgb_at(x-1,y)==Some(0x101c2c)&&f.rgb_at(x+320,y)==Some(0x101c2c);
        if ok{serial::line("GFX_FRAMEBUFFER_OK");}ok
    }
}
