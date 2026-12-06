//! CPU-local kernel entry/return lanes, exercised after terminal readiness.
//! No user execution, migration, allocator, or shared device access here.
use core::{arch::{asm, x86_64::__cpuid}, cell::UnsafeCell, ptr::{addr_of_mut, read_volatile, write_volatile}, sync::atomic::{AtomicU64, AtomicUsize, Ordering}};
use crate::{cpu, paging, smp::MAX_CPUS, thread::{self, Context, Stack}};

#[path = "xstate_probe.rs"]
mod xstate_probe;

struct Lane {
    owner: AtomicUsize,
    tag: AtomicU64,
    phase: AtomicUsize,
    xstate: AtomicUsize,
    dispatcher: UnsafeCell<Context>,
    worker: UnsafeCell<Context>,
    stack: UnsafeCell<Stack>,
}
// All non-atomic fields belong to the claimed CPU, with IF=0. The coordinator
// only sees mailbox completion, never another CPU's saved context.
unsafe impl Sync for Lane {}
impl Lane {
    const fn new() -> Self { Self { owner: AtomicUsize::new(0), tag: AtomicU64::new(0),
        phase: AtomicUsize::new(0), xstate: AtomicUsize::new(0), dispatcher: UnsafeCell::new(Context::ZERO),
        worker: UnsafeCell::new(Context::ZERO), stack: UnsafeCell::new(Stack::ZERO) } }
}
static LANES: [Lane; MAX_CPUS] = [const { Lane::new() }; MAX_CPUS];
fn cpu_id() -> usize { (__cpuid(1).ebx >> 24) as usize }
#[inline(always)]
fn stack_pointer() -> u64 {
    let sp: u64;
    unsafe { asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags)); }
    sp
}
fn on_stack(lane: &Lane, addr: u64) -> bool {
    let base = lane.stack.get() as u64;
    addr >= base && addr < base + thread::STACK_BYTES as u64
}
fn park() -> ! { loop { unsafe { asm!("cli", "hlt", options(nostack)); } } }
fn finish(lane: &Lane, phase: usize) -> ! {
    lane.phase.store(phase, Ordering::Release);
    unsafe { thread::switch(lane.worker.get(), lane.dispatcher.get()); }
    park()
}
extern "efiapi" fn worker() -> ! {
    let id = cpu_id()+1;
    let Some(lane) = LANES.iter().find(|l| l.owner.load(Ordering::Acquire)==id) else { park(); };
    let tag = lane.tag.load(Ordering::Relaxed);
    let mut local = 0u64;
    let ptr = addr_of_mut!(local);
    unsafe { write_volatile(ptr,tag); }
    for phase in 1..=2usize {
        if cpu_id()+1 != id || !on_stack(lane,stack_pointer()) || !on_stack(lane,ptr as u64)
            || unsafe { read_volatile(ptr) } != tag+phase as u64-1 { finish(lane,usize::MAX); }
        unsafe { write_volatile(ptr,tag+phase as u64); }
        lane.phase.store(phase,Ordering::Release);
        if unsafe { thread::probe(lane.worker.get(),lane.dispatcher.get(),tag^phase as u64^0x8000_0000_0000_0000) } != 1 { finish(lane,usize::MAX); }
    }
    if unsafe { read_volatile(ptr) } != tag+2 || cpu_id()+1 != id { finish(lane,usize::MAX); }
    finish(lane,3)
}
/// Three dispatch/return pairs per CPU, with register checks on both ends.
/// Each invocation starts a fresh worker on the reusable CPU-owned stack.
pub(crate) unsafe fn run(index: usize, id: u8, epoch: u64) -> bool {
    let Some(lane) = LANES.get(index) else { return false; };
    if cpu_id()!=id as usize || !cpu::runtime_entry_state(index)
        || lane.owner.compare_exchange(0,id as usize+1,Ordering::AcqRel,Ordering::Acquire).is_err() { return false; }
    let root = paging::current_cr3();
    let before = stack_pointer();
    let tag = 0x51ac_0000_0000_0000u64 | ((epoch & 0xffff_ffff) << 16) | ((index as u64) << 8);
    lane.tag.store(tag,Ordering::Relaxed);
    lane.phase.store(0,Ordering::Relaxed);
    lane.xstate.store(0,Ordering::Relaxed);
    let Some(mode)=xstate_probe::run(index,epoch) else { return false; };
    let switch_round = || {
        unsafe {
            // Clear both images before the first save of the new round.
            core::ptr::write_bytes(lane.dispatcher.get(),0,1);
            core::ptr::write_bytes(lane.worker.get(),0,1);
            thread::prepare(lane.worker.get(),lane.stack.get(),worker);
            let dispatch_sp=stack_pointer();
            for phase in 1..=3usize {
                if thread::probe(lane.dispatcher.get(),lane.worker.get(),tag+phase as u64)!=1
                    || lane.phase.load(Ordering::Acquire)!=phase || cpu_id()!=id as usize
                    || paging::current_cr3()!=root || stack_pointer()!=dispatch_sp { return false; }
            }
        }
        true
    };
    let switched=if mode==2 { xstate_probe::with_extended(index,switch_round) } else { switch_round() };
    // Restore the bounded ABI before any ring-3 job or interrupt is allowed.
    if !switched || stack_pointer()!=before || !cpu::runtime_entry_state(index) { return false; }
    lane.xstate.store(mode,Ordering::Release);
    lane.owner.store(0,Ordering::Release);
    true
}

/// BSP reads only after exact runtime completion; zero is never accepted.
pub(crate) fn xstate_mode(index: usize) -> usize {
    LANES.get(index).map_or(0,|l| l.xstate.load(Ordering::Acquire))
}

// Boot diagnostic only, on BSP with IF=0 and no active runtime lane.
// Separate capability proof before allocating/running the scoped user pair.
pub(crate) unsafe fn user_probe_mode()->Option<usize> {
    xstate_probe::run(0,0)
}
pub(crate) unsafe fn with_user_extended(work:impl FnOnce()->bool)->bool {
    xstate_probe::with_extended(0,work)
}

// Owner AP only, IF=0; prove local layout before restoring a transferred image.
pub(crate) unsafe fn with_ap_extended(index:usize, work:impl FnOnce()->bool)->bool {
    index!=0 && xstate_probe::run(index,0)==Some(2) && xstate_probe::with_extended(index,work)
}

// All incoming user/migration images must be standard mask-7 snapshots.
pub(crate) fn valid_xsave_image(image:&[u8;832])->bool {
    xstate_probe::valid_image(image)
}

// Exercise fail-closed paths on the BSP before running new ELF images.
pub(crate) unsafe fn xstate_audit()->bool {
    let mut image=[0u8;832];
    if !valid_xsave_image(&image) {return false;}
    for (offset,byte) in [(512,8),(513,1),(520,1),(527,128),(528,1),(575,1),(27,128)] {
        image[offset]=byte;
        if valid_xsave_image(&image) {return false;}
        image[offset]=0;
    }
    if xstate_probe::with_extended(MAX_CPUS,|| true) {return false;}
    let mut nested=false;
    let ok=with_user_extended(|| {
        // OSXSAVE is already live; neither probe nor nested scope may
        // clear the CPU's original saved image or invoke the callback.
        user_probe_mode().is_none()
            && !with_user_extended(|| {nested=true;true})
    });
    ok && !nested && cpu::user_abi_bounded()
}
