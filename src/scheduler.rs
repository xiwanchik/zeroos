//! Shared cooperative weighted round-robin policy and BSP-only regression test.
//! The dispatcher owns all policy state on its stack. Workers only publish a
//! yield/exit event, and never hold a Rust reference across a context switch.
use core::{ptr::{addr_of_mut, read_volatile, write_volatile}, sync::atomic::{AtomicUsize, Ordering}};
use crate::{serial, thread::{self, Context, Stack}};

pub(crate) const N: usize = 3;
pub(crate) const NONE: usize = N;
pub(crate) const YIELD: usize = 1;
pub(crate) const EXIT: usize = 2;
const WEIGHTS: [u8; N] = [2, 1, 1];
pub(crate) const ROUNDS: [usize; N] = [4, 2, 2];
pub(crate) const EXPECTED: [usize; 8] = [0, 1, 2, 0, 1, 2, 0, 0];
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Ready, Running, Finished }
struct Task { state: State, weight: u8, credit: u8 }
pub(crate) struct Policy { tasks: [Task; N], cursor: usize }
impl Policy {
    pub(crate) fn new() -> Self {
        Self { tasks: core::array::from_fn(|i| Task { state: State::Ready, weight: WEIGHTS[i], credit: WEIGHTS[i] }), cursor: 0 }
    }
    pub(crate) fn next(&mut self) -> Option<usize> {
        if !self.tasks.iter().any(|t| t.state == State::Ready) { return None; }
        if !self.tasks.iter().any(|t| t.state == State::Ready && t.credit > 0) {
            for t in &mut self.tasks { if t.state == State::Ready { t.credit = t.weight; } }
        }
        for offset in 0..N {
            let i = (self.cursor + offset) % N;
            let t = &mut self.tasks[i];
            if t.state == State::Ready && t.credit > 0 {
                t.credit -= 1;
                t.state = State::Running;
                self.cursor = (i + 1) % N;
                return Some(i);
            }
        }
        None
    }
    pub(crate) fn complete(&mut self, i: usize, event: usize) -> bool {
        if self.tasks[i].state != State::Running { return false; }
        self.tasks[i].state = match event { YIELD => State::Ready, EXIT => State::Finished, _ => return false };
        true
    }
}

static mut DISPATCHER: Context = Context::ZERO;
static mut CONTEXTS: [Context; N] = [Context::ZERO, Context::ZERO, Context::ZERO];
static mut STACKS: [Stack; N] = [Stack::ZERO, Stack::ZERO, Stack::ZERO];
static CURRENT: AtomicUsize = AtomicUsize::new(NONE);
static EVENT: AtomicUsize = AtomicUsize::new(0);
static COUNTS: [AtomicUsize; N] = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];

fn require(ok: bool) { if !ok { serial::line("SCHED_SELF_TEST_FAILED"); crate::halt(); } }
fn context(i: usize) -> *mut Context { unsafe { addr_of_mut!(CONTEXTS).cast::<Context>().add(i) } }
fn stack(i: usize) -> *mut Stack { unsafe { addr_of_mut!(STACKS).cast::<Stack>().add(i) } }
fn handoff(i: usize, event: usize) {
    require(CURRENT.load(Ordering::SeqCst) == i);
    require(EVENT.compare_exchange(0, event, Ordering::SeqCst, Ordering::SeqCst).is_ok());
    unsafe { thread::switch(context(i), addr_of_mut!(DISPATCHER)); }
    require(event == YIELD && CURRENT.load(Ordering::SeqCst) == i && EVENT.load(Ordering::SeqCst) == 0);
}
fn worker(i: usize) -> ! {
    let mut local = 0u64;
    let p = addr_of_mut!(local);
    let base = stack(i) as usize;
    require((p as usize) >= base && (p as usize) <= base + thread::STACK_BYTES - 8);
    let tag = 0x55aa_0123_4567_0000u64 | i as u64;
    unsafe { write_volatile(p, tag); }
    for round in 0..ROUNDS[i] {
        require(CURRENT.load(Ordering::SeqCst) == i);
        require(unsafe { read_volatile(p) } == tag + round as u64);
        require(COUNTS[i].fetch_add(1, Ordering::SeqCst) == round);
        unsafe { write_volatile(p, tag + round as u64 + 1); }
        if round + 1 == ROUNDS[i] { handoff(i, EXIT); require(false); crate::halt(); }
        handoff(i, YIELD);
    }
    crate::halt()
}
extern "efiapi" fn task0() -> ! { worker(0) }
extern "efiapi" fn task1() -> ! { worker(1) }
extern "efiapi" fn task2() -> ! { worker(2) }

/// One-shot test after the cooperative context switch self-test. IF=0.
/// No borrowed task state crosses the switch; finished tasks never resume.
pub unsafe fn self_test() -> bool {
    let mut policy = Policy::new();
    let entries: [extern "efiapi" fn() -> !; N] = [task0, task1, task2];
    for (i, entry) in entries.into_iter().enumerate() {
        COUNTS[i].store(0, Ordering::SeqCst);
        thread::prepare(context(i), stack(i), entry);
    }
    let mut trace = [NONE; EXPECTED.len()];
    let mut dispatched = 0;
    let mut exited = 0;
    let mut yielded = 0;
    while let Some(i) = policy.next() {
        if dispatched == trace.len() || !crate::cpu::on_boot_stack() { return false; }
        trace[dispatched] = i;
        dispatched += 1;
        CURRENT.store(i, Ordering::SeqCst);
        EVENT.store(0, Ordering::SeqCst);
        let count_before = COUNTS[i].load(Ordering::SeqCst);
        thread::switch(addr_of_mut!(DISPATCHER), context(i));
        if !crate::cpu::on_boot_stack() || COUNTS[i].load(Ordering::SeqCst) != count_before + 1 { return false; }
        let event = EVENT.swap(0, Ordering::SeqCst);
        CURRENT.store(NONE, Ordering::SeqCst);
        if !policy.complete(i, event) { return false; }
        match event { YIELD => yielded += 1, EXIT => exited += 1, _ => return false }
        if dispatched == 4 {
            if COUNTS[0].load(Ordering::SeqCst) != 2 || COUNTS[1].load(Ordering::SeqCst) != 1 || COUNTS[2].load(Ordering::SeqCst) != 1 { return false; }
            serial::line("SCHED_WEIGHT_SELF_TEST_OK");
        }
    }
    if trace != EXPECTED || dispatched != 8 { return false; }
    serial::line("SCHED_ORDER_SELF_TEST_OK");
    if exited != N || yielded != 5 || policy.tasks.iter().any(|t| t.state != State::Finished) { return false; }
    for i in 0..N { if COUNTS[i].load(Ordering::SeqCst) != ROUNDS[i] { return false; } }
    serial::line("SCHED_LIFECYCLE_SELF_TEST_OK");
    if policy.next().is_some() || CURRENT.load(Ordering::SeqCst) != NONE || !crate::cpu::on_boot_stack() { return false; }
    serial::line("SCHED_EMPTY_SELF_TEST_OK");
    serial::line("SCHED DISPATCHES: 8");
    serial::line("SCHED_SELF_TEST_OK");
    true
}
