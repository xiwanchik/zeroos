//! BSP-owned fixed-capacity window manager. No client surfaces or GPU acceleration.
use crate::{screen::{Frame,Region}, serial};
const W: usize = 260;
const H: usize = 140;
const TITLE: usize = 30;
const BG: u32 = 0x101c2c;
const ACTIVE: u32 = 0x32766c;
const INACTIVE: u32 = 0x30465a;
const BODY: u32 = 0x213449;
const WHITE: u32 = 0xe4edf7;
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Open, Minimized, Closed }
#[derive(Clone, Copy, PartialEq, Eq)]
struct Window { x: usize, y: usize, state: State }
impl Window {
    fn contains(self,x:usize,y:usize)->bool {
        self.state==State::Open && x>=self.x && y>=self.y && x-self.x<W && y-self.y<H
    }
}
#[derive(Clone, Copy)]
struct Drag { id:usize, dx:usize, dy:usize, start_x:usize, start_y:usize }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Event { None, Changed, Focus, Dragged, Minimize, Restore, Close }
impl Event {
    pub fn marker(self)->Option<&'static str> {
        match self { Self::Focus=>Some("WM_LIVE_FOCUS_OK"), Self::Dragged=>Some("WM_LIVE_DRAG_OK"),
            Self::Minimize=>Some("WM_LIVE_MINIMIZE_OK"), Self::Restore=>Some("WM_LIVE_RESTORE_OK"),
            Self::Close=>Some("WM_LIVE_CLOSE_OK"), _=>None }
    }
}
#[derive(Clone, Copy)]
pub struct Manager { w:usize,h:usize, windows:[Window;2], order:[usize;2], drag:Option<Drag> }
impl Manager {
    pub fn new(w:usize,h:usize)->Option<Self> {
        if w<640 || h<480 { return None; }
        Some(Self { w,h,windows:[Window{x:w/2-140,y:h/2-20,state:State::Open},
            Window{x:w/2-60,y:h/2-90,state:State::Open}], order:[0,1],drag:None })
    }
    fn active(&self)->Option<usize> { self.order.iter().rev().copied().find(|&i| self.windows[i].state==State::Open) }
    fn raise(&mut self,id:usize) { self.order=[1-id,id]; }
    fn task(&self,id:usize)->(usize,usize) { (self.w/2-140+id*144,self.h/2+160) }
    pub fn input(&mut self,x:usize,y:usize,was_down:bool,down:bool)->Event {
        if let Some(d)=self.drag {
            if !down {
                self.drag=None;
                let a=self.windows[d.id];
                return if (a.x,a.y)!=(d.start_x,d.start_y) { Event::Dragged } else { Event::None };
            }
            let a=&mut self.windows[d.id];
            let nx=x.saturating_sub(d.dx).min(self.w-W);
            let ny=y.saturating_sub(d.dy).clamp(50,self.h-H-48);
            if (a.x,a.y)==(nx,ny) {return Event::None;}
            a.x=nx; a.y=ny; return Event::Changed;
        }
        if was_down || !down {return Event::None;}
        // Task buttons are always above windows; clicking a closed slot reopens it.
        for id in 0..2 {
            let (tx,ty)=self.task(id);
            if x>=tx && x-tx<136 && y>=ty && y-ty<34 {
                let old=self.windows[id].state;
                let focus=self.active()!=Some(id);
                self.windows[id].state=State::Open; self.raise(id);
                return if old!=State::Open { Event::Restore } else if focus { Event::Focus } else { Event::None };
            }
        }
        let Some(id)=self.order.iter().rev().copied().find(|&i|self.windows[i].contains(x,y)) else {return Event::None;};
        let a=self.windows[id]; let focus=self.active()!=Some(id); self.raise(id);
        if y-a.y<TITLE {
            let rx=x-a.x;
            if (W-28..W-4).contains(&rx) {self.windows[id].state=State::Closed;return Event::Close;}
            if (W-56..W-32).contains(&rx) {self.windows[id].state=State::Minimized;return Event::Minimize;}
            self.drag=Some(Drag{id,dx:rx,dy:y-a.y,start_x:a.x,start_y:a.y});
        }
        if focus {Event::Focus} else {Event::None}
    }
    // Include old and new window footprints, and task buttons when their visual state changes.
    pub(crate) fn damage(&self, before:&Self)->Option<Region> {
        let mut result:Option<Region>=None;
        let mut add=|r:Region| { result=Some(match result {Some(old)=>old.union(r),None=>r}); };
        for id in 0..2 {
            let old=before.windows[id]; let new=self.windows[id];
            let focus=(before.active()==Some(id))!=(self.active()==Some(id));
            if old!=new || focus {
                if old.state==State::Open {add(Region::new(old.x,old.y,W,H));}
                if new.state==State::Open {add(Region::new(new.x,new.y,W,H));}
            }
            if old.state!=new.state || focus {
                let (x,y)=self.task(id); add(Region::new(x,y,136,34));
            }
        }
        result
    }
    // Verify exposed old title corners where the scene now contains only background.
    // None means no suitable exposed probe; Some(false) is a real rendering failure.
    pub(crate) fn exposed_probe(&self,before:&Self,f:Frame,damage:Region)->Option<bool> {
        let mut checked=false;
        for id in 0..2 {
            let old=before.windows[id];
            if old.state!=State::Open || old==self.windows[id] {continue;}
            for (x,y) in [(old.x+2,old.y+2),(old.x+W-3,old.y+2)] {
                if !damage.contains(x,y) || y<48 || y>=self.h-24 || self.windows.iter().any(|a|a.contains(x,y)) {continue;}
                if (0..2).any(|j| {let (tx,ty)=self.task(j);Region::new(tx,ty,136,34).contains(x,y)}) {continue;}
                checked=true;
                if f.rgb_at(x,y)!=Some(BG) {return Some(false);}
            }
        }
        if checked {Some(true)} else {None}
    }
    pub fn draw(&self,f:Frame,free_mib:u64)->bool {
        f.rect(0,0,self.w,self.h,BG);
        f.rect(0,0,self.w,48,INACTIVE); f.text(16,14,b"ZEROOS / WINDOWS",3,WHITE);
        f.text(16,self.h-24,b"ESC - TERMINAL / DRAG TITLE / MIN / CLOSE",1,WHITE);
        for &id in &self.order {
            let a=self.windows[id]; if a.state!=State::Open {continue;}
            let color=if self.active()==Some(id) {ACTIVE} else {INACTIVE};
            f.rect(a.x,a.y,W,H,BODY); f.rect(a.x,a.y,W,TITLE,color);
            f.text(a.x+10,a.y+8,if id==0 {b"SYSTEM"} else {b"ABOUT "},2,WHITE);
            f.rect(a.x+W-56,a.y+4,24,22,0x47657a); f.text(a.x+W-50,a.y+10,b"-",2,WHITE);
            f.rect(a.x+W-28,a.y+4,24,22,0x923c49); f.text(a.x+W-22,a.y+10,b"X",2,WHITE);
            if id==0 {
                f.text(a.x+12,a.y+48,b"FREE MEMORY MIB:",1,WHITE);
                let mut n=free_mib; let mut digits=[0u8;20]; let mut i=20;
                loop {i-=1;digits[i]=b'0'+(n%10) as u8;n/=10;if n==0{break;}}
                f.text(a.x+12,a.y+68,&digits[i..],2,WHITE);
            } else { f.text(a.x+12,a.y+48,b"ZEROOS 0.30.7",2,WHITE); f.text(a.x+12,a.y+78,b"RUST / X86-64 / UEFI",1,WHITE); }
        }
        for id in 0..2 {
            let (x,y)=self.task(id); let color=if self.active()==Some(id) {ACTIVE} else {INACTIVE};
            f.rect(x,y,136,34,color);
            f.text(x+8,y+7,if id==0 {b"SYSTEM"} else {b"ABOUT "},2,WHITE);
            f.text(x+8,y+24,match self.windows[id].state {State::Open=>b"OPEN  ",State::Minimized=>b"MIN   ",State::Closed=>b"CLOSED"},1,WHITE);
        }
        if f.rgb_at(0,48)!=Some(BG) {return false;}
        if let Some(id)=self.active() {
            let a=self.windows[id];
            // Task strip may cover lower body, but never the title sample: use task pixel as well.
            let (tx,ty)=self.task(id);
            if f.rgb_at(tx,ty)!=Some(ACTIVE) {return false;}
            let covered=(0..2).any(|j|{let (x,y)=self.task(j);a.x+2>=x && a.x+2<x+136 && a.y+2>=y && a.y+2<y+34});
            if !covered && f.rgb_at(a.x+2,a.y+2)!=Some(ACTIVE) {return false;}
        }
        true
    }
}
pub fn self_test()->bool {
    let Some(mut m)=Manager::new(640,480) else {return false;};
    if Manager::new(639,480).is_some() || m.active()!=Some(1) {return false;}
    if m.input(345,345,false,true)!=Event::Focus || m.active()!=Some(0) {return false;}
    if m.input(345,345,true,false)!=Event::None {return false;}
    if m.damage(&m).is_some() {return false;}
    let before=m;
    if m.input(220,235,false,true)!=Event::None || m.input(250,255,true,true)!=Event::Changed
        || m.input(250,255,true,false)!=Event::Dragged || (m.windows[0].x,m.windows[0].y)!=(210,240) {return false;}
    if m.damage(&before)!=Some(Region::new(180,220,290,160)) {return false;}
    serial::line("COMPOSITOR_DAMAGE_SELF_TEST_OK");
    if m.input(422,255,false,true)!=Event::Minimize || m.active()!=Some(1) {return false;}
    if m.input(200,410,false,true)!=Event::Restore || m.active()!=Some(0) {return false;}
    if m.input(454,255,false,true)!=Event::Close || m.active()!=Some(1) {return false;}
    if m.input(200,410,false,true)!=Event::Restore {return false;}
    let _=m.input(250,250,false,true);
    if m.input(0,0,true,true)!=Event::Changed || (m.windows[0].x,m.windows[0].y)!=(0,50) {return false;}
    if m.input(639,479,true,true)!=Event::Changed || (m.windows[0].x,m.windows[0].y)!=(380,292) {return false;}
    if m.input(639,479,true,false)!=Event::Dragged {return false;}
    serial::line("WM_STATE_SELF_TEST_OK"); true
}
