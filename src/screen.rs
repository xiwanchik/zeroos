//! CPU framebuffer renderer with half-open rectangular clipping.
use core::{ptr,sync::atomic::{AtomicBool,Ordering}};
static LIGHT:AtomicBool=AtomicBool::new(false);
pub(crate) fn set_terminal_light(light:bool){LIGHT.store(light,Ordering::Relaxed);}
pub(crate) fn terminal_bg()->u32{if LIGHT.load(Ordering::Relaxed){0xe7edf5}else{0x0b111c}}
fn terminal_fg()->u32{if LIGHT.load(Ordering::Relaxed){0x162638}else{0xe4edf7}}
fn terminal_accent()->u32{if LIGHT.load(Ordering::Relaxed){0x176456}else{0x65efbd}}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Region { pub x0: usize, pub y0: usize, pub x1: usize, pub y1: usize }
impl Region {
    pub(crate) fn new(x:usize,y:usize,w:usize,h:usize)->Self {
        Self { x0:x,y0:y,x1:x.saturating_add(w),y1:y.saturating_add(h) }
    }
    fn intersect(self,b:Self)->Self {
        Self {x0:self.x0.max(b.x0),y0:self.y0.max(b.y0),x1:self.x1.min(b.x1),y1:self.y1.min(b.y1)}
    }
    pub(crate) fn union(self,b:Self)->Self {
        Self {x0:self.x0.min(b.x0),y0:self.y0.min(b.y0),x1:self.x1.max(b.x1),y1:self.y1.max(b.y1)}
    }
    pub(crate) fn area(self)->usize { self.x1.saturating_sub(self.x0)*self.y1.saturating_sub(self.y0) }
    pub(crate) fn contains(self,x:usize,y:usize)->bool { x>=self.x0 && x<self.x1 && y>=self.y0 && y<self.y1 }
}
#[derive(Clone, Copy)]
pub struct Frame { base: usize, width: usize, height: usize, stride: usize, format: u32, clip: Region }
impl Frame {
    pub fn new(base: usize, size: usize, width: usize, height: usize, stride: usize, format: u32) -> Option<Self> {
        if base == 0 || base % 4 != 0 || width == 0 || height == 0 || stride < width || format > 1 { return None; }
        let needed = stride.checked_mul(height)?.checked_mul(4)?;
        if needed > size || base.checked_add(needed).is_none() { return None; }
        Some(Self { base, width, height, stride, format, clip:Region::new(0,0,width,height) })
    }
    pub(crate) fn clipped(self,region:Region)->Self { Self { clip:self.clip.intersect(region), ..self } }
    pub(crate) fn rect(self, x: usize, y: usize, w: usize, h: usize, rgb: u32) {
        let r=self.clip.intersect(Region::new(x,y,w,h));
        if r.x0>=r.x1 || r.y0>=r.y1 { return; }
        let color = if self.format == 1 { rgb } else { ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff) };
        for yy in r.y0..r.y1 {
            let row=unsafe { (self.base as *mut u32).add(yy*self.stride) };
            for xx in r.x0..r.x1 { unsafe { ptr::write_volatile(row.add(xx),color); } }
        }
    }
    pub(crate) fn text(self, mut x: usize, y: usize, s: &[u8], scale: usize, color: u32) {
        for &ch in s {
            for (row, bits) in glyph(ch).iter().enumerate() {
                for col in 0..5 { if *bits & (1 << (4-col)) != 0 { self.rect(x+col*scale,y+row*scale,scale,scale,color); } }
            }
            x += 6 * scale;
        }
    }
    pub(crate) fn rgb_at(self, x: usize, y: usize) -> Option<u32> {
        if x >= self.width || y >= self.height { return None; }
        let raw = unsafe { ptr::read_volatile((self.base as *const u32).add(y*self.stride+x)) } & 0x00ff_ffff;
        Some(if self.format == 1 { raw } else { ((raw & 0xff) << 16) | (raw & 0xff00) | ((raw >> 16) & 0xff) })
    }
    pub fn terminal_geometry(self) -> (usize, usize, usize) {
        let scale = if self.width >= 800 && self.height >= 480 { 2 } else { 1 };
        let cols = (self.width.saturating_sub(24) / (6 * scale)).min(80);
        let rows = (self.height.saturating_sub(64) / (9 * scale)).min(32);
        (cols, rows, scale)
    }
    pub fn terminal_clear(self) {
        self.rect(0, 0, self.width, self.height, terminal_bg());
        self.rect(0, 0, self.width, 4, terminal_accent());
        self.text(12, 14, b"ZEROOS 0.30.7 / TERMINAL", 2, terminal_accent());
        self.rect(12, 38, self.width.saturating_sub(24), 1, 0x304052);
    }
    pub fn terminal_cell(self, row: usize, col: usize, ch: u8) {
        let (cols, rows, scale) = self.terminal_geometry();
        if row >= rows || col >= cols { return; }
        let x = 12 + col * 6 * scale;
        let y = 48 + row * 9 * scale;
        self.rect(x, y, 6 * scale, 9 * scale, terminal_bg());
        self.text(x, y, &[ch.to_ascii_uppercase()], scale, terminal_fg());
    }
    pub fn terminal_row(self, row: usize, line: &[u8]) {
        let (cols, rows, scale) = self.terminal_geometry();
        if row >= rows { return; }
        let y = 48 + row * 9 * scale;
        self.rect(12, y, cols * 6 * scale, 9 * scale, terminal_bg());
        // The small boot font is uppercase; input remains case-insensitive.
        for (i, &ch) in line.iter().take(cols).enumerate() {
            self.text(12 + i * 6 * scale, y, &[ch.to_ascii_uppercase()], scale, terminal_fg());
        }
    }
    pub fn dimensions(self) -> (usize, usize) { (self.width, self.height) }
    // XOR a compact arrow. Toggling twice restores the exact underlying pixels.
    pub fn toggle_cursor(self, x: usize, y: usize) {
        for dy in 0..16usize {
            for dx in 0..10usize {
                if !(dx == 0 || (dy < 10 && dx == dy) || (dy == 9 && dx < 9)
                    || (dy >= 9 && dx >= 3 && dx <= 5 && dx == 3 + (dy-9)/3)) { continue; }
                let xx = x.saturating_add(dx); let yy = y.saturating_add(dy);
                if !self.clip.contains(xx,yy) { continue; }
                unsafe {
                    let ptr = (self.base as *mut u32).add(yy*self.stride+xx);
                    ptr::write_volatile(ptr, ptr::read_volatile(ptr) ^ 0x00ff_ffff);
                }
            }
        }
    }
    #[allow(dead_code)]
    pub fn boot_screen(self, mib: u64) {
        let w = self.width; let h = self.height;
        self.rect(0,0,w,h,0x0b111c);
        self.rect(0,0,w,5,0x65efbd);
        let margin = if w >= 640 { 40 } else { 12 };
        self.text(margin,32,b"ZEROOS",if w >= 640 { 6 } else { 3 },0xf0f6ff);
        self.text(margin,90,b"KERNEL 0.30.7",2,0x8195af);
        self.rect(margin,130,w.saturating_sub(margin*2),1,0x304052);
        self.text(margin,155,b"UEFI EXIT OK",2,0x65efbd);
        self.text(margin,185,b"KERNEL READY",2,0x65efbd);
        self.text(margin,215,b"FREE MIB:",2,0x8195af);
        let mut digits = [0u8;20]; let mut i = 20; let mut n = mib;
        loop { i -= 1; digits[i] = b'0'+(n%10) as u8; n/=10; if n==0 {break;} }
        self.text(margin+120,215,&digits[i..],2,0xf0f6ff);
        self.text(margin,h.saturating_sub(35),b"EARLY BOOT / CPU HALTED",1,0x8195af);
    }
}
pub(crate) fn glyph(ch: u8) -> [u8;7] {
    match ch {
        b'A'=>[14,17,17,31,17,17,17], b'B'=>[30,17,17,30,17,17,30],
        b'C'=>[14,17,16,16,16,17,14], b'D'=>[30,17,17,17,17,17,30],
        b'E'=>[31,16,16,30,16,16,31], b'F'=>[31,16,16,30,16,16,16],
        b'G'=>[14,17,16,23,17,17,14], b'H'=>[17,17,17,31,17,17,17],
        b'I'=>[14,4,4,4,4,4,14], b'J'=>[7,2,2,2,18,18,12],
        b'K'=>[17,18,20,24,20,18,17], b'L'=>[16,16,16,16,16,16,31],
        b'M'=>[17,27,21,21,17,17,17], b'N'=>[17,25,21,19,17,17,17],
        b'O'=>[14,17,17,17,17,17,14], b'P'=>[30,17,17,30,16,16,16],
        b'Q'=>[14,17,17,17,21,18,13], b'R'=>[30,17,17,30,20,18,17],
        b'S'=>[15,16,16,14,1,1,30], b'T'=>[31,4,4,4,4,4,4],
        b'U'=>[17,17,17,17,17,17,14], b'V'=>[17,17,17,17,17,10,4],
        b'W'=>[17,17,17,21,21,21,10], b'X'=>[17,17,10,4,10,17,17],
        b'Y'=>[17,17,10,4,4,4,4], b'Z'=>[31,1,2,4,8,16,31],
        b'0'=>[14,17,19,21,25,17,14], b'1'=>[4,12,4,4,4,4,14],
        b'2'=>[14,17,1,2,4,8,31], b'3'=>[30,1,1,14,1,1,30],
        b'4'=>[2,6,10,18,31,2,2], b'5'=>[31,16,16,30,1,1,30],
        b'6'=>[14,16,16,30,17,17,14], b'7'=>[31,1,2,4,8,8,8],
        b'8'=>[14,17,17,14,17,17,14], b'9'=>[14,17,17,15,1,1,14],
        b'>'=>[16,8,4,2,4,8,16], b'-'=>[0,0,0,31,0,0,0], b'!'=>[4,4,4,4,4,0,4], b'?'=>[14,17,1,2,4,0,4], b'='=>[0,0,31,0,31,0,0], b'.'=>[0,0,0,0,0,0,4], b':'=>[0,4,4,0,4,4,0], b'/'=>[1,1,2,4,8,16,16],
        b'a'=>[0,0,14,1,15,17,15], b'b'=>[16,16,30,17,17,17,30],
        b'c'=>[0,0,14,16,16,16,14], b'd'=>[1,1,15,17,17,17,15],
        b'e'=>[0,0,14,17,31,16,14], b'f'=>[6,9,8,28,8,8,8],
        b'g'=>[0,0,15,17,15,1,14], b'h'=>[16,16,30,17,17,17,17],
        b'i'=>[4,0,12,4,4,4,14], b'j'=>[2,0,6,2,2,18,12],
        b'k'=>[16,16,18,20,24,20,18], b'l'=>[12,4,4,4,4,4,14],
        b'm'=>[0,0,26,21,21,21,21], b'n'=>[0,0,30,17,17,17,17],
        b'o'=>[0,0,14,17,17,17,14], b'p'=>[0,0,30,17,30,16,16],
        b'q'=>[0,0,15,17,15,1,1], b'r'=>[0,0,22,25,16,16,16],
        b's'=>[0,0,15,16,14,1,30], b't'=>[8,8,28,8,8,9,6],
        b'u'=>[0,0,17,17,17,19,13], b'v'=>[0,0,17,17,17,10,4],
        b'w'=>[0,0,17,17,21,21,10], b'x'=>[0,0,17,10,4,10,17],
        b'y'=>[0,0,17,17,15,1,14], b'z'=>[0,0,31,2,4,8,31],
        b','=>[0,0,0,0,0,4,8], b';'=>[0,4,4,0,4,4,8], b'+' =>[0,4,4,31,4,4,0],
        b'_' =>[0,0,0,0,0,0,31], b'('=>[2,4,8,8,8,4,2], b')'=>[8,4,2,2,2,4,8],
        b'<' =>[1,2,4,8,4,2,1], b'['=>[14,8,8,8,8,8,14], b']'=>[14,2,2,2,2,2,14],
        b'@'=>[14,17,23,21,23,16,14], b'#'=>[10,31,10,10,31,10,0], b'$'=>[4,15,20,14,5,30,4],
        b'%'=>[17,2,4,8,16,17,0], b'&'=>[12,18,20,8,21,18,13], b'*'=>[0,21,14,31,14,21,0],
        b'^'=>[4,10,17,0,0,0,0], b'`'=>[8,4,0,0,0,0,0], b'~'=>[0,0,9,22,0,0,0],
        b'|' =>[4,4,4,4,4,4,4], b'{' =>[2,4,4,8,4,4,2], b'}'=>[8,4,4,2,4,4,8],
        b'\\'=>[16,8,4,2,1,0,0], b'\''=>[4,4,8,0,0,0,0], b'"'=>[10,10,0,0,0,0,0],
        _=>[0;7],
    }
}

// Real renderer self-test on RAM, including row padding and both GOP formats.
pub(crate) fn compositor_self_test()->bool {
    const GUARD:u32=0x5a5a5a5a;
    for format in 0..=1 {
        let mut pixels=[GUARD; 8*6+2];
        let Some(f)=Frame::new(unsafe {pixels.as_mut_ptr().add(1)} as usize,8*6*4,6,6,8,format) else {return false;};
        let c=f.clipped(Region::new(1,1,4,4)).clipped(Region::new(2,0,9,3));
        c.rect(0,0,usize::MAX,usize::MAX,0x123456);
        c.rect(usize::MAX,0,10,10,0xffffff);
        c.rect(0,0,0,0,0xffffff);
        let raw=if format==1 {0x123456} else {0x563412};
        for y in 0..6 { for x in 0..8 {
            let expected=if (2..5).contains(&x) && (1..3).contains(&y) {raw} else {GUARD};
            if pixels[1+y*8+x]!=expected {return false;}
        }}
        if pixels[0]!=GUARD || pixels[49]!=GUARD || f.rgb_at(2,1)!=Some(0x123456) {return false;}
        let before=pixels;
        c.toggle_cursor(2,1); c.toggle_cursor(2,1);
        if pixels!=before {return false;}
    }
    crate::serial::line("COMPOSITOR_CLIP_SELF_TEST_OK"); true
}
