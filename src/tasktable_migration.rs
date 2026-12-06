//! Bounded P2 migration: one real ELF yields on BSP, resumes on AP.
//! No shared mutable TaskTable access, no page-table edits during transfer.
use super::*;
use crate::ap_ring3::{ElfKey, ElfJob, MigrationFrame, ExtendedMigration};

pub(crate) const PID:u64=45;
pub(crate) const YIELD_RETURN:u64=RESUME_YIELD_RETURN;
pub(crate) const EXIT_RETURN:u64=RESUME_EXIT_RETURN;
pub(crate) const EXTENDED_PID:u64=46;
pub(crate) const EXTENDED_YIELD:u64=34;
pub(crate) const EXTENDED_EXIT:u64=93;
pub(crate) const EXTENDED_LOOP_END:u64=73;
const EXTENDED_PAYLOAD:&[u8]=&[0x48,0x8b,0x5c,0x24,0xf8,0x48,0x89,0xda,0x48,0xf7,0xd2,0xc4,0x61,0xf9,0x6e,0xfb,0xc4,0xe1,0xf9,0x6e,0xc2,0xc4,0x63,0x05,0x18,0xf8,0x01,0xb8,0x18,0x00,0x00,0x00,0xcd,0x80,0xc4,0x61,0xf9,0x7e,0xf8,0x48,0x39,0xd8,0x75,0x31,0xc4,0x63,0x7d,0x19,0xf8,0x01,0xc4,0xe1,0xf9,0x7e,0xc0,0x48,0x39,0xd0,0x75,0x21,0x48,0xff,0x44,0x24,0xe8,0x48,0x83,0x7c,0x24,0xe0,0x00,0x74,0xd9,0x48,0xff,0x44,0x24,0xe8,0x48,0x89,0x5c,0x24,0xf0,0x48,0x89,0xda,0xb8,0x3c,0x00,0x00,0x00,0xcd,0x80,0x0f,0x0b];

pub(crate) struct MigrationProbe {
    lease:ExecutionLease, free:u64, allocated:u64, since:u64, rate:u64,
}

fn event(name:&str, lease:ExecutionLease, progress:u64) {
    // The terminal can have echoed an unfinished command on COM1.
    // Begin every qualification record on its own line.
    serial::line("");
    serial::write(if lease.pid==EXTENDED_PID {"ZEROOS_P2_XSTATE_MIGRATION "} else {"ZEROOS_P2_MIGRATION "}); serial::write(name);
    for (label,n) in [(" APIC=",lease.apic_id as u64),(" PID=",lease.pid),
        (" GEN=",lease.generation),(" ROOT=",lease.root),(" VALUE=",progress)] {
        serial::write(label); serial::number(n);
    }
    serial::line("");
}

impl TaskTable {
    pub(crate) fn start_migration(&mut self, frames:&mut crate::allocator::Frames)
        -> Result<Option<MigrationProbe>,()> {
        self.start_migration_kind(frames,false)
    }
    pub(crate) fn start_extended_migration(&mut self, frames:&mut crate::allocator::Frames)
        -> Result<Option<MigrationProbe>,()> {
        self.start_migration_kind(frames,true)
    }
    fn start_migration_kind(&mut self, frames:&mut crate::allocator::Frames, extended:bool)
        -> Result<Option<MigrationProbe>,()> {
        self.guard();
        let pid=if extended {EXTENDED_PID} else {PID};
        let payload=if extended {EXTENDED_PAYLOAD} else {RESUME_PAYLOAD};
        if self.slots.iter().any(Option::is_some) || self.next_pid!=1000 { return Err(()); }
        let Some(apic)=crate::smp::elf_target() else { return Ok(None); };
        if apic==self.controller_apic { return Err(()); }
        let rate=unsafe { crate::timer::calibrated_tsc_rate() };
        let bsp_gen=self.next_execution;
        let ap_gen=bsp_gen.checked_add(1).ok_or(())?;
        let next=ap_gen.checked_add(1).ok_or(())?;
        if rate==0 || bsp_gen==0 { return Err(()); }
        let since=unsafe { crate::timer::tsc() };
        let free=frames.remaining();
        let allocated=frames.audit_allocated().ok_or(())?;

        // Reuse the qualified resume machine code and ELF header; neither
        // fixture is changed on disk. A sectionless RX image is loaded through
        // the real TaskTable ELF parser, allocator and address-space builder.
        let template=crate::elf::HELLO;
        if crate::elf::parse(template).is_none() || template.len()<4096
            || u64::from_le_bytes(template[32..40].try_into().map_err(|_|())?)!=64
            || payload.is_empty() || payload.len()>4096 { return Err(()); }
        let mut raw=[0u8;8192];
        raw[..4096].copy_from_slice(&template[..4096]);
        raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
        raw[40..48].fill(0); raw[58..64].fill(0);
        let size=(payload.len() as u64).to_le_bytes();
        raw[96..104].copy_from_slice(&size);
        raw[104..112].copy_from_slice(&size);
        raw[4096..4096+payload.len()].copy_from_slice(payload);
        let saved_pid=self.next_pid;
        self.next_pid=pid;
        let spawned=self.spawn_elf(frames,&raw[..4096+payload.len()]);
        self.next_pid=saved_pid;
        if spawned!=Some(pid) || free.checked_sub(6)!=Some(frames.remaining()) { return Err(()); }
        let bsp=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid).ok_or(())?;
        if !bsp.elf_task || !bsp.permits_cpu(self.controller_apic) || bsp.owner.is_some()
            || bsp.process.state!=ProcessState::Ready || bsp.process.space.code!=crate::elf::BASE
            || !bsp.process.space.nx || bsp.process.space.extra.iter().any(|&p|p!=0)
            || unsafe { bsp.process.data()!=0 } { return Err(()); }
        // Exactly the same initial seed as the existing resume self-test.
        unsafe { write_volatile((bsp.process.space.stack_phys+4088) as *mut u64,pid); }
        let mut context=ResumeContext::new(bsp.process.entry,bsp.process.space.stack_top);
        context.select_xsave(extended);
        bsp.context=Some(context);
        let root=bsp.process.space.root;
        let bsp_lease=ExecutionLease { apic_id:self.controller_apic,generation:bsp_gen,pid,root };
        // Real BSP dispatch returns only after its exact lease ACK and restore
        // of the kernel root/entry stack. The saved context belongs to the task.
        let dispatched=self.dispatch()==Some((pid,"YIELDED"));
        if !dispatched || self.next_execution!=ap_gen || !unsafe {cpu::user_abi_bounded()} { return Err(()); }
        let task=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid).ok_or(())?;
        let ctx=task.context.as_ref().ok_or(())?;
        if task.owner.is_some() || !task.permits_cpu(bsp_lease.apic_id) || task.process.space.root!=root
            || !(if extended {
                ctx.valid(&task.process) && task.process.state==ProcessState::Ready
                    && ctx.frame[15]==task.process.entry+EXTENDED_YIELD && ctx.frame[18]==task.process.space.stack_top
                    && ctx.frame[11]==pid && ctx.frame[12]==!pid && ctx.frame[14]==0
                    && ctx.extended.0[512]&6==6 && ctx.extended.0[400..408]==pid.to_le_bytes()
                    && ctx.extended.0[816..824]==(!pid).to_le_bytes()
                    && unsafe {read_volatile(addr_of!(CONTEXT_YIELDED))==1 && read_volatile(addr_of!(CALLS))==[0;5]}
            } else { unsafe {check_yield(&task.process,ctx)} })
            || unsafe { task.process.data()!=0 || paging::current_cr3()!=self.kernel_root }
            || !cpu::default_entry_stack_selected() || !cpu::on_boot_stack()
            || read_active_context_slot(bsp_lease.apic_id)!=Some(0) { return Err(()); }
        let saved=MigrationFrame::from_task_context(&ctx.frame,&ctx.fx);
        let xstate=if extended {Some(ExtendedMigration(ctx.extended.0))} else {None};
        event("BSP_YIELD",bsp_lease,pid);
        event("BSP_ACK",bsp_lease,0);
        // Keep the address space and saved state intact. Both CPU root switches
        // flush local translations (including global entries); no mappings
        // are changed here, so no remote shootdown is implied by this probe.
        if !task.pin_to(apic) || !task.permits_cpu(apic) { return Err(()); }
        let lease=ExecutionLease { apic_id:apic,generation:ap_gen,pid,root };
        let key=ElfKey { apic,pid,generation:ap_gen,root };
        // The BSP is sole controller; the AP validates its own empty CPU slot.
        // Transfer an immutable copy, never a pointer into BSP-owned TaskTable.
        task.owner=Some(lease);
        task.process.state=ProcessState::Running;
        self.next_execution=next;
        let job=ElfJob { key,entry:task.process.entry,stack:task.process.space.stack_top,
            code_phys:task.process.space.code_phys,stack_phys:task.process.space.stack_phys,
            pair:false,runtime:false,resume:Some(saved),extended:xstate };
        if !crate::smp::post_elf(job) { return Err(()); }
        event("AP_POST",lease,0);
        Ok(Some(MigrationProbe { lease,free,allocated,since,rate }))
    }

    pub(crate) fn poll_migration(&mut self,frames:&mut crate::allocator::Frames,probe:&MigrationProbe)
        -> Result<bool,()> {
        self.guard();
        if (unsafe { crate::timer::tsc() }).wrapping_sub(probe.since)>=probe.rate.saturating_mul(2)
            || self.slots.iter().flatten().count()!=1 { return Err(()); }
        let Some(ack)=crate::ap_ring3::elf_ack()? else { return Ok(false); };
        let lease=probe.lease;
        let pid=lease.pid;
        let key=ElfKey { apic:lease.apic_id,pid:lease.pid,generation:lease.generation,root:lease.root };
        let task=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid).ok_or(())?;
        if !ack.resumed || ack.extended!=(pid==EXTENDED_PID) || ack.extended_slices!=(if pid==EXTENDED_PID {4} else {0}) || ack.pair || ack.key!=key || ack.status!=pid || ack.progress!=pid || ack.index!=1
            || task.owner!=Some(lease) || !task.permits_cpu(lease.apic_id)
            || task.process.state!=ProcessState::Running || task.process.space.root!=lease.root
            || unsafe { task.process.data()!=pid } || !crate::ap_ring3::consume_elf_ack(key) { return Err(()); }
        // AP publishes DONE only after restoring its kernel stack, root and
        // gate. No speculative release on timeout, mismatch or AP failure.
        task.exit_status=Some(ack.status);
        task.process.state=ProcessState::Exited;
        task.owner=None;
        event("AP_EXIT",lease,ack.progress);
        event("AP_ACK",lease,0);
        if self.reap(frames)!=1 || frames.remaining()!=probe.free
            || frames.audit_allocated()!=Some(probe.allocated)
            || self.slots.iter().any(Option::is_some) { return Err(()); }
        event("RECLAIM",lease,6);
        if pid==EXTENDED_PID {
            serial::write("ZEROOS_P2_XSTATE_AP_TIMER APIC=");
            serial::number(lease.apic_id as u64);
            serial::write(" PID=46 SLICES=");
            serial::number(ack.extended_slices as u64); serial::line("");
            serial::line("ZEROOS_P2_XSTATE_MIGRATION_OK");
        }
        Ok(true)
    }
}
