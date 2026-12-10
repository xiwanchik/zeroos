//! First independent-client desktop composition path; legacy WM stays intact.
use crate::{allocator::Frames,screen::{Frame,Region},user::{TaskTable,surface::{COLS,ROWS}},serial};
const BG:u32=0x202628;const PANEL:u32=0x252c30;const ACTIVE:u32=0xc5ebd7;const CARD:u32=0x354340;const TEXT:u32=0xd3e5de;
const W:usize=192;const H:usize=168;const TITLE:usize=24;const BAR:usize=50;
#[derive(Clone,Copy)]
struct Window{pid:u64,x:usize,y:usize,minimized:bool,revision:u64,input_tsc:Option<u64>}
impl Window{
    fn region(self)->Region{Region::new(self.x,self.y,W,H)}
    fn body(self)->Region{Region::new(self.x,self.y+TITLE,W,H-TITLE)}
}
pub(crate) struct Session{w:usize,h:usize,windows:[Option<Window>;3],order:[usize;3],drag:Option<(usize,usize,usize)>,baseline:u64,ready:bool}
impl Session {
    pub(crate) fn start(f:Frame,tasks:&mut TaskTable,frames:&mut Frames)->Option<Self>{
        let(w,h)=f.dimensions();if w<640||h<480||tasks.list().next().is_some(){return None;}
        let mut session=Self{w,h,windows:[None;3],order:[0,1,2],drag:None,baseline:frames.remaining(),ready:false};
        for i in 0..3{
            let Some(pid)=tasks.spawn_alpha_client(frames,i) else{session.stop(tasks,frames);return None;};
            // Three independently visible windows, with bounded placement.
            session.windows[i]=Some(Window{pid,x:24+i*(w-48-W)/2,y:80+i*24,minimized:false,revision:0,input_tsc:None});
            serial::write("ZEROOS_P6_ALPHA_CLIENT SLOT=");serial::number(i as u64);serial::write(" PID=");serial::number(pid);serial::line("");
        }
        session.draw(f,tasks);serial::line("ZEROOS_P6_ALPHA_SESSION_OPEN");Some(session)
    }
    fn focused(&self)->Option<usize>{self.order.iter().rev().copied().find(|&i|self.windows[i].is_some_and(|a|!a.minimized))}
    fn raise(&mut self,id:usize){let mut order=[0;3];let mut k=0;for i in self.order{if i!=id{order[k]=i;k+=1;}}order[2]=id;self.order=order;}
    fn draw(&self,f:Frame,tasks:&TaskTable){
        f.rect(0,0,self.w,self.h,BG);f.text(20,18,b"ZEROOS / DESKTOP ALPHA",2,ACTIVE);
        f.text(20,44,b"1-3 FOCUS / X UPDATE / Q CLOSE / ESC RETURN",1,TEXT);
        for &i in &self.order{
            let Some(a)=self.windows[i] else{continue;};if a.minimized{continue;}
            let active=self.focused()==Some(i);
            f.rect(a.x,a.y,W,H,CARD);f.rect(a.x,a.y,W,TITLE,if active{ACTIVE}else{PANEL});
            let ink=if active{BG}else{TEXT};let label=[b"CLIENT A",b"CLIENT B",b"CLIENT C"][i];
            f.text(a.x+8,a.y+8,label,1,ink);f.text(a.x+W-42,a.y+8,b"-",1,ink);f.text(a.x+W-16,a.y+8,b"X",1,ink);
            if let Some(s)=tasks.gui_surface(a.pid){
                // Only paint the copied client pixels, never a user pointer.
                let clip=f.clipped(a.body());let cell_w=W/COLS;let cell_h=(H-TITLE)/ROWS;
                for (j,&color) in s.pixels().iter().enumerate(){clip.rect(a.x+(j%COLS)*cell_w,a.y+TITLE+(j/COLS)*cell_h,cell_w,cell_h,color);}
            }
        }
        f.rect(0,self.h-BAR,self.w,BAR,PANEL);f.text(16,self.h-31,b"ZEROOS",2,ACTIVE);
        for i in 0..3{let x=120+i*102;let color=if self.focused()==Some(i){ACTIVE}else{CARD};f.rect(x,self.h-43,94,34,color);
            let label=[b"CLIENT A",b"CLIENT B",b"CLIENT C"][i];f.text(x+7,self.h-30,label,1,if self.focused()==Some(i){BG}else{TEXT});
            if self.windows[i].is_none(){f.text(x+7,self.h-18,b"CLOSED",1,TEXT);}else if self.windows[i].is_some_and(|a|a.minimized){f.text(x+7,self.h-18,b"MIN",1,TEXT);}
        }
    }
    pub(crate) fn needs_poll(&self,tasks:&TaskTable)->bool{
        self.windows.iter().flatten().any(|a|tasks.console_finished(a.pid).is_some() || tasks.gui_surface(a.pid).is_some_and(|s|s.revision()!=a.revision))
    }
    pub(crate) fn poll(&mut self,f:Frame,tasks:&mut TaskTable,frames:&mut Frames)->bool{
        let mut damage:Option<Region>=None;let mut removed=false;let mut changed=[false;3];
        for i in 0..3{
            let Some(mut a)=self.windows[i] else{continue;};
            if let Some((state,_))=tasks.console_finished(a.pid){
                if tasks.reap_for(frames,Some(a.pid))!=1{crate::halt();}
                self.windows[i]=None;if self.drag.is_some_and(|d|d.0==i){self.drag=None;}removed=true;
                serial::write("ZEROOS_P6_ALPHA_CLIENT_END SLOT=");serial::number(i as u64);serial::write(" STATE=");serial::line(state);
            }else if let Some(s)=tasks.gui_surface(a.pid){
                if s.revision()!=a.revision{
                    a.revision=s.revision();self.windows[i]=Some(a);changed[i]=true;
                    if !a.minimized{let r=a.body();damage=Some(damage.map_or(r,|d|d.union(r)));}
                }
            }
        }
        if removed{self.draw(f,tasks);}else if let Some(r)=damage{self.draw(f.clipped(r),tasks);}
        for i in 0..3{if !changed[i]{continue;}let mut a=self.windows[i].unwrap();
            // Validate the first tile only when it is actually exposed. No
            // screen readback is claimed for a minimized or occluded client.
            let (x,y)=(a.x+1,a.y+TITLE+1);
            let exposed=!a.minimized && self.order.iter().skip_while(|&&id|id!=i).skip(1)
                .all(|&id|!self.windows[id].is_some_and(|w|!w.minimized&&w.region().contains(x,y)));
            if exposed{
                let rgb=tasks.gui_surface(a.pid).unwrap().pixels()[0];
                if f.rgb_at(x,y)!=Some(rgb){serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}
                serial::write("ZEROOS_P6_ALPHA_PRESENT SLOT=");serial::number(i as u64);serial::write(" REV=");serial::number(a.revision);serial::write(" RGB=");serial::number(rgb as u64);serial::line("");
                if let Some(start)=a.input_tsc{
                    let elapsed=unsafe{crate::timer::tsc()}.saturating_sub(start);
                    serial::write("ZEROOS_P6_ALPHA_INPUT_VISIBLE SLOT=");serial::number(i as u64);serial::write(" US=");serial::number(crate::timer::ticks_us(elapsed,unsafe{crate::timer::calibrated_tsc_rate()}));serial::line("");
                }
            }
            a.input_tsc=None;self.windows[i]=Some(a);
        }
        if !self.ready && self.windows.iter().all(|w|w.is_some_and(|a|a.revision>0)){
            // Check the first visible tile of each independently rendered body after composition.
            let ok=self.windows.iter().flatten().all(|a|tasks.gui_surface(a.pid).is_some_and(|s|f.rgb_at(a.x+1,a.y+TITLE+1)==Some(s.pixels()[0])));
            if !ok{serial::line("ALPHA_FRAMEBUFFER_SELF_TEST_FAILED");crate::halt();}
            self.ready=true;serial::line("ZEROOS_P6_ALPHA_THREE_VISIBLE");
        }
        removed||damage.is_some()
    }
    pub(crate) fn key(&mut self,f:Frame,tasks:&mut TaskTable,byte:u8){
        if !self.ready{return;}
        if (b'1'..=b'3').contains(&byte){let i=(byte-b'1') as usize;if let Some(a)=self.windows[i].as_mut(){a.minimized=false;self.raise(i);self.draw(f,tasks);serial::write("ZEROOS_P6_ALPHA_FOCUS SLOT=");serial::number(i as u64);serial::line("");}return;}
        if let Some(i)=self.focused(){if let Some(a)=self.windows[i].as_mut(){if tasks.gui_event(a.pid,1u64<<32|u64::from(byte)){
            // Timestamp of the latest accepted event (not hardware IRQ or p95).
            a.input_tsc=Some(unsafe{crate::timer::tsc()});
        }else{serial::line("ALPHA INPUT QUEUE FULL");}}}
    }
    pub(crate) fn pointer(&mut self,f:Frame,tasks:&mut TaskTable,x:usize,y:usize,was:bool,down:bool){
        if !self.ready{return;}
        if let Some((i,dx,dy))=self.drag{
            if !down{self.drag=None;return;}
            if let Some(a)=self.windows[i].as_mut(){a.x=x.saturating_sub(dx).min(self.w-W);a.y=y.saturating_sub(dy).clamp(56,self.h-BAR-H);self.draw(f,tasks);}return;
        }
        if was||!down{return;}
        if y>=self.h-BAR{for i in 0..3{if (120+i*102..214+i*102).contains(&x){self.key(f,tasks,b'1'+i as u8);return;}}return;}
        let Some(i)=self.order.iter().rev().copied().find(|&i|self.windows[i].is_some_and(|a|!a.minimized&&a.region().contains(x,y))) else{return;};
        let a=self.windows[i].unwrap();self.raise(i);
        if y<a.y+TITLE{
            let dx=x-a.x;if dx>=W-24{let _=tasks.cancel(a.pid);}else if dx>=W-50{self.windows[i].as_mut().unwrap().minimized=true;}else{self.drag=Some((i,dx,y-a.y));}
        }else{let col=(x-a.x)*COLS/W;let row=(y-a.y-TITLE)*ROWS/(H-TITLE);if tasks.gui_event(a.pid,2u64<<32|(col as u64)<<16|row as u64){self.windows[i].as_mut().unwrap().input_tsc=Some(unsafe{crate::timer::tsc()});}}
        self.draw(f,tasks);
    }
    pub(crate) fn stop(&mut self,tasks:&mut TaskTable,frames:&mut Frames){
        for a in self.windows.iter_mut(){if let Some(w)=a.take(){let _=tasks.cancel(w.pid);if tasks.reap_for(frames,Some(w.pid))!=1{crate::halt();}}}
        if frames.remaining()!=self.baseline||tasks.list().next().is_some(){serial::line("ALPHA_RECLAIM_SELF_TEST_FAILED");crate::halt();}
        serial::line("ZEROOS_P6_ALPHA_SESSION_CLEAN");
    }
}
