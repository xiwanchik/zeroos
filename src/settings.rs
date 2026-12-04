//! BSP settings panel; strict versioned 64-byte config on the disposable fixture.
use crate::{screen::{self,Frame,Region},mouse::{Pointer,Packet},serial,nvme::Runtime};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Settings { pub light:bool, pub speed:u8 }
impl Settings {
    pub const fn defaults()->Self {Self{light:false,speed:1}}
    pub fn sector(self)->[u8;512]{
        let mut out=[0u8;512];out[..64].fill(b' ');
        let text:&[u8]=match (self.light,self.speed){(false,1)=>b"ZEROSET1 DARK 1",(false,2)=>b"ZEROSET1 DARK 2",(true,1)=>b"ZEROSET1 LIGHT 1",_=>b"ZEROSET1 LIGHT 2"};
        out[..text.len()].copy_from_slice(text);out
    }
    pub fn decode(data:&[u8])->Option<Self>{
        if data.len()!=64{return None;}
        for light in [false,true] {for speed in [1,2] {let s=Self{light,speed};if data==&s.sector()[..64]{return Some(s);}}} None
    }
    pub fn apply(self){screen::set_terminal_light(self.light);}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Action{Theme,Speed,Save,Reset,Load,None}
#[derive(Clone,Copy)]
pub struct Layout{x:usize,y:usize}
impl Layout{
    pub fn new(w:usize,h:usize)->Option<Self>{if w<640||h<480{return None;}Some(Self{x:w/2-200,y:h/2-128})}
    fn row(self,i:usize)->Region{Region::new(self.x,self.y+i*52,400,44)}
    pub fn hit(self,x:usize,y:usize)->Action{
        [Action::Theme,Action::Speed,Action::Save,Action::Reset,Action::Load].iter().enumerate().find(|(i,_)|self.row(*i).contains(x,y)).map(|(_,a)|*a).unwrap_or(Action::None)
    }
    pub fn draw(self,f:Frame,s:Settings,status:&[u8])->bool{
        let(w,h)=f.dimensions();let(bg,bar,tile,fg,accent)=if s.light{(0xe7edf5,0xc9d8e6,0xd3e0ea,0x162638,0x176456)}else{(0x101c2c,0x192a40,0x27445a,0xe4edf7,0x65efbd)};
        f.rect(0,0,w,h,bg);f.rect(0,0,w,48,bar);f.text(16,14,b"ZEROOS / SETTINGS",3,accent);
        let theme:&[u8]=if s.light{b"1 THEME: LIGHT"}else{b"1 THEME: DARK"};
        let speed:&[u8]=if s.speed==2{b"2 POINTER: 2X"}else{b"2 POINTER: 1X"};
        for (i,label) in [theme,speed,b"S SAVE CONFIG",b"R RESET DEFAULTS",b"L LOAD CONFIG"].iter().enumerate(){let r=self.row(i);f.rect(r.x0,r.y0,400,44,tile);f.rect(r.x0,r.y0,4,44,accent);f.text(r.x0+16,r.y0+14,label,2,fg);}
        f.text(self.x,self.y+264,status,1,accent);f.rect(0,h-40,w,40,bar);f.text(16,h-25,b"ESC - TERMINAL / CLICK OR USE SHORTCUTS",1,fg);
        f.rgb_at(0,0)==Some(bar)&&f.rgb_at(0,50)==Some(bg)&&f.rgb_at(self.x+8,self.y+8)==Some(tile)
    }
}
pub fn input(s:&mut Settings,action:Action,storage:&mut Runtime)->&'static [u8]{
    match action{
        Action::Theme=>{s.light=!s.light;s.apply();if s.light{serial::line("SETTINGS_THEME_LIGHT_OK");}else{serial::line("SETTINGS_THEME_DARK_OK");}b"THEME APPLIED"},
        Action::Speed=>{s.speed=if s.speed==1{2}else{1};if s.speed==2{serial::line("SETTINGS_SPEED_2X_OK");}else{serial::line("SETTINGS_SPEED_1X_OK");}b"POINTER SPEED APPLIED"},
        Action::Save=>if storage.save_settings(*s).is_ok(){serial::line("SETTINGS_SAVE_OK");b"SAVED IN VM SNAPSHOT"}else{serial::line("SETTINGS_OPERATION_FAILED");b"SAVE FAILED"},
        Action::Reset=>{*s=Settings::defaults();s.apply();serial::line("SETTINGS_RESET_OK");b"DEFAULTS APPLIED - NOT SAVED"},
        Action::Load=>match storage.load_settings(){Ok(value)=>{*s=value;s.apply();serial::line(if s.light&&s.speed==2{"SETTINGS_LOAD_LIGHT_2X_OK"}else{"SETTINGS_LOAD_OK"});b"CONFIG LOADED"},Err(_)=>{serial::line("SETTINGS_OPERATION_FAILED");b"LOAD FAILED"}},
        Action::None=>b"READY",
    }
}
pub fn self_test()->bool{
    for light in [false,true]{for speed in [1,2]{let s=Settings{light,speed};let mut raw=s.sector();if Settings::decode(&raw[..64])!=Some(s){return false;}raw[63]=0;if Settings::decode(&raw[..64]).is_some(){return false;}}}
    if Settings::decode(b"ZEROSET1 DARK 1").is_some(){return false;}
    serial::line("SETTINGS_CODEC_SELF_TEST_OK");
    let mut p=Pointer::new(100,80);p.apply_scaled(Packet{dx:10,dy:-5,buttons:1},2);if(p.x,p.y,p.buttons)!=(70,50,1){return false;}
    p.apply_scaled(Packet{dx:-256,dy:255,buttons:0},2);if(p.x,p.y,p.buttons)!=(0,0,0){return false;}
    let Some(l)=Layout::new(640,480)else{return false;};if l.hit(320,130)!=Action::Theme||l.hit(320,184)!=Action::Speed||l.hit(320,236)!=Action::Save||l.hit(320,288)!=Action::Reset||l.hit(320,340)!=Action::Load||l.hit(320,157)!=Action::None{return false;}
    serial::line("SETTINGS_LAYOUT_SPEED_SELF_TEST_OK");true
}
