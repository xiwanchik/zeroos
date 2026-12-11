//! Independent-client compositor and bounded local application launcher.
use crate::{allocator::Frames,screen::{Frame,Region},user::{TaskTable,surface::{COLS,ROWS,TEXT_COLS,TEXT_ROWS,text_digest}},serial};
const BG:u32=0x202628;const PANEL:u32=0x252c30;const ACTIVE:u32=0xc5ebd7;const CARD:u32=0x354340;const TEXT:u32=0xd3e5de;
const W:usize=192;const H:usize=168;const TITLE:usize=24;const BAR:usize=50;
const N:usize=5;const NOTE:usize=3;const FILES:usize=4;
const APPS:[&[u8];N]=[b"CLIENT A",b"CLIENT B",b"CLIENT C",b"NOTEPAD",b"FILES"];
const MENU:[&[u8];7]=[b"CLIENT A",b"CLIENT B",b"CLIENT C",b"NOTEPAD",b"FILES",b"RESIZE",b"MINIMIZE"];
#[derive(Clone,Copy)]
struct Window{pid:u64,x:usize,y:usize,w:usize,h:usize,minimized:bool,revision:u64,input_tsc:Option<u64>}
impl Window{
    fn region(self)->Region{Region::new(self.x,self.y,self.w,self.h)}
    fn body(self)->Region{Region::new(self.x,self.y+TITLE,self.w,self.h-TITLE)}
    fn clamp(&mut self,w:usize,h:usize){self.w=self.w.clamp(W,w);self.h=self.h.clamp(H,h-BAR-56);self.x=self.x.min(w-self.w);self.y=self.y.clamp(56,h-BAR-self.h);}
}
#[derive(Clone,Copy)]
struct Menu{query:[u8;16],len:usize}
impl Menu{
    fn new()->Self{Self{query:[0;16],len:0}}
    fn matches(self,i:usize)->bool{MENU[i].starts_with(&self.query[..self.len])}
    fn first(self)->Option<usize>{let mut matches=(0..MENU.len()).filter(|&i|self.matches(i));let first=matches.next()?;if matches.next().is_none(){Some(first)}else{None}}
}
#[derive(Clone,Copy)]
enum Drag{Move(usize,usize,usize),Resize(usize)}
impl Drag{fn slot(self)->usize{match self{Self::Move(i,_,_)|Self::Resize(i)=>i}}}
pub(crate) struct Session{w:usize,h:usize,windows:[Option<Window>;N],order:[usize;N],drag:Option<Drag>,baseline:u64,ready:bool,menu:Option<Menu>,confirm:bool,data_mode:bool,cut_mode:bool,files_mode:bool,files_cut:bool}
impl Session {
    pub(crate) fn start(f:Frame,tasks:&mut TaskTable,frames:&mut Frames,data_mode:bool,cut_mode:bool,files_mode:bool,files_cut:bool)->Option<Self>{
        let(w,h)=f.dimensions();if w<640||h<480||tasks.list().next().is_some(){return None;}
        if data_mode && files_mode && !tasks.set_home_capacity(true){return None;}
        let mut session=Self{w,h,windows:[None;N],order:[0,1,2,3,4],drag:None,baseline:frames.remaining(),ready:false,menu:None,confirm:false,data_mode,cut_mode,files_mode,files_cut};
        for i in 0..3{
            let Some(pid)=tasks.spawn_alpha_client(frames,i) else{session.stop(tasks,frames);return None;};
            session.windows[i]=Some(session.window(i,pid));
            serial::write("ZEROOS_P6_ALPHA_CLIENT SLOT=");serial::number(i as u64);serial::write(" PID=");serial::number(pid);serial::line("");
        }
        session.draw(f,tasks);serial::line("ZEROOS_P6_ALPHA_SESSION_OPEN");if data_mode{serial::line("ZEROOS_P6_DOCUMENT_MODE");}if cut_mode{serial::line("ZEROOS_P6_DOCUMENT_CUT_MODE");}if files_mode{serial::line("ZEROOS_P6_FILES_DATA_MODE");}if files_cut{serial::line("ZEROOS_P6_FILES_CUT_MODE");}if data_mode && files_mode{serial::line("ZEROOS_P6_HOME_MODE");}Some(session)
    }
    fn window(&self,i:usize,pid:u64)->Window{
        let mut a=Window{pid,x:if i>=NOTE{(self.w-W)/2}else{24+i*(self.w-48-W)/2},y:80+i*24,w:W,h:H,minimized:false,revision:0,input_tsc:None};a.clamp(self.w,self.h);a
    }
    fn focused(&self)->Option<usize>{self.order.iter().rev().copied().find(|&i|self.windows[i].is_some_and(|a|!a.minimized))}
    fn raise(&mut self,id:usize){let mut order=[0;N];let mut k=0;for i in self.order{if i!=id{order[k]=i;k+=1;}}order[N-1]=id;self.order=order;}
    fn menu_region(&self)->Region{let h=(self.h-BAR-12-56).min(410);Region::new(24,self.h-BAR-12-h,400,h)}
    fn menu_item(&self,i:usize)->Region{let r=self.menu_region();Region::new(r.x0+80+(i%2)*154,r.y0+66+(i/2)*50,144,44)}
    fn draw(&self,f:Frame,tasks:&TaskTable){
        f.rect(0,0,self.w,self.h,BG);
        // Bounded integer ribbon wallpaper in the approved graphite/mint family.
        // Large flat bands avoid per-pixel gradients on the CPU GOP path.
        for y in (0..self.h-BAR).step_by(4){let t=y*1024/(self.h-BAR);let x=self.w*(640usize.saturating_sub(t*t/1536))/1024;let x2=self.w*(980usize.saturating_sub(t*t/1024))/1024;
            f.rect(x,y,self.w-x,4,0x293535);f.rect(x2,y,self.w-x2,4,0x40514e);}
        f.text(20,18,if self.files_mode && self.data_mode{b"ZEROOS / DESKTOP HOME"}else if self.files_mode{b"ZEROOS / DESKTOP FILES"}else if self.data_mode{b"ZEROOS / DESKTOP DATA"}else{b"ZEROOS / DESKTOP ALPHA"},2,ACTIVE);
        f.text(20,44,b"TAB APPS / ESC BACK / DRAG TITLE OR CORNER",1,TEXT);
        for &i in &self.order{
            let Some(a)=self.windows[i] else{continue;};if a.minimized{continue;}
            let active=self.focused()==Some(i);
            f.rect(a.x,a.y,a.w,a.h,CARD);f.rect(a.x,a.y,a.w,TITLE,if active{ACTIVE}else{PANEL});
            let ink=if active{BG}else{TEXT};f.text(a.x+8,a.y+8,APPS[i],1,ink);f.text(a.x+a.w-42,a.y+8,b"-",1,ink);f.text(a.x+a.w-16,a.y+8,b"X",1,ink);
            if let Some(s)=tasks.gui_surface(a.pid){
                let clip=f.clipped(a.body());
                if let Some(cells)=s.text(){
                    let (cw,ch)=(a.w/TEXT_COLS,(a.h-TITLE)/TEXT_ROWS);let scale=(cw/6).min(ch/8).max(1);
                    clip.rect(a.x,a.y+TITLE,a.w,a.h-TITLE,BG);
                    for (j,&b) in cells.iter().enumerate(){clip.text(a.x+(j%TEXT_COLS)*cw,a.y+TITLE+(j/TEXT_COLS)*ch,&[b],scale,TEXT);}
                }else{
                    // Proportional edges cover every pixel even after resizing.
                    for (j,&color) in s.pixels().iter().enumerate(){let(col,row)=(j%COLS,j/COLS);let(x0,x1)=(col*a.w/COLS,(col+1)*a.w/COLS);let(y0,y1)=(row*(a.h-TITLE)/ROWS,(row+1)*(a.h-TITLE)/ROWS);clip.rect(a.x+x0,a.y+TITLE+y0,x1-x0,y1-y0,color);}
                }
            }
            // Corner control sits inside the window; never draw beyond it.
            f.rect(a.x+a.w-6,a.y+a.h-6,6,6,ACTIVE);
        }
        f.rect(0,self.h-BAR,self.w,BAR,PANEL);f.text(16,self.h-31,b"ZEROOS",2,ACTIVE);
        for i in 0..N{let x=120+i*102;let color=if self.focused()==Some(i){ACTIVE}else{CARD};f.rect(x,self.h-43,94,34,color);
            f.text(x+7,self.h-30,APPS[i],1,if self.focused()==Some(i){BG}else{TEXT});
            if self.windows[i].is_none(){f.text(x+7,self.h-18,b"CLOSED",1,TEXT);}else if self.windows[i].is_some_and(|a|a.minimized){f.text(x+7,self.h-18,b"MIN",1,TEXT);}
        }
        if let Some(m)=self.menu{
            let r=self.menu_region();f.rect(r.x0,r.y0,400,r.y1-r.y0,PANEL);f.text(r.x0+18,r.y0+16,b"ZEROOS",2,ACTIVE);
            f.rect(r.x0+12,r.y0+66,56,190,BG);f.text(r.x0+20,r.y0+80,b"APPS",1,ACTIVE);f.text(r.x0+20,r.y0+106,b"LOCAL",1,TEXT);
            f.rect(r.x0+80,r.y1-52,298,30,BG);f.text(r.x0+88,r.y1-42,b"SEARCH:",1,TEXT);f.text(r.x0+140,r.y1-42,&m.query[..m.len],1,ACTIVE);
            for i in 0..MENU.len(){let a=self.menu_item(i);f.rect(a.x0,a.y0,144,44,if m.matches(i){CARD}else{BG});f.text(a.x0+8,a.y0+12,MENU[i],1,if m.matches(i){ACTIVE}else{0x94aaa2});}
            f.text(r.x0+80,r.y1-15,b"ENTER: MATCH / ESC: CLOSE",1,TEXT);
        }
        if self.confirm{let (x,y)=((self.w-300)/2,(self.h-100)/2);f.rect(x,y,300,100,PANEL);f.text(x+12,y+16,b"DISCARD UNSAVED NOTES?",2,ACTIVE);f.rect(x+8,y+40,138,48,CARD);f.rect(x+150,y+40,142,48,CARD);f.text(x+18,y+58,b"Y: DISCARD",1,TEXT);f.text(x+160,y+58,b"N / ESC: KEEP",1,TEXT);}
    }
    pub(crate) fn needs_poll(&self,tasks:&TaskTable)->bool{
        self.windows.iter().flatten().any(|a|tasks.console_finished(a.pid).is_some() || tasks.gui_surface(a.pid).is_some_and(|s|s.revision()!=a.revision))
    }
    fn text_visible(&self,f:Frame,a:Window,cells:&[u8;TEXT_COLS*TEXT_ROWS])->bool{
        let (cw,ch)=(a.w/TEXT_COLS,(a.h-TITLE)/TEXT_ROWS);let scale=(cw/6).min(ch/8).max(1);
        // Independent GOP readback of every glyph pixel, including blank cells.
        for (i,&b) in cells.iter().enumerate(){let glyph=crate::screen::glyph(b);for (row,&bits) in glyph.iter().enumerate(){for col in 0..5{
            let rgb=if bits&(1<<(4-col))!=0{TEXT}else{BG};let x=a.x+(i%TEXT_COLS)*cw+col*scale;let y=a.y+TITLE+(i/TEXT_COLS)*ch+row*scale;
            if f.rgb_at(x,y)!=Some(rgb){return false;}
        }}}
        true
    }
    pub(crate) fn poll(&mut self,f:Frame,tasks:&mut TaskTable,frames:&mut Frames)->bool{
        let mut damage:Option<Region>=None;let mut removed=false;let mut changed=[false;N];
        for i in 0..N{
            let Some(mut a)=self.windows[i] else{continue;};
            if let Some((state,_))=tasks.console_finished(a.pid){
                if tasks.reap_for(frames,Some(a.pid))!=1{crate::halt();}
                self.windows[i]=None;if self.drag.is_some_and(|d|d.slot()==i){self.drag=None;}removed=true;
                if i==NOTE{self.confirm=false;serial::write("ZEROOS_P6_DESKTOP_NOTE_END PID=");serial::number(a.pid);serial::write(" STATE=");serial::line(state);}
                else if i==FILES{serial::write("ZEROOS_P6_FILES_END PID=");serial::number(a.pid);serial::write(" STATE=");serial::line(state);}
                else{serial::write("ZEROOS_P6_ALPHA_CLIENT_END SLOT=");serial::number(i as u64);serial::write(" STATE=");serial::line(state);}
            }else if let Some(s)=tasks.gui_surface(a.pid){
                if s.revision()!=a.revision{a.revision=s.revision();self.windows[i]=Some(a);changed[i]=true;
                    if !a.minimized{let r=a.body();damage=Some(damage.map_or(r,|d|d.union(r)));}}
            }
        }
        if removed{self.draw(f,tasks);}else if let Some(r)=damage{self.draw(f.clipped(r),tasks);}
        for i in 0..N{if !changed[i]{continue;}let mut a=self.windows[i].unwrap();let(x,y)=(a.x+1,a.y+TITLE+1);
            let exposed=self.menu.is_none()&&!self.confirm&&!a.minimized && self.order.iter().skip_while(|&&id|id!=i).skip(1)
                .all(|&id|!self.windows[id].is_some_and(|w|!w.minimized&&w.region().contains(x,y)));
            if exposed{
                let s=tasks.gui_surface(a.pid).unwrap();
                if let Some(cells)=s.text(){
                    if self.focused()==Some(i){if !self.text_visible(f,a,cells){serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}
                        serial::write(if i==FILES{"ZEROOS_P6_FILES_VISIBLE PID="}else{"ZEROOS_P6_DESKTOP_NOTE_VISIBLE PID="});serial::number(a.pid);serial::write(" REV=");serial::number(a.revision);serial::write(" DIGEST=");serial::number(text_digest(cells));serial::line("");}
                }else{
                    let rgb=s.pixels()[0];if f.rgb_at(x,y)!=Some(rgb){serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}
                    serial::write("ZEROOS_P6_ALPHA_PRESENT SLOT=");serial::number(i as u64);serial::write(" REV=");serial::number(a.revision);serial::write(" RGB=");serial::number(rgb as u64);serial::line("");
                    if let Some(start)=a.input_tsc{let elapsed=unsafe{crate::timer::tsc()}.saturating_sub(start);serial::write("ZEROOS_P6_ALPHA_INPUT_VISIBLE SLOT=");serial::number(i as u64);serial::write(" US=");serial::number(crate::timer::ticks_us(elapsed,unsafe{crate::timer::calibrated_tsc_rate()}));serial::line("");}
                }
            }
            a.input_tsc=None;self.windows[i]=Some(a);
        }
        if !self.ready && self.windows[..3].iter().all(|w|w.is_some_and(|a|a.revision>0)){
            let ok=self.windows[..3].iter().flatten().all(|a|tasks.gui_surface(a.pid).is_some_and(|s|f.rgb_at(a.x+1,a.y+TITLE+1)==Some(s.pixels()[0])));
            if !ok{serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}self.ready=true;serial::line("ZEROOS_P6_ALPHA_THREE_VISIBLE");
        }
        removed||damage.is_some()
    }
    fn note_restored(&self,f:Frame,tasks:&TaskTable){
        let Some(a)=self.windows[NOTE] else{return;};if self.focused()!=Some(NOTE)||a.revision==0{return;}
        let Some(cells)=tasks.gui_surface(a.pid).and_then(|s|s.text()) else{return;};
        if !self.text_visible(f,a,cells){serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}
        serial::write("ZEROOS_P6_DESKTOP_NOTE_RESTORED PID=");serial::number(a.pid);serial::write(" REV=");serial::number(a.revision);serial::write(" DIGEST=");serial::number(text_digest(cells));serial::line("");
    }
    fn activate(&mut self,f:Frame,tasks:&mut TaskTable,frames:&mut Frames,i:usize){
        self.menu=None;
        if i<N{
            let fresh=self.windows[i].is_none();
            if fresh{let Some(pid)=(if self.files_mode && i==FILES{tasks.spawn_alpha_file_data(frames,self.files_cut,self.data_mode)}else if self.data_mode && i==NOTE{tasks.spawn_alpha_document(frames,self.cut_mode,self.files_mode)}else{tasks.spawn_alpha_client(frames,i)}) else{serial::line("DESKTOP LAUNCH REFUSED");self.draw(f,tasks);return;};self.windows[i]=Some(self.window(i,pid));}
            let a=self.windows[i].as_mut().unwrap();a.minimized=false;let pid=a.pid;self.raise(i);self.draw(f,tasks);
            if i==FILES{serial::write(if fresh{"ZEROOS_P6_FILES_LAUNCH PID="}else{"ZEROOS_P6_FILES_ACTIVATE PID="});serial::number(pid);serial::line("");}
            else{serial::write(if fresh{"ZEROOS_P6_DESKTOP_LAUNCH SLOT="}else{"ZEROOS_P6_DESKTOP_ACTIVATE SLOT="});serial::number(i as u64);serial::write(" PID=");serial::number(pid);serial::line("");}
            if i==NOTE && !fresh{self.note_restored(f,tasks);}
        }else if let Some(id)=self.focused(){
            let a=self.windows[id].as_mut().unwrap();if i==N{if a.w==W{a.w=288;a.h=216;}else{a.w=W;a.h=H;}a.clamp(self.w,self.h);
                serial::write("ZEROOS_P6_DESKTOP_RESIZE SLOT=");serial::number(id as u64);serial::write(" W=");serial::number(a.w as u64);serial::write(" H=");serial::number(a.h as u64);serial::line("");
            }else{a.minimized=true;serial::write("ZEROOS_P6_DESKTOP_MINIMIZE SLOT=");serial::number(id as u64);serial::line("");}self.draw(f,tasks);if i==N && id==NOTE{self.note_restored(f,tasks);}
        }else{self.draw(f,tasks);}
    }
    fn ask_discard(&mut self,f:Frame,tasks:&TaskTable){self.menu=None;self.confirm=true;self.drag=None;self.draw(f,tasks);serial::line("ZEROOS_P6_DESKTOP_CONFIRM_DISCARD");}
    // Returns true only for session exit; modal input never reaches a client.
    pub(crate) fn key(&mut self,f:Frame,tasks:&mut TaskTable,frames:&mut Frames,byte:u8)->bool{
        if !self.ready{return byte==27;}
        if self.confirm{match byte.to_ascii_lowercase(){b'y'=>{self.confirm=false;if let Some(a)=self.windows[NOTE]{if !tasks.cancel(a.pid){crate::halt();}}self.draw(f,tasks);},b'n'|27=>{self.confirm=false;self.draw(f,tasks);serial::line("ZEROOS_P6_DESKTOP_KEEP_NOTE");self.note_restored(f,tasks);},_=>{}}return false;}
        if let Some(mut m)=self.menu{match byte{27|9=>{self.menu=None;self.draw(f,tasks);serial::line("ZEROOS_P6_DESKTOP_MENU_CLOSED");},b'\r'|b'\n'=>{if let Some(i)=m.first(){self.activate(f,tasks,frames,i);}},8|127=>{m.len=m.len.saturating_sub(1);self.menu=Some(m);self.draw(f.clipped(self.menu_region()),tasks);},32..=126 if m.len<m.query.len()=>{m.query[m.len]=byte.to_ascii_uppercase();m.len+=1;self.menu=Some(m);self.draw(f.clipped(self.menu_region()),tasks);},_=>{}}return false;}
        if byte==9{self.menu=Some(Menu::new());self.drag=None;self.draw(f,tasks);serial::line("ZEROOS_P6_DESKTOP_MENU_OPEN");return false;}
        if byte==27{if self.windows[NOTE].is_some(){self.windows[NOTE].as_mut().unwrap().minimized=false;self.raise(NOTE);self.ask_discard(f,tasks);return false;}return true;}
        if byte>=128 && !(self.data_mode && self.focused()==Some(NOTE) && matches!(byte,0x81|0x82)){return false;}
        if self.focused().is_some_and(|i|i<NOTE)&&(b'1'..=b'3').contains(&byte){let i=(byte-b'1') as usize;if let Some(a)=self.windows[i].as_mut(){a.minimized=false;self.raise(i);self.draw(f,tasks);serial::write("ZEROOS_P6_ALPHA_FOCUS SLOT=");serial::number(i as u64);serial::line("");}return false;}
        if let Some(i)=self.focused(){if let Some(a)=self.windows[i].as_mut(){if tasks.gui_event(a.pid,1u64<<32|u64::from(byte)){a.input_tsc=Some(unsafe{crate::timer::tsc()});}else{serial::line("ALPHA INPUT QUEUE FULL");}}}false
    }
    pub(crate) fn pointer(&mut self,f:Frame,tasks:&mut TaskTable,frames:&mut Frames,x:usize,y:usize,was:bool,down:bool){
        if !self.ready{return;}
        if self.confirm{if !was&&down{let(x0,y0)=((self.w-300)/2,(self.h-100)/2);if Region::new(x0+8,y0+40,138,48).contains(x,y){let _=self.key(f,tasks,frames,b'y');}else if Region::new(x0+150,y0+40,142,48).contains(x,y){let _=self.key(f,tasks,frames,b'n');}}return;}
        if let Some(d)=self.drag{if !down{self.drag=None;return;}if let Some(a)=self.windows[d.slot()].as_mut(){match d{Drag::Move(_,dx,dy)=>{a.x=x.saturating_sub(dx);a.y=y.saturating_sub(dy);},Drag::Resize(_)=>{a.w=x.saturating_sub(a.x).saturating_add(1).clamp(W,self.w-a.x);a.h=y.saturating_sub(a.y).saturating_add(1).clamp(H,self.h-BAR-a.y);}}a.clamp(self.w,self.h);self.draw(f,tasks);}return;}
        if was||!down{return;}
        if let Some(m)=self.menu{if let Some(i)=(0..MENU.len()).find(|&i|m.matches(i)&&self.menu_item(i).contains(x,y)){self.activate(f,tasks,frames,i);}else if !self.menu_region().contains(x,y){self.menu=None;self.draw(f,tasks);serial::line("ZEROOS_P6_DESKTOP_MENU_CLOSED");}return;}
        if y>=self.h-BAR{if x<112{let _=self.key(f,tasks,frames,9);return;}for i in 0..N{if (120+i*102..214+i*102).contains(&x){self.activate(f,tasks,frames,i);return;}}return;}
        let Some(i)=self.order.iter().rev().copied().find(|&i|self.windows[i].is_some_and(|a|!a.minimized&&a.region().contains(x,y))) else{return;};
        let a=self.windows[i].unwrap();self.raise(i);
        if y<a.y+TITLE{let dx=x-a.x;if dx>=a.w-24{if i==NOTE{self.ask_discard(f,tasks);return;}let _=tasks.cancel(a.pid);}else if dx>=a.w-50{self.windows[i].as_mut().unwrap().minimized=true;}else{self.drag=Some(Drag::Move(i,dx,y-a.y));}}
        else if x>=a.x+a.w-10&&y>=a.y+a.h-10{self.drag=Some(Drag::Resize(i));}
        else if i<NOTE{let col=(x-a.x)*COLS/a.w;let row=(y-a.y-TITLE)*ROWS/(a.h-TITLE);if tasks.gui_event(a.pid,2u64<<32|(col as u64)<<16|row as u64){self.windows[i].as_mut().unwrap().input_tsc=Some(unsafe{crate::timer::tsc()});}}
        self.draw(f,tasks);
    }
    pub(crate) fn stop(&mut self,tasks:&mut TaskTable,frames:&mut Frames){
        for a in self.windows.iter_mut(){if let Some(w)=a.take(){let _=tasks.cancel(w.pid);if tasks.reap_for(frames,Some(w.pid))!=1{crate::halt();}}}
        if frames.remaining()!=self.baseline||tasks.list().next().is_some(){serial::line("ALPHA_RECLAIM_SELF_TEST_FAILED");crate::halt();}
        if self.data_mode && self.files_mode && !tasks.set_home_capacity(false){crate::halt();}
        serial::line("ZEROOS_P6_ALPHA_SESSION_CLEAN");
    }
}
