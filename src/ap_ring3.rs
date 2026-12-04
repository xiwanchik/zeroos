//! Bounded CPU-pinned AP FIFO with live publication and CPL3 entry/return. BSP owns allocation; AP owns its gate,
//! CR3, entry stack and exit record. No BSP syscall globals or device access.
//! First two jobs alternate timer quanta with independent saved contexts.
use core::{arch::{asm, naked_asm, x86_64::__cpuid}, ptr::{addr_of_mut, read_volatile}, sync::atomic::{AtomicU64, AtomicUsize, Ordering}};
use crate::{cpu, paging, smp::MAX_CPUS, allocator::Frames};

// mov rax,r9; xor rax,0x12345678; mov [rsp-8],rax; int 0x80; ud2.
const PAYLOAD: &[u8] = &[0x4c,0x89,0xc8,0x48,0x35,0x78,0x56,0x34,0x12,0x48,0x89,0x44,0x24,0xf8,0xcd,0x80,0x0f,0x0b];
const EXIT_OFFSET: u64 = 16;
// Assembled bounded register/SSE probe; flag and counter live in its private stack.
const SLICE_PAYLOAD: &[u8] = &[0x4d,0x89,0xca,0x66,0x49,0x0f,0x6e,0xc1,0x66,0x4d,0x0f,0x6e,0xf9,0x4d,0x39,0xd1,0x75,0x36,0x66,0x48,0x0f,0x7e,0xc0,0x4c,0x39,0xc8,0x75,0x2c,0x66,0x4c,0x0f,0x7e,0xf8,0x4c,0x39,0xc8,0x75,0x22,0x48,0xff,0x44,0x24,0xe8,0x48,0x83,0x7c,0x24,0xf0,0x00,0x74,0xda,0x48,0xff,0x44,0x24,0xe8,0x4c,0x89,0xc8,0x48,0x35,0x78,0x56,0x34,0x12,0x48,0x89,0x44,0x24,0xf8,0xcd,0x80,0x0f,0x0b];
const SLICE_EXIT_OFFSET: u64 = 0x48;
const SLICE_FRAME_BYTES: u64 = 512 + 15*8 + 5*8;
const MAGIC: u64 = 0x12345678;
struct Job { root: AtomicU64, entry: AtomicU64, stack: AtomicU64, seed: AtomicU64, slices: AtomicUsize }
impl Job { const fn new() -> Self { Self { root: AtomicU64::new(0), entry: AtomicU64::new(0), stack: AtomicU64::new(0), seed: AtomicU64::new(0), slices: AtomicUsize::new(0) } } }
pub(crate) const QUEUE_DEPTH: usize = 3;
// One fixed-capacity FIFO per AP. BSP alone publishes tail and resets an empty
// batch; the owning AP alone advances head until its mailbox acknowledgement.
// Unpublished slots can be filled while the AP is draining. No slot reuse
// until acknowledgement and reclamation of the entire bounded batch.
struct Queue {
    jobs: [Job; QUEUE_DEPTH],
    head: AtomicUsize,
    tail: AtomicUsize,
    waiting: AtomicUsize, // AP publishes next unpublished position + 1; zero otherwise
    trace: AtomicUsize, // owner AP records successful dispatch order
}
impl Queue {
    const fn new() -> Self { Self { jobs: [const { Job::new() }; QUEUE_DEPTH],
        head: AtomicUsize::new(0), tail: AtomicUsize::new(0), waiting: AtomicUsize::new(0), trace: AtomicUsize::new(0) } }
}
static QUEUES: [Queue; MAX_CPUS-1] = [const { Queue::new() }; MAX_CPUS-1];
// APIC-ID indexed, exactly 64 bytes per record. Each AP is the sole writer.
#[repr(C, align(64))]
struct Exit([u64;8]);
static mut EXITS: [Exit;256] = [const { Exit([0;8]) };256];
const _: () = assert!(core::mem::size_of::<Exit>() == 64);

/// BSP alone prepares private address spaces. The tail release publishes
/// immutable mappings and arguments, including while the consumer is active.
/// No AP allocates frames or reuses slots.
pub(crate) unsafe fn prepare(frames: &mut Frames, slot: usize, position: usize, seed: u64) -> Option<paging::UserSpace> {
    let queue = QUEUES.get(slot)?;
    if queue.head.load(Ordering::Acquire)>position || queue.tail.load(Ordering::Acquire)!=position { return None; }
    let job = queue.jobs.get(position)?;
    if job.root.load(Ordering::Acquire)!=0 { return None; }
    let space = paging::process_space(frames,if position<2 { SLICE_PAYLOAD } else { PAYLOAD })?;
    job.slices.store(0,Ordering::Relaxed);
    job.entry.store(space.code,Ordering::Relaxed);
    job.stack.store(space.stack_top,Ordering::Relaxed);
    job.seed.store(seed,Ordering::Relaxed);
    job.root.store(space.root,Ordering::Relaxed);
    queue.tail.store(position+1,Ordering::Release);
    Some(space)
}
/// Observe a consumer that has already retired earlier work and is waiting
/// for this exact unpublished position. Only the BSP publishes tail.
pub(crate) fn awaiting(slot: usize, position: usize) -> bool {
    let Some(queue)=QUEUES.get(slot) else { return false; };
    position>0 && position<QUEUE_DEPTH
        && queue.waiting.load(Ordering::Acquire)==position+1
        && queue.head.load(Ordering::Acquire)==(if position==1 { 0 } else { position })
        && queue.tail.load(Ordering::Acquire)==position
}
/// BSP only, after every AP acknowledged return to kernel root. Inspect the
/// user stack via supervisor alias, then recycle private frames.
pub(crate) fn drained(slot: usize) -> Option<usize> {
    let queue=QUEUES.get(slot)?;
    let head=queue.head.load(Ordering::Acquire);
    (head==QUEUE_DEPTH && queue.tail.load(Ordering::Acquire)==head
        && queue.waiting.load(Ordering::Acquire)==0).then_some(head)
}
pub(crate) fn preemptions(slot: usize) -> Option<usize> {
    if drained(slot)!=Some(QUEUE_DEPTH) { return None; }
    let jobs=&QUEUES[slot].jobs;
    if jobs[..2].iter().any(|j|j.slices.load(Ordering::Acquire)!=2) || jobs[2].slices.load(Ordering::Acquire)!=0 { return None; }
    Some(4)
}
pub(crate) fn dispatch_trace(slot: usize) -> Option<usize> {
    if drained(slot)!=Some(QUEUE_DEPTH) { return None; }
    let trace=QUEUES[slot].trace.load(Ordering::Acquire);
    if trace==1212123 { QUEUES[slot].trace.store(0,Ordering::Release); }
    (trace==1212123).then_some(trace)
}
pub(crate) unsafe fn reclaim(frames: &mut Frames, slot: usize, position: usize, space: paging::UserSpace, seed: u64) -> bool {
    if drained(slot)!=Some(QUEUE_DEPTH) { return false; }
    let queue=&QUEUES[slot];
    let Some(job)=queue.jobs.get(position) else { return false; };
    if job.root.load(Ordering::Acquire)!=space.root || paging::current_cr3()==space.root
        || read_volatile((space.stack_phys+4088) as *const u64)!=seed^MAGIC { return false; }
    for p in space.pages.into_iter().rev() { if !frames.release(p) { return false; } }
    job.root.store(0,Ordering::Release);
    if position+1==QUEUE_DEPTH {
        if queue.jobs.iter().any(|j|j.root.load(Ordering::Acquire)!=0) { return false; }
        // BSP resets only after all APs have acknowledged, all roots reclaimed.
        queue.trace.store(0,Ordering::Relaxed);
        queue.head.store(0,Ordering::Relaxed);
        queue.tail.store(0,Ordering::Release);
    }
    true
}

#[unsafe(naked)]
unsafe extern "efiapi" fn enter(_entry:u64, _stack:u64, _record:*mut Exit, _seed:u64, _flags:u64) {
    naked_asm!(
        "mov r10, [rsp + 40]", "pushfq", "push rbx", "push rbp", "push rdi", "push rsi",
        "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov [r8], rsp",
        "push 0x2b", "push rdx", "push r10", "push 0x33", "push rcx",
        "mov ax, 0x2b", "mov ds, ax", "mov es, ax",
        "xor eax, eax", "xor ebx, ebx", "xor ecx, ecx", "xor edx, edx", "xor ebp, ebp",
        "xor edi, edi", "xor esi, esi", "xor r8d, r8d", "xor r10d, r10d", "xor r11d, r11d",
        "xor r12d, r12d", "xor r13d, r13d", "xor r14d, r14d", "xor r15d, r15d", "iretq",
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn exit() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "mov r10, rax", "mov r11, [rip + {base}]", "mov edx, [r11 + 0x20]", "shr edx, 24", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 9f",
        "mov [r11 + 8], r10", "mov rax, [rsp]", "mov [r11 + 16], rax",
        "mov rax, [rsp + 8]", "mov [r11 + 24], rax", "mov rax, [rsp + 24]", "mov [r11 + 32], rax",
        "mov rax, [rsp + 32]", "mov [r11 + 40], rax", "mov [r11 + 48], rsp", "mov rax, [rsp + 16]", "mov [r11 + 56], rax",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "cli", "8:", "hlt", "jmp 8b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn slice_irq() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]",
        "mov r11, [rip + {base}]", "mov dword ptr [r11 + 0xb0], 0",
        "mov edx, [r11 + 0x20]", "shr edx, 24", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 8f",
        "mov [r11 + 8], rsp", "mov qword ptr [r11 + 16], 0",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        // A pending timer IRQ outside CPL3 must not consume a saved user context.
        "9:", "push rax", "mov rax, [rip + {base}]", "mov dword ptr [rax + 0xb0], 0", "pop rax", "iretq",
        "8:", "cli", "7:", "hlt", "jmp 7b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn resume(_record:*mut Exit, _saved:u64) {
    naked_asm!(
        "pushfq", "push rbx", "push rbp", "push rdi", "push rsi",
        "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov [rcx], rsp",
        "mov rsp, rdx", "fxrstor64 [rsp]", "add rsp, 512",
        "mov ax, 0x2b", "mov ds, ax", "mov es, ax",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
    );
}
// A saved IRQ frame must not remain on the shared per-CPU RSP0 stack:
// entering a different user job would overwrite it. These two aligned buffers
// live on the owning AP's supervisor dispatcher stack, not in user memory.
#[repr(C, align(16))]
struct SavedFrame([u64; (SLICE_FRAME_BYTES/8) as usize]);
struct Progress { frame: SavedFrame, slices: usize, count: u64, done: bool }
impl Progress { const fn new() -> Self { Self { frame: SavedFrame([0; (SLICE_FRAME_BYTES/8) as usize]), slices:0, count:0, done:false } } }
const _: () = assert!(core::mem::size_of::<SavedFrame>() == SLICE_FRAME_BYTES as usize);

fn wait_published(queue: &Queue, position: usize, rate: u64) -> bool {
    if queue.tail.load(Ordering::Acquire)<=position {
        queue.waiting.store(position+1,Ordering::Release);
        // SAFETY: this is an initialized x86-64 AP at CPL0; RDTSC only reads the counter.
        let start=unsafe { crate::timer::tsc() };
        while queue.tail.load(Ordering::Acquire)<=position {
            // SAFETY: same privileged AP context as the initial counter read.
            if (unsafe { crate::timer::tsc() }).wrapping_sub(start)>=rate.saturating_mul(2) { return false; }
            core::hint::spin_loop();
        }
        queue.waiting.store(0,Ordering::Release);
    }
    true
}
/// Bounded round-robin probe, not the general task table. No AP allocation.
pub(crate) unsafe fn run(index: usize, id: u8) -> bool {
    let Some(queue)=index.checked_sub(1).and_then(|i| QUEUES.get(i)) else { return false; };
    let initial=queue.tail.load(Ordering::Acquire);
    if queue.head.load(Ordering::Acquire)!=0 || queue.waiting.load(Ordering::Acquire)!=0
        || queue.trace.load(Ordering::Acquire)!=0 || !(initial==1 || initial==QUEUE_DEPTH) { return false; }
    let rate=crate::timer::calibrated_tsc_rate();
    if rate==0 { return false; }
    let mut tasks=[Progress::new(),Progress::new()];
    let mut trace=0usize;
    // A, B, A, B, A exit, B exit. In the live round B is published
    // only after A has returned from its first timer interrupt.
    for quantum in 0..3 {
        for position in 0..2 {
            if !wait_published(queue,position,rate) { return false; }
            if position==1 && queue.jobs[0].root.load(Ordering::Acquire)==queue.jobs[1].root.load(Ordering::Acquire) { return false; }
            let state=&mut tasks[position];
            if state.slices!=quantum || state.done || !run_one(index,id,&queue.jobs[position],state,true) { return false; }
            if state.done!=(quantum==2) || state.slices!=(quantum+1).min(2) { return false; }
            trace=trace*10+position+1;
            if state.done { queue.head.store(position+1,Ordering::Release); }
        }
    }
    if !tasks.iter().all(|t| t.done && t.slices==2) || trace!=121212 { return false; }
    if !wait_published(queue,2,rate) { return false; }
    let mut last=Progress::new();
    if !run_one(index,id,&queue.jobs[2],&mut last,false) || !last.done { return false; }
    queue.trace.store(trace*10+3,Ordering::Release);
    queue.head.store(QUEUE_DEPTH,Ordering::Release);
    true
}
unsafe fn run_one(index: usize, id: u8, job: &Job, state: &mut Progress, timed: bool) -> bool {
    if (__cpuid(1).ebx >> 24) as u8!=id || !cpu::runtime_entry_state(index) || state.done || state.slices>2 { return false; }
    let root=job.root.load(Ordering::Acquire);
    let old=paging::current_cr3();
    let entry=job.entry.load(Ordering::Relaxed);
    let stack=job.stack.load(Ordering::Relaxed);
    let seed=job.seed.load(Ordering::Relaxed);
    if root==0 || root==old || entry==0 || stack!=entry+12288 { return false; }
    let record=addr_of_mut!(EXITS).cast::<Exit>().add(id as usize);
    record.write(Exit([0;8]));
    let top=cpu::ap_user_entry_top(index-1);
    let before:u64;
    asm!("mov {}, rsp",out(reg) before,options(nostack,preserves_flags));
    cpu::set_ap_user_gate(index-1,Some(exit));
    paging::switch_test_root(root);
    let suspending=timed && state.slices<2;
    let execution_ok=(|| -> bool {
        if suspending && !crate::timer::start_ap_user_slice(index,slice_irq) { return false; }
        let flags=if timed { 0x202 } else { 2 };
        if state.slices==0 { enter(entry,stack,record,seed,flags); }
        else {
            if !timed { return false; }
            if !suspending { core::ptr::write_volatile((stack-16) as *mut u64,1); }
            resume(record,state.frame.0.as_ptr() as u64);
        }
        if timed { crate::timer::stop_smp_preempt(index); }
        if suspending {
            let saved=(*record).0[1];
            if (*record).0[2]!=0 || saved!=top-SLICE_FRAME_BYTES { return false; }
            let frame=(saved+512+15*8) as *const u64;
            let rip=read_volatile(frame);
            if rip<entry || rip>=entry+SLICE_EXIT_OFFSET || read_volatile(frame.add(1))!=0x33
                || read_volatile(frame.add(2))&0x3202!=0x202 || read_volatile(frame.add(3))!=stack
                || read_volatile(frame.add(4))!=0x2b || paging::current_cr3()!=root { return false; }
            let count=read_volatile((stack-24) as *const u64);
            if count<=state.count { return false; }
            state.count=count;
            // Copy before another job can enter the local RSP0 stack.
            core::ptr::copy_nonoverlapping(saved as *const u64,state.frame.0.as_mut_ptr(),state.frame.0.len());
            state.slices+=1;
        } else if timed && read_volatile((stack-24) as *const u64)<=state.count { return false; }
        true
    })();
    if timed { crate::timer::stop_smp_preempt(index); }
    let actual_root=paging::current_cr3();
    paging::switch_test_root(old);
    cpu::set_ap_user_gate(index-1,None);
    let after:u64;
    asm!("mov {}, rsp",out(reg) after,options(nostack,preserves_flags));
    let Exit([saved,result,rip,cs,rsp,ss,handler,flags])=record.read();
    record.write(Exit([0;8]));
    if !execution_ok || saved==0 || before!=after || actual_root!=root || paging::current_cr3()!=old || !cpu::runtime_entry_state(index) { return false; }
    if suspending { return true; }
    let ok=result==seed^MAGIC && rip==entry+(if timed { SLICE_EXIT_OFFSET } else { EXIT_OFFSET }) && cs==0x33 && rsp==stack && ss==0x2b
        && handler==top-40 && flags & 0x3202==(if timed { 0x202 } else { 2 });
    if ok { state.done=true; if timed { job.slices.store(state.slices,Ordering::Release); } }
    ok
}
