//! Read-only root catalog, captured from NVMe FAT16 before controller shutdown.
use crate::{screen::{Frame,Region},serial};
const MAX:usize=8;
const BG:u32=0x101c2c;const BAR:u32=0x192a40;const TILE:u32=0x27445a;const ACTIVE:u32=0x32766c;const WHITE:u32=0xe4edf7;const ACCENT:u32=0x65efbd;
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Status { Readable, Corrupt, TooLarge }
#[derive(Clone,Copy)]
pub struct Entry { pub name:[u8;11],pub size:u32,pub status:Status,pub preview:[u8;16],pub preview_len:usize }
impl Entry {
    pub const fn new(name:[u8;11],size:u32)->Self {Self{name,size,status:Status::TooLarge,preview:[0;16],preview_len:0}}
    pub fn display(&self)->[u8;12] {
        let mut out=[b' ';12];let mut n=0;
        for &b in &self.name[..8] {if b==b' ' {break;}out[n]=printable(b);n+=1;}
        if self.name[8]!=b' ' {out[n]=b'.';n+=1;for &b in &self.name[8..] {if b==b' ' {break;}out[n]=printable(b);n+=1;}}
        out
    }
    pub fn label(&self)->&'static [u8] {match self.status {Status::Readable if self.size==0=>b"EMPTY",Status::Readable=>b"READABLE",Status::Corrupt=>b"CORRUPT CHAIN",Status::TooLarge=>b"PREVIEW LIMIT"}}
    pub fn marker(&self)->&'static str {match self.status {Status::Readable if self.size==0=>"FILES_LIVE_EMPTY_OK",Status::Readable=>"FILES_LIVE_PREVIEW_OK",Status::Corrupt=>"FILES_LIVE_CORRUPT_OK",Status::TooLarge=>"FILES_LIVE_LIMIT_OK"}}
}
fn printable(b:u8)->u8 {if (32..=126).contains(&b){b}else{b'?'}}
pub struct Catalog { entries:[Entry;MAX],len:usize }
impl Catalog {
    pub fn new()->Self {Self{entries:[Entry::new([b' ';11],0);MAX],len:0}}
    pub fn push(&mut self,e:Entry)->bool {if self.len==MAX || self.entries[..self.len].iter().any(|old|old.name==e.name){return false;}self.entries[self.len]=e;self.len+=1;true}
    pub fn entries(&self)->&[Entry] {&self.entries[..self.len]}
    pub fn fixture_ok(&self)->bool {
        let e=self.entries();if e.len()!=6{return false;}
        e[0].name==*b"HELLO   TXT" && e[0].size==700 && e[0].status==Status::Readable && e[0].preview_len==16 && e[0].preview.iter().enumerate().all(|(i,&b)|b==((i*17+31)&255) as u8)
        && e[1].name==*b"EMPTY   TXT" && e[1].size==0 && e[1].status==Status::Readable && e[1].preview_len==0
        && e[2].name==*b"BAD     BIN" && e[2].size==512 && e[2].status==Status::Corrupt && e[2].preview_len==0
        && e[3].name==*b"DISKAPP ELF" && e[3].size==4784 && e[3].status==Status::Readable && e[3].preview_len==16 && e[3].preview[..4]==*b"\x7fELF"
        && e[4].name==*b"SAVE    TXT" && e[4].size==64 && e[4].status==Status::Readable && e[4].preview_len==16
        && e[5].name==*b"CONFIG  TXT" && e[5].size==64 && e[5].status==Status::Readable && e[5].preview_len==16
    }
}
#[derive(Clone,Copy)]
pub struct Layout { x:usize, y:usize }
impl Layout {
    pub fn new(w:usize,h:usize)->Option<Self> {if w<640||h<480{return None;}Some(Self{x:w/2-250,y:h/2-170})}
    fn row(self,i:usize)->Region {Region::new(self.x,self.y+i*24,500,24)}
    pub fn hit(self,x:usize,y:usize,count:usize)->Option<usize> {(0..count.min(MAX)).find(|&i|self.row(i).contains(x,y))}
    pub fn draw(self,f:Frame,cat:&Catalog,selected:Option<usize>)->bool {
        let(w,h)=f.dimensions();f.rect(0,0,w,h,BG);f.rect(0,0,w,48,BAR);
        f.text(16,14,b"ZEROOS / FILES",3,ACCENT);f.text(self.x,self.y-16,b"NVME FAT16 / ROOT / REFRESH VIA CONSOLE",1,WHITE);
        for (i,e) in cat.entries().iter().enumerate() {
            let r=self.row(i);let color=if selected==Some(i){ACTIVE}else{TILE};
            f.rect(r.x0,r.y0,500,23,color);f.text(r.x0+12,r.y0+5,&e.display(),2,WHITE);
            let mut digits=[0u8;10];let mut n=e.size;let mut j=10;loop{j-=1;digits[j]=b'0'+(n%10) as u8;n/=10;if n==0{break;}}
            f.text(r.x0+190,r.y0+5,&digits[j..],2,WHITE);f.text(r.x0+320,r.y0+8,e.label(),1,ACCENT);
        }
        let y=h-148;f.rect(self.x,y,500,94,BAR);
        if let Some(e)=selected.and_then(|i|cat.entries().get(i)) {
            f.text(self.x+12,y+10,&e.display(),2,WHITE);f.text(self.x+12,y+32,e.label(),1,ACCENT);
            if e.preview_len!=0 {
                let mut hex=[b' ';48];let table=b"0123456789ABCDEF";
                for (i,&b) in e.preview[..e.preview_len].iter().enumerate(){hex[i*3]=table[(b>>4) as usize];hex[i*3+1]=table[(b&15) as usize];}
                f.text(self.x+12,y+51,b"FIRST 16 BYTES (HEX)",1,WHITE);f.text(self.x+12,y+69,&hex[..e.preview_len*3],1,ACCENT);
            }else if e.status==Status::Corrupt {f.text(self.x+12,y+54,b"INVALID FAT CHAIN - NO DATA DISPLAYED",1,WHITE);}
        }else{f.text(self.x+12,y+20,b"SELECT A FILE TO PREVIEW",2,WHITE);}
        f.rect(0,h-40,w,40,BAR);f.text(16,h-25,b"ESC - TERMINAL / 1-8 - SELECT",2,WHITE);
        f.rgb_at(0,0)==Some(BAR) && cat.entries().iter().enumerate().all(|(i,_)|{let r=self.row(i);f.rgb_at(r.x0+2,r.y0+2)==Some(if selected==Some(i){ACTIVE}else{TILE})})
    }
}
pub fn self_test()->bool {
    let Some(l)=Layout::new(640,480) else{return false;};
    if Layout::new(639,480).is_some()||l.hit(320,82,4)!=Some(0)||l.hit(320,106,4)!=Some(1)||l.hit(570,82,4).is_some()||l.hit(320,166,4).is_some(){return false;}
    serial::line("FILES_LAYOUT_SELF_TEST_OK");true
}

// Compatibility adapter for the existing short-name graphical catalog.
pub fn snapshot(vfs:&mut crate::vfs::Vfs<'_>, mount:&str, catalog:&mut Catalog, buffer:&mut [u8])->bool {
    use crate::vfs::Error;
    for i in 0..=MAX {
        let info=match vfs.root_entry(mount,i) {Ok(Some(e))=>e,Ok(None)=>break,Err(_)=>return false};
        let Ok(name)=info.name() else {return false;};
        let Ok(short)=crate::fat16::short_name(name) else {return false;};
        let Ok(size)=u32::try_from(info.size) else {return false;};
        let mut entry=Entry::new(short,size);
        if size as usize>buffer.len() {entry.status=Status::TooLarge;}
        else {
            match vfs.read_root(mount,name,buffer) {
                Ok(n) if n==size as usize=>{
                    entry.status=Status::Readable;
                    entry.preview_len=n.min(entry.preview.len());
                    entry.preview[..entry.preview_len].copy_from_slice(&buffer[..entry.preview_len]);
                }
                Err(Error::Chain)|Err(Error::Format)=>entry.status=Status::Corrupt,
                _=>return false,
            }
        }
        if !catalog.push(entry) {return false;}
    }
    if !catalog.fixture_ok() {return false;}
    serial::line("FILES ROOT ENTRIES: 6");
    serial::line("FILES_CATALOG_SELF_TEST_OK");
    serial::line("FILES_PREVIEW_SELF_TEST_OK");
    true
}
