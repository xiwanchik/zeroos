//! Real scheduled CPL3 qualification of the bounded guest/service model.
use super::*;

static PROBE:[u8;4096+633]=crate::vfs::lifecycle_elf(include_bytes!("../apps/principal_probe.bin"));
static FAULT:[u8;4096+2]=crate::vfs::lifecycle_elf(&[0x0f,0x0b]);

impl TaskTable {
    pub(super) fn principal_self_test(&mut self,frames:&mut crate::allocator::Frames)->bool{
        use crate::package::Role;
        let before=frames.remaining();let Some(allocated)=frames.audit_allocated() else{return false;};
        if self.list().next().is_some(){return false;}
        self.next_pid=23000;
        if self.spawn_ipc_elf(frames,&PROBE)!=Some(23000)
            || self.spawn_package(frames,&PROBE,Role::Service)!=Some(23001)
            || self.spawn_package(frames,&PROBE,Role::Service).is_some()
            || self.spawn_runtime_elf(frames,&PROBE)!=Some(23002)
            || frames.remaining()!=before-18{return false;}
        if self.task_uid(23000)!=Some(abi::UID_GUEST) || self.task_uid(23001)!=Some(abi::UID_SERVICE)
            || self.task_uid(23002)!=Some(abi::UID_GUEST) || self.task_uid(0).is_some(){return false;}
        if self.slots[1].as_mut().unwrap().pin_to(1){return false;}
        if self.service_signal(23000,1) || self.service_signal(23002,2)
            || self.service_signal(23001,3){return false;}
        // Actual user syscalls check UID, malformed query, cross-principal
        // send, ordinary caller denial, service file/stdio denial and WAIT.
        for _ in 0..96 {
            self.wake_blocked();
            if self.console_finished(23000)==Some(("EXITED",Some(77)))
                && self.console_finished(23002)==Some(("EXITED",Some(77)))
                && self.service_waiting(23001){break;}
            if self.dispatch().is_none(){return false;}
        }
        if self.console_finished(23000)!=Some(("EXITED",Some(77)))
            || self.console_finished(23002)!=Some(("EXITED",Some(77)))
            || !self.service_waiting(23001) || self.service_stopping(23001){return false;}
        // The private mailbox carries authenticated kernel sender zero, in FIFO
        // order. Once shutdown is queued, further signals cannot enter it.
        if !self.service_signal(23001,1) || !self.service_signal(23001,2)
            || !self.service_stopping(23001) || self.service_waiting(23001)
            || self.service_signal(23001,1) || self.service_signal(23001,2){return false;}
        for _ in 0..32{
            if self.console_finished(23001)==Some(("EXITED",Some(77))){break;}
            if self.dispatch().is_none(){return false;}
        }
        if self.console_finished(23001)!=Some(("EXITED",Some(77)))
            || self.service_signal(23001,1) || self.service_stopping(23001)
            || self.reap(frames)!=3 || frames.remaining()!=before || self.list().next().is_some(){return false;}
        // Failed service cannot retain credentials or a reachable mailbox.
        if self.spawn_package(frames,&FAULT,Role::Service)!=Some(23003){return false;}
        for _ in 0..8{if self.dispatch()==Some((23003,"FAULTED")){break;}}
        if self.console_finished(23003)!=Some(("FAULTED",None)) || self.service_signal(23003,1)
            || self.reap_for(frames,Some(23003))!=1 || frames.remaining()!=before{return false;}
        // A new service lifetime has no stale stop flag or pending messages.
        if self.spawn_package(frames,&PROBE,Role::Service)!=Some(23004){return false;}
        let Some(t)=self.slots[0].as_ref() else{return false;};
        if t.process.uid!=abi::UID_SERVICE || t.service_stopping
            || !t.mailbox.as_ref().is_some_and(|q|q.slots.iter().all(Option::is_none))
            || self.service_signal(23001,1) || self.task_uid(23001).is_some()
            || !self.service_signal(23004,1) || !self.service_signal(23004,1)
            || self.service_signal(23004,2) || self.service_stopping(23004)
            || !self.cancel(23004) || self.service_signal(23004,1)
            || self.reap_for(frames,Some(23004))!=1 || frames.remaining()!=before{return false;}
        if self.spawn_runtime_elf(frames,&FAULT)!=Some(23005){return false;}
        let Some(t)=self.slots[0].as_ref() else{return false;};
        if t.process.uid!=abi::UID_GUEST || t.service_stopping || t.mailbox.is_some()
            || self.service_signal(23005,1) || !self.cancel(23005)
            || self.reap_for(frames,Some(23005))!=1 || frames.remaining()!=before
            || frames.audit_allocated()!=Some(allocated) || self.list().next().is_some()
            || !cpu::default_entry_stack_selected() || unsafe{paging::current_cr3()}!=self.kernel_root
            || unsafe{read_volatile(addr_of!(ACTIVE_UID))}!=0{return false;}
        serial::line("ZEROOS_P4_PRINCIPAL_SERVICE_LIFECYCLE_OK");true
    }
}
