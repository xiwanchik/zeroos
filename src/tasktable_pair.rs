//! Bounded diagnostic C: two real TaskTable ELF tasks, distinct roots/CPUs.
//! BSP retains both allocations; the AP borrows only its immutable job metadata.
//! The four release/acquire transitions are tied to actual private-stack writes
//! by CPL3 code. The BSP releases the survivor only after a real #UD and ACK.
use super::*;
use crate::ap_ring3::{ElfKey, ElfJob};
use core::sync::atomic::{AtomicUsize, Ordering};

pub(crate) const SYSCALL: u64 = 0x5a01;
pub(crate) const AP_ELF: &[u8] = include_bytes!("../apps/tasktable_c_ap.elf");
pub(crate) const AP_EXIT: u64 = crate::elf::BASE + 0x10f;
const BSP_ELF: &[u8] = include_bytes!("../apps/tasktable_c_bsp.elf");
const BSP_FAULT: u64 = crate::elf::BASE + 0xb7;
const BSP_PID: u64 = 43;
const AP_PID: u64 = 44;
const INVALID: u64 = (-22i64) as u64;
const TIMEOUT: u64 = (-110i64) as u64;

#[derive(Clone, Copy)]
struct Spec { ap: ElfKey, bsp: ElfKey, ap_stack: u64, bsp_stack: u64, since: u64, rate: u64 }
// Single diagnostic pair. BSP publishes SPEC before mailbox READY; the AP only
// reads it after acquiring READY. No writer until the exact completion ACK.
static mut SPEC: Option<Spec> = None;
// 0 -> AP first write -> BSP first write -> AP overlapping write -> BSP fault ACK.
static PHASE: AtomicUsize = AtomicUsize::new(0);
fn key(lease: ExecutionLease) -> ElfKey {
    ElfKey { apic:lease.apic_id, pid:lease.pid, generation:lease.generation, root:lease.root }
}
fn expired(since:u64, rate:u64) -> bool {
    rate==0 || (unsafe { crate::timer::tsc() }).wrapping_sub(since)>=rate.saturating_mul(2)
}
unsafe fn word(stack:u64, offset:u64) -> u64 { read_volatile((stack+4096-offset) as *const u64) }
fn advance(from:usize,to:usize) -> u64 {
    if PHASE.compare_exchange(from,to,Ordering::AcqRel,Ordering::Acquire).is_ok() { to as u64 } else { INVALID }
}
fn wait_phase(waiting:usize, ready:usize) -> u64 {
    let phase=PHASE.load(Ordering::Acquire);
    if phase==waiting { 0 } else if phase==ready { ready as u64 } else { INVALID }
}
// AP-local syscall entry has already checked the actual APIC/root and RUNNING.
// AP never reads BSP process globals or BSP's live stack.
pub(crate) unsafe fn ap_step(job:ElfJob, step:u64, len:u64, since:u64, rate:u64) -> u64 {
    if expired(since,rate) { return TIMEOUT; }
    let Some(spec)=addr_of!(SPEC).read() else { return INVALID; };
    if !job.pair || job.key!=spec.ap || job.stack_phys!=spec.ap_stack || len!=0
        || word(spec.ap_stack,16)!=spec.ap.pid { return INVALID; }
    match step {
        1 => advance(0,1),
        2 => wait_phase(1,2),
        3 if word(spec.ap_stack,24)==spec.ap.pid+1 => advance(2,3),
        4 => wait_phase(3,4),
        _ => INVALID,
    }
}
// Capability is scoped to the exact expected BSP task; all ordinary tasks keep
// the existing ENOSYS behavior. Only this CPU reads its own live context.
pub(super) unsafe fn bsp_step(step:u64,len:u64) -> Option<u64> {
    let spec=addr_of!(SPEC).read()?;
    if execution_apic_id()!=spec.bsp.apic || paging::current_cr3()!=spec.bsp.root
        || read_volatile(addr_of!(ACTIVE_PID))!=spec.bsp.pid
        || read_volatile(addr_of!(USER_PHYS))[1]!=spec.bsp_stack { return None; }
    if expired(spec.since,spec.rate) { return Some(TIMEOUT); }
    if len!=0 || word(spec.bsp_stack,16)!=spec.bsp.pid
        || !read_active_context_slot(spec.bsp.apic).is_some_and(|p|p!=0) { return Some(INVALID); }
    Some(match step { 1=>advance(1,2), 2=>wait_phase(2,3), _=>INVALID })
}
pub(crate) fn ap_finished(job:ElfJob) -> bool {
    // Called on the AP before DONE is published, after its kernel root returns.
    let Some(spec)=(unsafe { addr_of!(SPEC).read() }) else { return false; };
    job.pair && job.key==spec.ap && job.stack_phys==spec.ap_stack
        && PHASE.load(Ordering::Acquire)==4
        && unsafe { word(spec.ap_stack,16)==spec.ap.pid && word(spec.ap_stack,24)==spec.ap.pid+1
            && word(spec.ap_stack,32)==spec.ap.pid+2 }
}

pub(crate) struct PairProbe { spec:Spec, ap_lease:ExecutionLease, free:u64, allocated:u64, faulted:bool }
fn event(name:&str,k:ElfKey,value:u64) {
    serial::write("TASKTABLE_AP_EVENT "); serial::write(name);
    for (label,n) in [(" APIC=",k.apic as u64),(" PID=",k.pid),(" GEN=",k.generation),(" ROOT=",k.root),(" VALUE=",value)] {
        serial::write(label); serial::number(n);
    }
    serial::line("");
}
// Emitted by the BSP controller only, after the corresponding checks.
fn affinity_event(name: &str, apic: u8, lease: ExecutionLease) {
    serial::write("ZEROOS_P2_AFFINITY "); serial::write(name);
    for (label,n) in [(" APIC=",apic as u64),(" PID=",lease.pid),(" GEN=",lease.generation),(" ROOT=",lease.root)] {
        serial::write(label); serial::number(n);
    }
    serial::line("");
}
impl TaskTable {
    // Only called after B's exact ACK/reclaim, before terminal input. An AP may
    // still be returning to HLT; retry in the controller, not inside this call.
    pub(crate) fn start_ap_pair(&mut self, frames:&mut crate::allocator::Frames) -> Result<Option<PairProbe>,()> {
        self.guard();
        if self.slots.iter().any(Option::is_some) || self.next_pid!=1000
            || PHASE.load(Ordering::Acquire)!=0 || unsafe { addr_of!(SPEC).read().is_some() } { return Err(()); }
        let Some(apic)=crate::smp::elf_target() else { return Ok(None); };
        let rate=unsafe { crate::timer::calibrated_tsc_rate() };
        let generation=self.next_execution;
        let bsp_generation=generation.checked_add(1).ok_or(())?;
        let free=frames.remaining();
        let allocated=frames.audit_allocated().ok_or(())?;
        if rate==0 || generation==0 || bsp_generation.checked_add(1).is_none() { return Err(()); }
        let saved_pid=self.next_pid;
        self.next_pid=BSP_PID;
        let spawned_bsp=self.spawn_elf(frames,BSP_ELF);
        let spawned_ap=if spawned_bsp==Some(BSP_PID) { self.spawn_elf(frames,AP_ELF) } else { None };
        self.next_pid=saved_pid;
        // On any failure here halt closed; no published owner is freed by a
        // speculative cleanup path. Both images use the existing six-frame loader.
        if spawned_bsp!=Some(BSP_PID) || spawned_ap!=Some(AP_PID) || free.checked_sub(12)!=Some(frames.remaining()) { return Err(()); }
        let bi=self.slots.iter().position(|t|t.as_ref().is_some_and(|t|t.process.pid==BSP_PID)).ok_or(())?;
        let ai=self.slots.iter().position(|t|t.as_ref().is_some_and(|t|t.process.pid==AP_PID)).ok_or(())?;
        let bsp=self.slots[bi].as_ref().ok_or(())?;
        let ap=self.slots[ai].as_ref().ok_or(())?;
        if [bsp,ap].iter().any(|t|t.owner.is_some() || !t.elf_task || t.process.state!=ProcessState::Ready
            || !t.process.space.nx || t.process.space.extra.iter().any(|&p|p!=0)
            || t.process.space.code!=crate::elf::BASE || t.process.space.stack_phys==0
            || t.process.space.stack_top!=crate::elf::BASE+12288)
            || bsp.process.space.root==ap.process.space.root
            || bsp.process.space.pages.iter().any(|p|*p==0 || ap.process.space.pages.contains(p)) { return Err(()); }
        let ap_lease=ExecutionLease { apic_id:apic,generation,pid:AP_PID,root:ap.process.space.root };
        let spec=Spec { ap:key(ap_lease), bsp:ElfKey { apic:self.controller_apic,pid:BSP_PID,generation:bsp_generation,root:bsp.process.space.root },
            ap_stack:ap.process.space.stack_phys,bsp_stack:bsp.process.space.stack_phys,since:unsafe { crate::timer::tsc() },rate };
        let job=ElfJob { key:spec.ap,entry:ap.process.entry,stack:ap.process.space.stack_top,
            code_phys:ap.process.space.code_phys,stack_phys:spec.ap_stack,pair:true, runtime:false, resume:None, extended:None };
        // The BSP task is explicitly dispatched only after the AP's first CPL3
        // progress. No automatic slice may run it before the handshake.
        let bsp=self.slots[bi].as_mut().ok_or(())?;
        bsp.context=Some(ResumeContext::new(bsp.process.entry,bsp.process.space.stack_top));
        let ap=self.slots[ai].as_mut().ok_or(())?;
        // Reject an actual wrong-CPU claim while the AP task is still Ready.
        // This exercises the same claim path used by the BSP dispatcher.
        if !ap.pin_to(apic) || !ap.permits_cpu(apic)
            || ap.claim_execution(self.controller_apic,generation).is_some()
            || ap.owner.is_some() || ap.process.state!=ProcessState::Ready { return Err(()); }
        ap.owner=Some(ap_lease); ap.process.state=ProcessState::Running;
        self.next_execution=bsp_generation;
        unsafe { addr_of_mut!(SPEC).write(Some(spec)); }
        serial::line(""); serial::line("TASKTABLE_C_BEGIN");
        affinity_event("PIN",apic,ap_lease);
        affinity_event("BSP_REJECT",self.controller_apic,ap_lease);
        if !crate::smp::post_elf(job) { return Err(()); }
        event("AP_POST",spec.ap,0);
        affinity_event("AP_POST",apic,ap_lease);
        Ok(Some(PairProbe { spec,ap_lease,free,allocated,faulted:false }))
    }
    pub(crate) fn poll_ap_pair(&mut self,frames:&mut crate::allocator::Frames,probe:&mut PairProbe) -> Result<bool,()> {
        self.guard();
        let spec=probe.spec;
        if expired(spec.since,spec.rate) || self.slots.iter().flatten().count()!=2 { return Err(()); }
        if !probe.faulted {
            if crate::ap_ring3::elf_ack()?.is_some() { return Err(()); }
            match PHASE.load(Ordering::Acquire) { 0=>return Ok(false), 1=>(), _=>return Err(()) }
            let ap=self.slots.iter().flatten().find(|t|t.process.pid==spec.ap.pid).ok_or(())?;
            if ap.owner!=Some(probe.ap_lease) || !ap.permits_cpu(spec.ap.apic) || ap.process.state!=ProcessState::Running || ap.process.space.root!=spec.ap.root
                || self.next_execution!=spec.bsp.generation { return Err(()); }
            event("AP_PROGRESS_BEFORE",spec.ap,spec.ap.pid);
            // dispatch() runs the real faulting ELF and performs the existing
            // Task::claim_execution/acknowledge_execution contract on the BSP.
            if self.dispatch()!=Some((spec.bsp.pid,"FAULTED")) || self.next_execution!=spec.bsp.generation+1 { return Err(()); }
            let bsp=self.slots.iter().flatten().find(|t|t.process.pid==spec.bsp.pid).ok_or(())?;
            let f=unsafe { read_volatile(addr_of!(PROCESS_FAULT)) };
            if bsp.owner.is_some() || bsp.process.state!=ProcessState::Faulted || bsp.process.space.root!=spec.bsp.root
                || f[0]!=6 || f[1]!=0 || f[2]!=BSP_FAULT || f[3]!=0x33 || f[4]!=bsp.process.space.stack_top || f[5]!=0x2b
                || unsafe { read_volatile(addr_of!(RETURN_FRAME))!=[0;6] || read_volatile(addr_of!(CALLS))!=[1,0,0,0,0]
                    || word(spec.bsp_stack,16)!=spec.bsp.pid || word(spec.bsp_stack,24)!=spec.bsp.pid+1 }
                || PHASE.load(Ordering::Acquire)!=3 { return Err(()); }
            event("BSP_PROGRESS_BEFORE",spec.bsp,spec.bsp.pid);
            event("AP_PROGRESS_OVERLAP",spec.ap,spec.ap.pid+1);
            event("BSP_FAULT",spec.bsp,f[0]);
            event("BSP_ACK",spec.bsp,0);
            // Release only after real #UD, restored BSP state and exact lease ACK.
            if advance(3,4)!=4 { return Err(()); }
            probe.faulted=true;
        }
        let Some(ack)=crate::ap_ring3::elf_ack()? else { return Ok(false); };
        let ap=self.slots.iter_mut().flatten().find(|t|t.process.pid==spec.ap.pid).ok_or(())?;
        if !ack.pair || ack.key!=spec.ap || ack.resumed || ack.status!=spec.ap.pid || ack.progress!=spec.ap.pid+2 || ack.index!=1
            || ap.owner!=Some(probe.ap_lease) || !ap.permits_cpu(ack.key.apic) || ap.process.state!=ProcessState::Running || ap.process.space.root!=spec.ap.root
            || PHASE.load(Ordering::Acquire)!=4 || !crate::ap_ring3::consume_elf_ack(spec.ap) { return Err(()); }
        // DONE is after restored AP root/gate/stack, with no remaining reader.
        ap.exit_status=Some(ack.status); ap.process.state=ProcessState::Exited; ap.owner=None;
        event("AP_PROGRESS_AFTER",spec.ap,ack.progress);
        event("AP_EXIT",spec.ap,ack.status);
        event("AP_ACK",spec.ap,0);
        affinity_event("AP_ACK",ack.key.apic,probe.ap_lease);
        unsafe { addr_of_mut!(SPEC).write(None); }
        if self.reap(frames)!=2 || frames.remaining()!=probe.free || frames.audit_allocated()!=Some(probe.allocated)
            || self.slots.iter().any(Option::is_some) { return Err(()); }
        event("BSP_RECLAIM",spec.bsp,6); event("AP_RECLAIM",spec.ap,6);
        affinity_event("RECLAIM",spec.ap.apic,probe.ap_lease);
        serial::line("TASKTABLE_C_END");
        Ok(true)
    }
}
