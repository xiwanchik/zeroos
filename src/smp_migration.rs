//! Bounded cooperative migration test. Contexts have one owner at a time.
//! All tasks start on BSP, suspend at an ABI boundary, and are then balanced.
use core::{arch::asm, cell::UnsafeCell, ptr::{addr_of, addr_of_mut, read_volatile, write_volatile}, sync::atomic::{AtomicUsize, Ordering}};
use crate::{smp::MAX_CPUS, thread::{self, Context, Stack}, timer};
const TASKS: usize = 2 * MAX_CPUS;
const NONE: usize = usize::MAX;
struct Task {
    context: UnsafeCell<Context>, stack: UnsafeCell<Stack>,
    phase: AtomicUsize, target: AtomicUsize, start: AtomicUsize, end: AtomicUsize, probe: AtomicUsize,
}
// BSP initializes all tasks and publishes suspended contexts; each is then
// acquired by exactly one destination CPU. No mutable Rust borrow spans switch.
unsafe impl Sync for Task {}
impl Task {
    const fn new() -> Self { Self { context: UnsafeCell::new(Context::ZERO), stack: UnsafeCell::new(Stack::ZERO), phase: AtomicUsize::new(0), target: AtomicUsize::new(NONE), start: AtomicUsize::new(NONE), end: AtomicUsize::new(NONE), probe: AtomicUsize::new(0) } }
}
struct Lane { dispatcher: UnsafeCell<Context>, id: AtomicUsize, current: AtomicUsize, done: AtomicUsize }
unsafe impl Sync for Lane {}
impl Lane { const fn new() -> Self { Self { dispatcher: UnsafeCell::new(Context::ZERO), id: AtomicUsize::new(NONE), current: AtomicUsize::new(NONE), done: AtomicUsize::new(0) } } }
static POOL: [Task; TASKS] = [const { Task::new() }; TASKS];
static LANES: [Lane; MAX_CPUS] = [const { Lane::new() }; MAX_CPUS];
static COUNT: AtomicUsize = AtomicUsize::new(0);
fn cpu_id() -> usize { unsafe { let base = read_volatile(addr_of!(timer::MMIO_BASE)); (read_volatile((base + 0x20) as *const u32) >> 24) as usize } }
fn irq_off() -> bool { let flags: u64; unsafe { asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags)); } flags & (1 << 9) == 0 }
fn lane_now() -> Option<(usize, &'static Lane)> { let id=cpu_id(); LANES.iter().enumerate().find(|(_,l)| l.id.load(Ordering::Acquire)==id) }
fn on_stack(task: &Task, ptr: *const u64) -> bool {
    let base=task.stack.get() as usize; let sp: usize;
    unsafe { asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags)); }
    let addr=ptr as usize;
    addr>=base && addr<=base+thread::STACK_BYTES-8 && sp>=base && sp<base+thread::STACK_BYTES
}
fn park() -> ! { loop { unsafe { asm!("cli", "hlt", options(nostack)); } } }
fn finish(task: &Task, lane: &Lane, ok: bool) -> ! {
    task.phase.store(if ok { 4 } else { 5 }, Ordering::Release);
    unsafe { thread::switch(task.context.get(), lane.dispatcher.get()); }
    park()
}
extern "efiapi" fn worker() -> ! {
    let Some((index, initial))=lane_now() else { park(); };
    let n=initial.current.load(Ordering::Acquire);
    let Some(task)=POOL.get(n) else { park(); };
    let mut local=0u64; let ptr=addr_of_mut!(local);
    let tag=0x5aab_1234_5678_0000u64 | n as u64;
    unsafe { write_volatile(ptr,tag); }
    if index!=0 || !irq_off() || !on_stack(task,ptr) || task.phase.load(Ordering::Acquire)!=1 { finish(task,initial,false); }
    task.start.store(cpu_id(),Ordering::Relaxed);
    task.phase.store(2,Ordering::Release);
    // The BSP will publish the fully saved context only AFTER this switch returns.
    let probe=unsafe { thread::probe(task.context.get(),initial.dispatcher.get(),tag) };
    // Do not reuse the original CPU's dispatcher after migration.
    let Some((destination,lane))=lane_now() else { park(); };
    let ok=probe==1 && irq_off() && on_stack(task,ptr) && unsafe { read_volatile(ptr) }==tag
        && task.phase.load(Ordering::Acquire)==3 && task.target.load(Ordering::Acquire)==destination
        && lane.current.load(Ordering::Acquire)==n;
    task.end.store(cpu_id(),Ordering::Relaxed);
    task.probe.store(probe as usize,Ordering::Relaxed);
    finish(task,lane,ok)
}
// Run on BSP before issuing any migration command to APs.
pub unsafe fn prepare(cpus: usize, bsp: u8) -> bool {
    if !(1..=MAX_CPUS).contains(&cpus) || !irq_off() || cpu_id()!=bsp as usize || COUNT.compare_exchange(0,cpus*2,Ordering::AcqRel,Ordering::Acquire).is_err() { return false; }
    let lane=&LANES[0]; lane.id.store(bsp as usize,Ordering::Release);
    for (n,task) in POOL[..cpus*2].iter().enumerate() {
        thread::prepare(task.context.get(),task.stack.get(),worker);
        task.phase.store(1,Ordering::Release); lane.current.store(n,Ordering::Release);
        thread::switch(lane.dispatcher.get(),task.context.get());
        if task.phase.load(Ordering::Acquire)!=2 || task.start.load(Ordering::Relaxed)!=bsp as usize { return false; }
        lane.current.store(NONE,Ordering::Release);
    }
    // All tasks originally on BSP; assign each suspended task to the least
    // loaded destination. Ties use CPU index for reproducible test results.
    let mut loads=[0usize; MAX_CPUS];
    for task in &POOL[..cpus*2] {
        let mut dest=0;
        for i in 1..cpus { if loads[i]<loads[dest] { dest=i; } }
        loads[dest]+=1; task.target.store(dest,Ordering::Release);
    }
    loads[..cpus].iter().all(|&n| n==2)
}
pub unsafe fn run(index: usize, id: u8) -> bool {
    let count=COUNT.load(Ordering::Acquire);
    if count==0 || index>=count/2 || !irq_off() || cpu_id()!=id as usize { return false; }
    let lane=&LANES[index];
    if index==0 { if lane.id.load(Ordering::Acquire)!=id as usize { return false; } }
    else if lane.id.compare_exchange(NONE,id as usize,Ordering::AcqRel,Ordering::Acquire).is_err() { return false; }
    let mut done=0;
    for (n,task) in POOL[..count].iter().enumerate() {
        if task.target.load(Ordering::Acquire)!=index { continue; }
        if task.phase.compare_exchange(2,3,Ordering::AcqRel,Ordering::Acquire).is_err() { return false; }
        lane.current.store(n,Ordering::Release);
        thread::switch(lane.dispatcher.get(),task.context.get());
        lane.current.store(NONE,Ordering::Release);
        if task.phase.load(Ordering::Acquire)!=4 || task.end.load(Ordering::Relaxed)!=id as usize || task.probe.load(Ordering::Relaxed)!=1 { return false; }
        done+=1;
    }
    lane.done.store(done,Ordering::Release); done==2
}
pub fn verify(index: usize,id: u8) -> bool {
    LANES.get(index).is_some_and(|lane| lane.id.load(Ordering::Acquire)==id as usize && lane.done.load(Ordering::Acquire)==2 && lane.current.load(Ordering::Acquire)==NONE)
}
pub fn totals(cpus: usize,bsp: u8) -> Option<(usize,usize)> {
    let count=COUNT.load(Ordering::Acquire);
    if count!=cpus*2 { return None; }
    let mut migrated=0;
    for task in &POOL[..count] {
        let dest=task.target.load(Ordering::Acquire);
        if dest>=cpus || task.phase.load(Ordering::Acquire)!=4 || task.start.load(Ordering::Relaxed)!=bsp as usize
            || task.end.load(Ordering::Relaxed)!=LANES[dest].id.load(Ordering::Acquire) || task.probe.load(Ordering::Relaxed)!=1 { return None; }
        if task.end.load(Ordering::Relaxed)!=bsp as usize { migrated+=1; }
    }
    (migrated==2*(cpus-1)).then_some((count,migrated))
}
