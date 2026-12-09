//! Bounded foreground console, owned exclusively by the BSP task table.
use super::*;

pub(super) struct Stdio {
    open: u8,
    input: [u8; 64], head: usize, len: usize,
    output: Option<Output>,
}
#[derive(Clone, Copy)]
pub(crate) struct Output { pub fd: u64, pub bytes: [u8; 128], pub len: usize }
impl Stdio {
    fn new() -> Self { Self { open: 7, input: [0;64], head:0, len:0, output:None } }
    fn feed(&mut self, byte:u8)->bool {
        if self.open&1==0 || self.len==self.input.len(){return false;}
        self.input[(self.head+self.len)%self.input.len()]=byte;self.len+=1;true
    }
    fn request(&mut self,space:&paging::UserSpace,ptr:u64,len:u64)->Option<i64>{
        if len!=abi::STDIO_BYTES{return Some(-22);}
        let Some(alias)=file_stack_alias(space,ptr,len) else{return Some(-14);};
        let mut raw=[0u8;32];
        for (i,b) in raw.iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
        let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
        let (op,fd,buf,count)=(word(0),word(8),word(16),word(24));
        if fd>2 || self.open&(1u8<<fd)==0{return Some(-9);}
        if op==abi::FD_CLOSE {
            if buf!=0 || count!=0{return Some(-22);}
            self.open&=!(1u8<<fd);
            if fd==0 {self.input.fill(0);self.head=0;self.len=0;}
            return Some(0);
        }
        if !matches!((op,fd),(abi::FD_READ,0)|(abi::FD_WRITE,1|2)){return Some(-9);}
        if count>128{return Some(-22);}
        if count==0{return Some(0);}
        let Some(data)=file_stack_alias(space,buf,count) else{return Some(-14);};
        // Request and data cannot overlap. No userspace pointer is retained.
        if data<alias+len && alias<data+count{return Some(-22);}
        if op==abi::FD_READ {
            if self.len==0{return None;}
            let n=self.len.min(count as usize);
            for i in 0..n {
                unsafe{write_volatile((data+i as u64) as *mut u8,self.input[self.head]);}
                self.input[self.head]=0;self.head=(self.head+1)%self.input.len();self.len-=1;
            }
            Some(n as i64)
        }else{
            if self.output.is_some(){return None;}
            let mut out=Output{fd,bytes:[0;128],len:count as usize};
            for (i,b) in out.bytes[..out.len].iter_mut().enumerate(){*b=unsafe{read_volatile((data+i as u64) as *const u8)};}
            self.output=Some(out);Some(count as i64)
        }
    }
}
impl TaskTable {
    pub(crate) fn spawn_console_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8])->Option<u64>{
        self.guard();
        if self.slots.iter().flatten().any(|t|t.stdio.is_some()){return None;}
        let pid=self.spawn_runtime_elf(frames,raw)?;
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?.stdio=Some(Stdio::new());
        Some(pid)
    }
    pub(crate) fn console_input(&mut self,pid:u64,byte:u8)->bool{
        self.guard();
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid && t.owner.is_none() && !finished(t.process.state))
            .and_then(|t|t.stdio.as_mut()).is_some_and(|s|s.feed(byte))
    }
    pub(crate) fn console_output(&mut self,pid:u64)->Option<Output>{
        self.guard();
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid && t.owner.is_none())?.stdio.as_mut()?.output.take()
    }
    pub(crate) fn console_finished(&self,pid:u64)->Option<(&'static str,Option<u64>)>{
        self.guard();
        let t=self.slots.iter().flatten().find(|t|t.process.pid==pid && t.owner.is_none())?;
        if !finished(t.process.state){return None;}
        Some((t.process.state.name(),t.exit_status))
    }
    pub(super) fn service_stdio(&mut self){
        for t in self.slots.iter_mut().flatten(){
            let Some(Block::Stdio(token))=t.blocked else{continue;};
            if token==0 || t.owner.is_some() || t.ap_runtime || t.process.state!=ProcessState::Blocked{crate::halt();}
            let Some(c)=t.context.as_mut() else{crate::halt();};
            if !c.valid(&t.process) || c.frame[14]!=0{crate::halt();}
            let Some(io)=t.stdio.as_mut() else{crate::halt();};
            let Some(result)=io.request(&t.process.space,c.frame[12],c.frame[7]) else{continue;};
            c.frame[14]=result as u64;t.blocked=None;t.process.state=ProcessState::Ready;
            t.ready_since=unsafe{crate::timer::tsc()};
        }
    }
}

// Actual CPL3 qualification using the same admission, controller and VFS as
// SHELL/EXECS. Inject only input bytes, never synthetic return values.
impl TaskTable {
    pub(super) fn stdio_self_test(&mut self,frames:&mut crate::allocator::Frames,raw:&mut[u8])->bool{
        let before=frames.remaining();let Some(allocated)=frames.audit_allocated() else{return false;};
        self.next_pid=22000;
        let Ok(n)=crate::vfs::read_boot_app("/apps/stdio-probe.elf",raw) else{return false;};
        if self.spawn_console_elf(frames,&raw[..n])!=Some(22000)
            || self.spawn_console_elf(frames,&raw[..n]).is_some()
            || self.spawn_runtime_elf(frames,&raw[..n])!=Some(22001)
            || frames.remaining()!=before-12{return false;}
        let mut supplied=false;let mut writes=0;
        for _ in 0..96{
            self.wake_blocked();
            if !supplied && self.slots[0].as_ref().is_some_and(|t|matches!(t.blocked,Some(Block::Stdio(_)))){
                // The only request that remains blocked without input is the
                // valid two-byte read; all six invalid requests return errors.
                let t=self.slots[0].as_ref().unwrap();
                let c=t.context.as_ref().unwrap();
                let Some(alias)=file_stack_alias(&t.process.space,c.frame[12],32) else{return false;};
                if unsafe{read_volatile((alias+24) as *const u64)}!=2{return false;}
                if !self.console_input(22000,b'A') || !self.console_input(22000,b'B')
                    || self.console_input(22001,b'X'){return false;}
                supplied=true;
            }
            if let Some(out)=self.console_output(22000){
                let (fd,bytes)=match writes{0=>(1,&b"AB"[..]),1=>(2,&b"AB"[..]),2=>(2,&b"A"[..]),_=>return false};
                if out.fd!=fd || &out.bytes[..out.len]!=bytes{return false;}
                writes+=1;
            }
            if self.slots.iter().flatten().all(|t|finished(t.process.state)){break;}
            if self.dispatch().is_none(){return false;}
        }
        if !supplied || writes!=3 || self.console_finished(22000)!=Some(("EXITED",Some(77)))
            || self.console_finished(22001)!=Some(("EXITED",Some(77)))
            || self.slots[0].as_ref().unwrap().stdio.as_ref().unwrap().open!=0
            || self.reap(frames)!=2 || frames.remaining()!=before{return false;}
        let Ok(n)=crate::vfs::read_boot_app("/apps/shell.elf",raw) else{return false;};
        if self.spawn_console_elf(frames,&raw[..n])!=Some(22002){return false;}
        let Ok(m)=crate::vfs::read_boot_app("/apps/fault.elf",raw) else{return false;};
        if self.spawn_elf(frames,&raw[..m])!=Some(22003){return false;}
        let mut stdout=[0u8;256];let mut stderr=[0u8;64];let(mut a,mut b)=(0usize,0usize);
        let mut fed=false;let mut fault=false;
        for _ in 0..256{
            self.wake_blocked();
            if let Some(out)=self.console_output(22002){
                let (buf,at)=if out.fd==1{(&mut stdout[..],&mut a)}else if out.fd==2{(&mut stderr[..],&mut b)}else{return false;};
                let Some(end)=(*at).checked_add(out.len) else{return false;};
                let Some(dst)=buf.get_mut(*at..end) else{return false;};
                dst.copy_from_slice(&out.bytes[..out.len]);*at=end;
            }
            if self.console_finished(22003)==Some(("FAULTED",None)){
                if self.reap_for(frames,Some(22003))!=1{return false;}fault=true;
            }
            if !fed && fault && self.slots[0].as_ref().is_some_and(|t|matches!(t.blocked,Some(Block::Stdio(_)))){
                if &stdout[..a]!=b"zsh> " || b!=0{return false;}
                for &c in b"help\r\necho ox\x08k\rno\rexit\r"{if !self.console_input(22002,c){return false;}}
                fed=true;
            }
            if self.console_finished(22002)==Some(("EXITED",Some(0))){break;}
            // No runnable tasks while the shell is waiting: feed only after
            // seeing its actual blocked state, not after a timed delay.
            if self.dispatch().is_none(){return false;}
        }
        if !fault || !fed || self.console_finished(22002)!=Some(("EXITED",Some(0)))
            || &stdout[..a]!=b"zsh> help\r\nhelp | echo TEXT | exit\r\nzsh> echo ox\x08k\r\nok\r\nzsh> no\r\nzsh> exit\r\n"
            || &stderr[..b]!=b"Unknown command\r\n" || self.reap_for(frames,Some(22002))!=1
            || frames.remaining()!=before || self.list().next().is_some(){return false;}
        let Ok(n)=crate::vfs::read_boot_app("/apps/shell.elf",raw) else{return false;};
        if self.spawn_console_elf(frames,&raw[..n])!=Some(22004){return false;}
        for _ in 0..64{if !self.console_input(22004,b'x'){return false;}}
        if self.console_input(22004,b'y') || !self.cancel(22004)
            || self.console_input(22004,b'z') || self.console_output(22004).is_some()
            || self.reap_for(frames,Some(22004))!=1 || frames.remaining()!=before
            || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some(){return false;}
        serial::line("ZEROOS_P4_STDIO_SHELL_ISOLATION_OK");true
    }
}
