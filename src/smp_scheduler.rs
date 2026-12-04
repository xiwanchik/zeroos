//! CPU-pinned cooperative kernel threads, one independently owned lane per CPU.
//! No migration, timer preemption or allocation; all dispatches run with IF=0.
use core::{arch::{asm, x86_64::__cpuid}, cell::UnsafeCell, ptr::{addr_of_mut, read_volatile, write_volatile}, sync::atomic::{AtomicUsize, Ordering}};
use crate::{scheduler::{Policy, N, NONE, YIELD, EXIT, ROUNDS, EXPECTED}, smp::MAX_CPUS, thread::{self, Context, Stack}, timer};

const FAIL: usize = 3;
struct Lane {
    // Only the assigned CPU accesses these, including its own workers.
    dispatcher: UnsafeCell<Context>,
    contexts: UnsafeCell<[Context; N]>,
    stacks: UnsafeCell<[Stack; N]>,
    id: AtomicUsize, // APIC ID + 1; zero means unassigned
    current: AtomicUsize,
    event: AtomicUsize,
    counts: [AtomicUsize; N],
    probes: AtomicUsize,
    completed: AtomicUsize,
}
// Ownership is established by run's one-shot lane claim. No other CPU
// dereferences its UnsafeCells. Only atomics are read by the test coordinator.
unsafe impl Sync for Lane {}
impl Lane {
    const fn new() -> Self {
        Self { dispatcher: UnsafeCell::new(Context::ZERO), contexts: UnsafeCell::new([const { Context::ZERO }; N]),
            stacks: UnsafeCell::new([const { Stack::ZERO }; N]), id: AtomicUsize::new(0), current: AtomicUsize::new(0),
            event: AtomicUsize::new(0), counts: [const { AtomicUsize::new(0) }; N], probes: AtomicUsize::new(0), completed: AtomicUsize::new(0) }
    }
    fn context(&self, i: usize) -> *mut Context { unsafe { self.contexts.get().cast::<Context>().add(i) } }
    fn stack(&self, i: usize) -> *mut Stack { unsafe { self.stacks.get().cast::<Stack>().add(i) } }
}
static LANES: [Lane; MAX_CPUS] = [const { Lane::new() }; MAX_CPUS];
static ARRIVED: AtomicUsize = AtomicUsize::new(0);
static EXPECTED_MASK: AtomicUsize = AtomicUsize::new(0);
fn cpu_id() -> usize { (__cpuid(1).ebx >> 24) as usize }

pub fn configure(cpus: usize) -> bool {
    if !(1..=MAX_CPUS).contains(&cpus) { return false; }
    EXPECTED_MASK.compare_exchange(0, (1usize << cpus)-1, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}
fn current_lane() -> Option<(usize, &'static Lane)> {
    let id = cpu_id()+1;
    LANES.iter().enumerate().find(|(_, lane)| lane.id.load(Ordering::Acquire)==id)
}
fn barrier(index: usize) -> bool {
    let mask = EXPECTED_MASK.load(Ordering::Acquire);
    let bit = 1usize << index;
    if mask & bit == 0 || ARRIVED.fetch_or(bit, Ordering::AcqRel) & bit != 0 { return false; }
    let rate = unsafe { timer::calibrated_tsc_rate() };
    if rate == 0 { return false; }
    let start = unsafe { timer::tsc() };
    while ARRIVED.load(Ordering::Acquire) != mask {
        if unsafe { timer::tsc() }.wrapping_sub(start) >= rate.saturating_mul(3) { return false; }
        core::hint::spin_loop();
    }
    true
}
fn on_stack(lane: &Lane, task: usize, ptr: *const u64) -> bool {
    let base = lane.stack(task) as usize;
    let addr = ptr as usize;
    let sp: usize;
    unsafe { asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags)); }
    addr >= base && addr <= base + thread::STACK_BYTES - 8 && sp >= base && sp < base + thread::STACK_BYTES
}
fn park() -> ! { loop { unsafe { asm!("cli", "hlt", options(nostack)); } } }
fn finish(lane: &Lane, task: usize, event: usize) -> ! {
    lane.event.store(event, Ordering::Release);
    unsafe { thread::switch(lane.context(task), lane.dispatcher.get()); }
    // Exited or failed threads must never be resumed.
    park()
}
fn worker(task: usize) -> ! {
    let Some((index, lane)) = current_lane() else { park(); };
    let mut local = 0u64;
    let ptr = addr_of_mut!(local);
    let tag = 0x55ab_1234_5678_0000u64 | ((index as u64) << 8) | task as u64;
    unsafe { write_volatile(ptr, tag); }
    if !on_stack(lane, task, ptr) || (task == 0 && !barrier(index)) { finish(lane, task, FAIL); }
    for round in 0..ROUNDS[task] {
        if cpu_id()+1 != lane.id.load(Ordering::Acquire)
            || lane.current.load(Ordering::Acquire) != task
            || lane.event.load(Ordering::Acquire) != 0
            || unsafe { read_volatile(ptr) } != tag+round as u64
            || lane.counts[task].fetch_add(1, Ordering::Relaxed) != round { finish(lane, task, FAIL); }
        unsafe { write_volatile(ptr, tag+round as u64+1); }
        if round+1 == ROUNDS[task] { finish(lane, task, EXIT); }
        lane.event.store(YIELD, Ordering::Release);
        if unsafe { thread::probe(lane.context(task), lane.dispatcher.get(), tag+round as u64) } != 1 { finish(lane, task, FAIL); }
        lane.probes.fetch_add(1, Ordering::Relaxed);
    }
    finish(lane, task, FAIL)
}
extern "efiapi" fn task0() -> ! { worker(0) }
extern "efiapi" fn task1() -> ! { worker(1) }
extern "efiapi" fn task2() -> ! { worker(2) }

/// The caller owns a distinct lane and has disabled interrupts on this CPU.
/// No borrowed mutable context or stack is held across a switch.
pub unsafe fn run(index: usize, id: u8) -> bool {
    let Some(lane) = LANES.get(index) else { return false; };
    let flags: u64;
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    if flags & (1<<9)!=0 || cpu_id()!=id as usize || EXPECTED_MASK.load(Ordering::Acquire)&(1<<index)==0
        || lane.id.compare_exchange(0, id as usize+1, Ordering::AcqRel, Ordering::Acquire).is_err() { return false; }
    lane.current.store(NONE, Ordering::Relaxed);
    let entries: [extern "efiapi" fn() -> !; N] = [task0, task1, task2];
    for (i, entry) in entries.into_iter().enumerate() { thread::prepare(lane.context(i), lane.stack(i), entry); }
    let mut policy = Policy::new();
    let mut dispatched = 0;
    let mut exited = 0;
    let mut yielded = 0;
    while let Some(i) = policy.next() {
        if EXPECTED.get(dispatched)!=Some(&i) { return false; }
        let before = lane.counts[i].load(Ordering::Relaxed);
        lane.current.store(i, Ordering::Release);
        thread::switch(lane.dispatcher.get(), lane.context(i));
        let event = lane.event.swap(0, Ordering::AcqRel);
        lane.current.store(NONE, Ordering::Release);
        if cpu_id()!=id as usize || lane.counts[i].load(Ordering::Relaxed)!=before+1 || !policy.complete(i, event) { return false; }
        match event { YIELD => yielded+=1, EXIT => exited+=1, _ => return false }
        dispatched+=1;
    }
    if dispatched!=EXPECTED.len() || exited!=N || yielded!=5 || lane.probes.load(Ordering::Relaxed)!=yielded
        || (0..N).any(|i| lane.counts[i].load(Ordering::Relaxed)!=ROUNDS[i]) { return false; }
    lane.completed.store(dispatched, Ordering::Release);
    true
}
pub fn verify(index: usize, id: u8) -> bool {
    let Some(lane) = LANES.get(index) else { return false; };
    lane.id.load(Ordering::Acquire)==id as usize+1 && lane.completed.load(Ordering::Acquire)==EXPECTED.len()
        && lane.current.load(Ordering::Acquire)==NONE && lane.event.load(Ordering::Acquire)==0
}
pub fn all_arrived() -> bool { ARRIVED.load(Ordering::Acquire)==EXPECTED_MASK.load(Ordering::Acquire) }
