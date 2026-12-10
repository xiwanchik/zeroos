//! Bounded per-CPU asynchronous preemption test, xAPIC/QEMU only.
//! Original CPU-local regression plus bounded weighted migration of IRQ-saved contexts.
use core::{arch::{asm, naked_asm}, cell::UnsafeCell, mem::offset_of, sync::atomic::{AtomicU64, Ordering}};
use crate::{smp::MAX_CPUS, timer};
const STACK_BYTES: usize = 32 * 1024;
#[repr(C, align(16))]
struct Stack([u8; STACK_BYTES]);
#[repr(C, align(16))]
struct Fx([u8; 512]);
#[repr(C, align(64))]
struct Lane {
    current: AtomicU64, count: AtomicU64, done: AtomicU64, failed: AtomicU64,
    work_a: AtomicU64, work_b: AtomicU64,
    saved: UnsafeCell<[u64; 3]>, last: UnsafeCell<[u64; 3]>, slices: UnsafeCell<[u64; 3]>,
    mode: AtomicU64,
    fx: UnsafeCell<[Fx; 3]>, stacks: UnsafeCell<[Stack; 2]>,
    verified: AtomicU64, owner: AtomicU64, error: AtomicU64,
    first_stall: AtomicU64, // first zero-progress IRQ ordinal and worker (low byte)
    quantum: AtomicU64, armed_tsc: AtomicU64, armed_pending: AtomicU64,
    stall_elapsed: AtomicU64, stall_pending: AtomicU64,
}
// All non-atomic fields are touched only on the owning CPU, with IF=0 or in its IRQ.
unsafe impl Sync for Lane {}
impl Lane {
    const fn new() -> Self { Self {
        current: AtomicU64::new(0), count: AtomicU64::new(0), done: AtomicU64::new(0), failed: AtomicU64::new(0),
        work_a: AtomicU64::new(0), work_b: AtomicU64::new(0), saved: UnsafeCell::new([0;3]),
        last: UnsafeCell::new([0;3]), slices: UnsafeCell::new([0;3]), mode: AtomicU64::new(0), fx: UnsafeCell::new([const { Fx([0;512]) };3]),
        stacks: UnsafeCell::new([const { Stack([0;STACK_BYTES]) };2]), verified: AtomicU64::new(0), owner: AtomicU64::new(0), error: AtomicU64::new(0), first_stall: AtomicU64::new(0),
        quantum: AtomicU64::new(0), armed_tsc: AtomicU64::new(0), armed_pending: AtomicU64::new(0),
        stall_elapsed: AtomicU64::new(0), stall_pending: AtomicU64::new(0),
    } }
}
const _: () = {
    assert!(offset_of!(Lane, current)==0 && offset_of!(Lane, count)==8 && offset_of!(Lane, done)==16);
    assert!(offset_of!(Lane, failed)==24 && offset_of!(Lane, work_a)==32 && offset_of!(Lane, work_b)==40);
    assert!(offset_of!(Lane, saved)==48 && offset_of!(Lane, last)==72 && offset_of!(Lane, slices)==96 && offset_of!(Lane, mode)==120 && offset_of!(Lane, fx)==128);
};
static LANES: [Lane; MAX_CPUS] = [const { Lane::new() }; MAX_CPUS];
// A separate pool preserves the original one-shot test and its contexts.
static UNIFIED: [Lane; MAX_CPUS] = [const { Lane::new() }; MAX_CPUS];
static UNIFIED_COUNT: AtomicU64 = AtomicU64::new(0);
static UNIFIED_ARRIVED: AtomicU64 = AtomicU64::new(0);
static BY_ID: [AtomicU64;256] = [const { AtomicU64::new(0) };256];
static EXPECTED: AtomicU64 = AtomicU64::new(0);
static ARRIVED: AtomicU64 = AtomicU64::new(0);
pub fn configure(cpus: usize) -> bool {
    (1..=MAX_CPUS).contains(&cpus) && EXPECTED.compare_exchange(0,(1u64<<cpus)-1,Ordering::AcqRel,Ordering::Acquire).is_ok()
}
#[unsafe(naked)]
unsafe extern "efiapi" fn irq() {
    naked_asm!(
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        // xAPIC only. Find this CPU's lane without touching interrupted state.
        "mov rax, qword ptr [rip + {base}]", "mov edx, [rax + 0x20]", "shr edx, 24",
        // Stop counting before the context switch, especially in periodic
        // mode. Keep the hardware LVT mode intact. A free-running reload can
        // otherwise expire while the handler owns the CPU rather than a worker.
        "mov dword ptr [rax + 0x380], 0",
        "lea r15, [rip + {map}]", "mov r15, [r15 + rdx*8]", "test r15, r15", "jz 9f",
        "cmp qword ptr [r15 + {done}], 0", "jne 9f",
        "inc qword ptr [r15 + {count}]", "mov rbx, [r15 + {current}]",
        "lea rax, [r15 + {saved}]", "mov [rax + rbx*8], rsp",
        "lea rax, [r15 + {fx}]", "mov rcx, rbx", "shl rcx, 9", "fxsave64 [rax + rcx]",
        "test rbx, rbx", "jz 5f",
        "mov rdx, [r15 + {work_a}]", "cmp rbx, 1", "je 4f", "mov rdx, [r15 + {work_b}]",
        "4:", "lea rax, [r15 + {last}]", "cmp rdx, [rax + rbx*8]", "ja 6f",
        "lock or qword ptr [r15 + {failed}], 1",
        "cmp qword ptr [r15 + {stall}], 0", "jne 6f",
        "mov r8, [r15 + {count}]", "shl r8, 8", "or r8, rbx", "mov [r15 + {stall}], r8",
        // Preserve the work counter in RDX and the last-array address in RAX.
        "mov r9, rax", "mov r11, rdx", "rdtsc", "shl rdx, 32", "or rax, rdx",
        "sub rax, [r15 + {armed_tsc}]", "mov [r15 + {stall_elapsed}], rax",
        "mov r8, [r15 + {armed_pending}]", "mov [r15 + {stall_pending}], r8",
        "mov rax, r9", "mov rdx, r11",
        "6:", "mov [rax + rbx*8], rdx", "lea rax, [r15 + {slices}]", "inc qword ptr [rax + rbx*8]",
        "5:", "mov rdx, [r15 + {mode}]", "test rdx, rdx", "jz 10f",
        // Mode 1: suspend both fresh workers after one slice each. Mode 2:
        // resume the same saved workers with A:A:B:A:A:B weighted quanta.
        "cmp rdx, 1", "jne 11f", "cmp qword ptr [r15 + {count}], 3", "je 7f", "jmp 12f",
        "11:", "cmp qword ptr [r15 + {count}], 7", "je 7f", "mov ebx, 1",
        "cmp qword ptr [r15 + {count}], 3", "je 13f", "cmp qword ptr [r15 + {count}], 6", "jne 8f",
        "13:", "mov ebx, 2", "jmp 8f",
        "10:", "cmp qword ptr [r15 + {count}], 9", "je 7f", "12:",
        "mov ebx, 3", "sub rbx, [r15 + {current}]", "cmp ebx, 3", "jne 8f", "mov ebx, 1", "jmp 8f",
        // The timer is already stopped at IRQ entry, including final return.
        "7:", "xor ebx, ebx", "mov qword ptr [r15 + {done}], 1",
        "8:", "mov [r15 + {current}], rbx",
        "lea rax, [r15 + {fx}]", "mov rcx, rbx", "shl rcx, 9", "fxrstor64 [rax + rcx]",
        "lea rax, [r15 + {saved}]", "mov rsp, [rax + rbx*8]",
        // Acknowledge after saving/restoring the complete context. Give
        // every selected worker a fresh calibrated interval; periodic LVT
        // mode remains periodic, weighted modes remain one-shot. No rearm
        // for the dispatcher, and no retry of a zero-progress slice.
        "mov r10, qword ptr [rip + {base}]", "mov dword ptr [r10 + 0xb0], 0",
        "test rbx, rbx", "jz 16f",
        // Observe an already queued timer vector (0x40 => IRR2 bit 0)
        // before arming. This is diagnostic only; never skip or retry a slice.
        "mov eax, [r10 + 0x220]", "and eax, 1", "mov [r15 + {armed_pending}], rax",
        "rdtsc", "shl rdx, 32", "or rax, rdx", "mov [r15 + {armed_tsc}], rax",
        "mov eax, dword ptr [r15 + {quantum}]",
        "mov dword ptr [r10 + 0x380], eax", "jmp 16f",
        // Unmapped/completed lane: acknowledge the real IRQ but do not
        // mutate the saved state or restart the local timer.
        "9:", "mov r10, qword ptr [rip + {base}]", "mov dword ptr [r10 + 0xb0], 0",
        "16:", "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        base = sym timer::MMIO_BASE, map = sym BY_ID,
        quantum = const offset_of!(Lane, quantum), armed_tsc = const offset_of!(Lane, armed_tsc), armed_pending = const offset_of!(Lane, armed_pending),
        stall_elapsed = const offset_of!(Lane, stall_elapsed), stall_pending = const offset_of!(Lane, stall_pending),
        done = const offset_of!(Lane, done), count = const offset_of!(Lane, count), current = const offset_of!(Lane, current),
        saved = const offset_of!(Lane, saved), fx = const offset_of!(Lane, fx), work_a = const offset_of!(Lane, work_a), work_b = const offset_of!(Lane, work_b),
        mode = const offset_of!(Lane, mode), last = const offset_of!(Lane, last), failed = const offset_of!(Lane, failed), slices = const offset_of!(Lane, slices), stall = const offset_of!(Lane, first_stall),
    );
}
macro_rules! worker {
    ($name:ident, $tag:expr, $mxcsr:expr, $work:ident) => {
        #[unsafe(naked)]
        unsafe extern "efiapi" fn $name() -> ! {
            naked_asm!(
                "sub rsp, 32", "mov [rsp + 16], rax", "mov dword ptr [rsp], {mxcsr}", "ldmxcsr [rsp]",
                "mov eax, {tag}", "mov rcx, rax", "mov rdx, rax", "mov rbx, rax", "mov rbp, rax", "mov rsi, rax", "mov rdi, rax",
                "mov r8, rax", "mov r9, rax", "mov r10, rax", "mov r11, rax", "mov r12, rax", "mov r13, rax", "mov r14, rax", "mov r15, rax",
                "movq xmm0, rax", "movq xmm15, rax", "mov [rsp + 8], rax",
                "2:",
                "cmp rax, {tag}", "jne 3f", "cmp rcx, {tag}", "jne 3f", "cmp rdx, {tag}", "jne 3f",
                "cmp rbx, {tag}", "jne 3f", "cmp rbp, {tag}", "jne 3f", "cmp rsi, {tag}", "jne 3f", "cmp rdi, {tag}", "jne 3f",
                "cmp r8, {tag}", "jne 3f", "cmp r9, {tag}", "jne 3f", "cmp r10, {tag}", "jne 3f", "cmp r11, {tag}", "jne 3f",
                "cmp r12, {tag}", "jne 3f", "cmp r13, {tag}", "jne 3f", "cmp r14, {tag}", "jne 3f", "cmp r15, {tag}", "jne 3f",
                "movq rax, xmm0", "cmp rax, {tag}", "jne 3f", "movq rax, xmm15", "cmp rax, {tag}", "jne 3f",
                "stmxcsr [rsp + 4]", "cmp dword ptr [rsp + 4], {mxcsr}", "jne 3f",
                "cmp qword ptr [rsp + 8], {tag}", "jne 3f",
                "mov rax, [rsp + 16]", "lock inc qword ptr [rax + {work}]", "mov eax, {tag}", "jmp 2b",
                "3:", "mov rax, [rsp + 16]", "lock or qword ptr [rax + {failed}], 2", "4:", "pause", "jmp 4b",
                tag = const $tag, mxcsr = const $mxcsr, work = const offset_of!(Lane, $work), failed = const offset_of!(Lane, failed),
            );
        }
    };
}
worker!(worker_a, 0x13572468, 0x1f80, work_a);
worker!(worker_b, 0x24681357, 0x3f80, work_b);


unsafe fn prepare(lane: &Lane, task: usize, entry: unsafe extern "efiapi" fn() -> !) {
    let top = lane.stacks.get().cast::<Stack>().add(task-1).cast::<u8>().add(STACK_BYTES) as u64;
    let sp = (top-160) as *mut u64;
    for i in 0..15 { sp.add(i).write(0); }
    sp.add(14).write(lane as *const Lane as u64); // initial RAX: worker's lane pointer
    sp.add(15).write(entry as usize as u64);
    sp.add(16).write(0x08); sp.add(17).write(0x202); sp.add(18).write(top); sp.add(19).write(0x10);
    lane.saved.get().cast::<u64>().add(task).write(sp as u64);
    asm!("fxsave64 [{}]", in(reg) lane.fx.get().cast::<Fx>().add(task), options(nostack, preserves_flags));
}
pub unsafe fn run(index: usize, id: u8) -> bool {
    let Some(lane) = LANES.get(index) else { return false; };
    let flags: u64;
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    let mask = EXPECTED.load(Ordering::Acquire);
    let rate = timer::calibrated_tsc_rate();
    if flags & 0x200 != 0 || rate == 0 || mask & (1<<index) == 0 || timer::MMIO_BASE == 0
        || (core::arch::x86_64::__cpuid(1).ebx >> 24) as u8 != id
        || BY_ID[id as usize].compare_exchange(0,lane as *const Lane as u64,Ordering::AcqRel,Ordering::Acquire).is_err() { lane.error.store(1,Ordering::Release); return false; }
    prepare(lane,1,worker_a); prepare(lane,2,worker_b);
    if ARRIVED.fetch_or(1<<index,Ordering::AcqRel) & (1<<index) != 0 { lane.error.store(2,Ordering::Release); return false; }
    let start = timer::tsc();
    while ARRIVED.load(Ordering::Acquire) != mask {
        if timer::tsc().wrapping_sub(start) > rate.saturating_mul(3) { lane.error.store(3,Ordering::Release); return false; }
        core::hint::spin_loop();
    }
    let before: u64;
    asm!("mov {}, rsp", out(reg) before, options(nomem, nostack, preserves_flags));
    // Give the periodic diagnostic workload 20ms instead of 10ms on
    // oversubscribed TCG runners; keep the exact nine IRQs, 4+4 positive
    // worker slices, register/FX checks and original three-second deadline.
    let Some(quantum)=timer::CAL_RELOAD.checked_mul(2).filter(|&n|n!=0) else {lane.error.store(4,Ordering::Release);return false;};
    lane.quantum.store(u64::from(quantum),Ordering::Relaxed);
    if !timer::start_smp_preempt(index, irq,quantum) { lane.error.store(4,Ordering::Release); return false; }
    let start = timer::tsc();
    asm!("sti", options(nostack));
    while lane.done.load(Ordering::Acquire) == 0 {
        if timer::tsc().wrapping_sub(start) > rate.saturating_mul(3) { break; }
        core::hint::spin_loop();
    }
    asm!("cli", options(nostack));
    timer::stop_smp_preempt(index);
    let after: u64;
    asm!("mov {}, rsp", out(reg) after, options(nomem, nostack, preserves_flags));
    let ok = before == after && lane.done.load(Ordering::Acquire)==1 && lane.count.load(Ordering::Acquire)==9
        && lane.current.load(Ordering::Acquire)==0 && lane.failed.load(Ordering::Acquire)==0
        && core::ptr::read_volatile(lane.slices.get())==[0,4,4]
        && lane.work_a.load(Ordering::Acquire)>0 && lane.work_b.load(Ordering::Acquire)>0;
    if ok { lane.verified.store(1,Ordering::Release); }
    else {
        // Read private saved state only on its owner after stopping timer.
        let mut detail=0x2000u64;
        if before!=after {detail|=1;}
        if lane.done.load(Ordering::Acquire)!=1 {detail|=2;}
        if lane.count.load(Ordering::Acquire)!=9 {detail|=4;}
        if lane.current.load(Ordering::Acquire)!=0 {detail|=8;}
        if lane.failed.load(Ordering::Acquire)!=0 {detail|=16;}
        if core::ptr::read_volatile(lane.slices.get())!=[0,4,4] {detail|=32;}
        if lane.work_a.load(Ordering::Acquire)==0 {detail|=64;}
        if lane.work_b.load(Ordering::Acquire)==0 {detail|=128;}
        lane.error.store(detail,Ordering::Release);
    }
    ok
}
// Failure-only observations of atomic fields; no cross-CPU saved-state read.
pub(crate) fn preempt_error(index:usize)->[u64;11] {
    LANES.get(index).map_or([0;11],|lane|[
        lane.error.load(Ordering::Acquire),
        lane.count.load(Ordering::Acquire),
        lane.current.load(Ordering::Acquire),
        lane.done.load(Ordering::Acquire),
        lane.failed.load(Ordering::Acquire),
        lane.work_a.load(Ordering::Acquire),
        lane.work_b.load(Ordering::Acquire),
        lane.first_stall.load(Ordering::Acquire),
        lane.quantum.load(Ordering::Acquire),
        lane.stall_elapsed.load(Ordering::Acquire),
        lane.stall_pending.load(Ordering::Acquire),
    ])
}
pub fn verify(index: usize, id: u8) -> Option<(u64,u64,u64)> {
    let lane = LANES.get(index)?;
    if BY_ID[id as usize].load(Ordering::Acquire)!=lane as *const Lane as u64 || lane.verified.load(Ordering::Acquire)!=1 { return None; }
    Some((lane.count.load(Ordering::Acquire),lane.work_a.load(Ordering::Acquire),lane.work_b.load(Ordering::Acquire)))
}

// Called with IF=0, exclusive ownership of lane, and a stopped local timer.
// A saved worker never holds Rust references across this transfer; only the
// naked register-checking workers migrate. Their original stacks and FX images
// stay in the same lane. Slot zero is the *local* dispatcher, saved anew.
unsafe fn interval(lane: &Lane, index: usize, id: u8, mode: u64) -> bool {
    let flags: u64;
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    let rate = timer::calibrated_tsc_rate();
    if flags & 0x200 != 0 || rate == 0 || timer::MMIO_BASE == 0
        || (core::arch::x86_64::__cpuid(1).ebx >> 24) as u8 != id {
        lane.error.store(100,Ordering::Release); return false;
    }
    // Drain any pending interrupt from the previous, stopped timer using its
    // previous handler and mapping. No new lane is visible at this point.
    asm!("sti", "nop", "cli", options(nostack));
    let a0=lane.work_a.load(Ordering::Acquire);
    let b0=lane.work_b.load(Ordering::Acquire);
    lane.current.store(0,Ordering::Relaxed);
    lane.count.store(0,Ordering::Relaxed);
    lane.done.store(0,Ordering::Relaxed);
    lane.mode.store(mode,Ordering::Relaxed);
    lane.quantum.store(u64::from(timer::CAL_RELOAD),Ordering::Relaxed);
    lane.owner.store(id as u64+1,Ordering::Relaxed);
    lane.slices.get().write([0;3]);
    BY_ID[id as usize].store(lane as *const Lane as u64,Ordering::Release);
    let before: u64;
    asm!("mov {}, rsp", out(reg) before, options(nomem, nostack, preserves_flags));
    // Weighted migration retains the original calibrated 10ms quantum;
    // arm exactly once per selected worker. A periodic tick queued during
    // the switch can otherwise preempt that worker before any progress.
    let armed=if index==0 {timer::start_user_slice(irq)} else {timer::start_ap_user_slice(index,irq)};
    if !armed {
        BY_ID[id as usize].store(0,Ordering::Release);
        lane.error.store(101,Ordering::Release); return false;
    }
    let start=timer::tsc();
    asm!("sti", options(nostack));
    while lane.done.load(Ordering::Acquire)==0 {
        if timer::tsc().wrapping_sub(start)>rate.saturating_mul(3) { break; }
        core::hint::spin_loop();
    }
    asm!("cli", options(nostack));
    timer::stop_smp_preempt(index);
    // In particular, BSP must not retain an IRQ mapping to a lane that an AP
    // will acquire after this interval returns.
    BY_ID[id as usize].store(0,Ordering::Release);
    let after: u64;
    asm!("mov {}, rsp", out(reg) after, options(nomem, nostack, preserves_flags));
    let (irqs,slices)=if mode==1 {(3,[0,1,1])} else {(7,[0,4,2])};
    let ok=before==after && lane.done.load(Ordering::Acquire)==1 && lane.count.load(Ordering::Acquire)==irqs
        && lane.current.load(Ordering::Acquire)==0 && lane.failed.load(Ordering::Acquire)==0
        && core::ptr::read_volatile(lane.slices.get())==slices
        && lane.work_a.load(Ordering::Acquire)>a0 && lane.work_b.load(Ordering::Acquire)>b0;
    if !ok {
        // Only owner CPU with IF=0 and stopped timer reads its saved state.
        let mut mask=0x1000u64;
        if before!=after {mask|=1;}
        if lane.done.load(Ordering::Acquire)!=1 {mask|=2;}
        if lane.count.load(Ordering::Acquire)!=irqs {mask|=4;}
        if lane.current.load(Ordering::Acquire)!=0 {mask|=8;}
        if lane.failed.load(Ordering::Acquire)!=0 {mask|=16;}
        if core::ptr::read_volatile(lane.slices.get())!=slices {mask|=32;}
        if lane.work_a.load(Ordering::Acquire)<=a0 {mask|=64;}
        if lane.work_b.load(Ordering::Acquire)<=b0 {mask|=128;}
        lane.error.store(mask,Ordering::Release);
    }
    ok
}

/// Prime all pairs on BSP: both workers are stopped by an actual IRQ, not yield.
/// Only after returning to the dispatcher do we publish the suspended contexts.
pub unsafe fn prime_unified(cpus: usize, bsp: u8) -> bool {
    if !(1..=MAX_CPUS).contains(&cpus) || UNIFIED_COUNT.load(Ordering::Acquire)!=0 {return false;}
    for lane in &UNIFIED[..cpus] {
        prepare(lane,1,worker_a); prepare(lane,2,worker_b);
        if !interval(lane,0,bsp,1) {return false;}
        lane.verified.store(1,Ordering::Release);
    }
    UNIFIED_COUNT.store(cpus as u64,Ordering::Release);
    true
}
/// Assign one ready pair to each CPU. Acquire its saved IRQ contexts once.
pub unsafe fn run_unified(index: usize,id: u8) -> bool {
    let count=UNIFIED_COUNT.load(Ordering::Acquire) as usize;
    if index>=count || count>MAX_CPUS {return false;}
    let lane=&UNIFIED[index];
    if lane.verified.compare_exchange(1,3,Ordering::AcqRel,Ordering::Acquire).is_err(){lane.error.store(201,Ordering::Release);return false;}
    let mask=(1u64<<count)-1;
    if UNIFIED_ARRIVED.fetch_or(1<<index,Ordering::AcqRel)&(1<<index)!=0{lane.error.store(202,Ordering::Release);return false;}
    let rate=timer::calibrated_tsc_rate(); let start=timer::tsc();
    if rate==0{lane.error.store(203,Ordering::Release);return false;}
    while UNIFIED_ARRIVED.load(Ordering::Acquire)!=mask {
        if timer::tsc().wrapping_sub(start)>rate.saturating_mul(3){lane.error.store(204,Ordering::Release);return false;}
        core::hint::spin_loop();
    }
    if !interval(lane,index,id,2){return false;}
    lane.verified.store(2,Ordering::Release); true
}
pub(crate) fn unified_error(index:usize)->(u64,u64) {
    UNIFIED.get(index).map_or((0,0),|lane|(
        lane.error.load(Ordering::Acquire),lane.failed.load(Ordering::Acquire)
    ))
}
pub fn verify_unified(index: usize,id:u8)->bool {
    UNIFIED.get(index).is_some_and(|lane|lane.verified.load(Ordering::Acquire)==2
        && lane.owner.load(Ordering::Acquire)==id as u64+1 && lane.count.load(Ordering::Acquire)==7)
}
