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
        "mov rsp, [r11]", "mov rax, cr4", "test eax, 0x40000", "jz 6f",
        "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]", "6:",
        "fxrstor64 [rsp]", "add rsp, 512",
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
        "mov edx, [r11 + 0x20]", "shr edx, 24",
        "lea r10, [rip + {timer_hits}]", "lock inc qword ptr [r10 + rdx*8]", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 8f",
        "mov [r11 + 8], rsp", "mov qword ptr [r11 + 16], 0",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        // A pending timer IRQ outside CPL3 must not consume a saved user context.
        "9:", "push rax", "mov rax, [rip + {base}]", "mov dword ptr [rax + 0xb0], 0", "pop rax", "iretq",
        "8:", "cli", "7:", "hlt", "jmp 7b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS, timer_hits = sym AP_USER_TIMER_HITS,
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
// AP extended timer: save the standard image below the existing FX/GPR
// snapshot on the CPU's private RSP0 stack. Kernel IRQs only acknowledge.
#[unsafe(naked)]
unsafe extern "efiapi" fn extended_slice_irq() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov r8, rsp",
        "lea r10, [rsp - 832]", "and r10, -64", "mov rsp, r10",
        "mov qword ptr [r10 + 512], 0", "mov qword ptr [r10 + 520], 0", "mov qword ptr [r10 + 528], 0", "mov qword ptr [r10 + 536], 0", "mov qword ptr [r10 + 544], 0", "mov qword ptr [r10 + 552], 0", "mov qword ptr [r10 + 560], 0", "mov qword ptr [r10 + 568], 0",
        "mov eax, 7", "xor edx, edx", "xsave64 [rsp]",
        "mov r11, [rip + {base}]", "mov dword ptr [r11 + 0xb0], 0",
        "mov edx, [r11 + 0x20]", "shr edx, 24",
        "lea r10, [rip + {timer_hits}]", "lock inc qword ptr [r10 + rdx*8]", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 8f",
        "mov [r11 + 8], r8", "mov qword ptr [r11 + 16], 0",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "push rax", "mov rax, [rip + {base}]", "mov dword ptr [rax + 0xb0], 0", "pop rax", "iretq",
        "8:", "cli", "7:", "hlt", "jmp 7b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS, timer_hits = sym AP_USER_TIMER_HITS,
    );
}

// Extended migration has its own entry; caller IF=0, saved user IF may be set.
#[unsafe(naked)]
unsafe extern "efiapi" fn resume_extended(_record:*mut Exit,_saved:u64,_xs:*const ExtendedMigration) {
    naked_asm!(
        "pushfq", "push rbx", "push rbp", "push rdi", "push rsi",
        "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov [rcx], rsp",
        "mov rsi, rdx", "lea r10, [rsp - 832]", "and r10, -64", "mov rsp, r10",
        "mov qword ptr [r10 + 512], 0", "mov qword ptr [r10 + 520], 0", "mov qword ptr [r10 + 528], 0", "mov qword ptr [r10 + 536], 0", "mov qword ptr [r10 + 544], 0", "mov qword ptr [r10 + 552], 0", "mov qword ptr [r10 + 560], 0", "mov qword ptr [r10 + 568], 0",
        "mov eax, 7", "xor edx, edx", "xsave64 [rsp]",
        "vzeroall", "mov eax, 7", "xrstor64 [r8]",
        "lea rsp, [rsi + 512]",
        "mov ax, 0x2b", "mov ds, ax", "mov es, ax",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
    );
}
#[derive(Clone, Copy)]
#[repr(C,align(64))]
pub(crate) struct ExtendedMigration(pub [u8;832]);
const _:()=assert!(core::mem::size_of::<ExtendedMigration>()==832);

// A saved IRQ frame must not remain on the shared per-CPU RSP0 stack:
// entering a different user job would overwrite it. These two aligned buffers
// live on the owning AP's supervisor dispatcher stack, not in user memory.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct SavedFrame([u64; (SLICE_FRAME_BYTES/8) as usize]);

// Keep the AP round-robin snapshot private. Only migration publishes a
// typed, owned copy of that same aligned frame layout across modules.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub(crate) struct MigrationFrame(SavedFrame);
impl MigrationFrame {
    // BSP ResumeContext stores GPR/hardware frame first, FXSAVE second.
    // AP resume consumes the same bytes in IRQ-stack order.
    pub(crate) fn from_task_context(frame: &[u64;20], fx: &[u8;512]) -> Self {
        let mut saved=SavedFrame([0; (SLICE_FRAME_BYTES/8) as usize]);
        for (i,word) in fx.chunks_exact(8).enumerate() {
            saved.0[i]=u64::from_le_bytes(word.try_into().unwrap());
        }
        saved.0[64..].copy_from_slice(frame);
        Self(saved)
    }
    pub(crate) fn copy_to(&self, frame:&mut [u64;20], fx:&mut [u8;512]) {
        frame.copy_from_slice(&self.0.0[64..]);
        for (i,word) in fx.chunks_exact_mut(8).enumerate() {word.copy_from_slice(&self.0.0[i].to_le_bytes());}
    }
    fn valid_runtime(&self, job:&ElfJob)->bool {
        let f=&self.0.0[64..];
        f[16]==0x33 && f[19]==0x2b && f[17]&0x3202==0x202
            && (crate::elf::BASE..crate::elf::BASE+4096).contains(&f[15])
            && (job.stack-4096..=job.stack).contains(&f[18])
    }
    fn valid_migration(&self, job: &ElfJob) -> bool {
        let f=&self.0.0[64..];
        if let Some(xs)=job.extended.as_ref() {
            return job.key.pid==crate::user::migration::EXTENDED_PID
                && f[11]==job.key.pid && f[12]==!job.key.pid && f[14]==0
                && f[15]==job.entry+crate::user::migration::EXTENDED_YIELD
                && f[16]==0x33 && f[17]&0x3202==2 && f[18]==job.stack && f[19]==0x2b
                && crate::runtime_context::valid_xsave_image(&xs.0) && xs.0[512]&6==6
                && xs.0[400..408]==job.key.pid.to_le_bytes() && xs.0[408..416]==[0;8]
                && xs.0[816..824]==(!job.key.pid).to_le_bytes() && xs.0[824..832]==[0;8];
        }
        f[..14].iter().enumerate().all(|(i,&v)| v==job.key.pid+i as u64+1)
            && f[14]==0 && f[15]==job.entry+crate::user::migration::YIELD_RETURN
            && f[16]==0x33 && f[17]&0x3243==0x43
            && f[18]==job.stack-8 && f[19]==0x2b
            && self.0.0[20]==job.key.pid && self.0.0[50]==job.key.pid+1
    }
}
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

// B/C: a separate bounded lane for a TaskTable-owned finite ELF. The
// mailbox borrows immutable metadata; only BSP allocates or reclaims.
// Also accepts one exact saved context from the bounded migration probe.
// This is not a general AP scheduler or arbitrary AP fault handling.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ElfKey { pub apic: u8, pub pid: u64, pub generation: u64, pub root: u64 }
#[derive(Clone, Copy)]
pub(crate) struct ElfJob {
    pub key: ElfKey, pub entry: u64, pub stack: u64, pub code_phys: u64, pub stack_phys: u64, pub pair: bool,
    pub runtime: bool,
    pub resume: Option<MigrationFrame>,
    pub extended: Option<ExtendedMigration>,
}
#[derive(Clone, Copy)]
struct ElfOutput { bytes: [u8;128], len: usize, pid_calls: u64, write_calls: u64, since: u64, rate: u64 }
impl ElfOutput { const fn new() -> Self { Self { bytes:[0;128], len:0, pid_calls:0, write_calls:0, since:0, rate:0 } } }
#[derive(Clone, Copy)]
pub(crate) struct ElfAck { pub key: ElfKey, pub status: u64, pub progress: u64, pub index: usize, pub output: [u8;19], pub pair: bool, pub resumed: bool, pub extended: bool, pub extended_slices: usize, pub runtime: Option<RuntimeAck> }
#[derive(Clone,Copy)]
pub(crate) struct RuntimeAck {
    pub reason:u8, // 1=timer, 2=yield, 3=exit, 4=fault, 5=sleep, 6=waitpid, 7=I/O wait
    pub frame:Option<MigrationFrame>,
    pub extended:Option<ExtendedMigration>,
    pub bytes:[u8;128], pub len:usize, pub overlap:bool, pub fault_rip:Option<u64>,
}
const ELF_IDLE: usize = 0;
const ELF_READY: usize = 1;
const ELF_RUNNING: usize = 2;
const ELF_DONE: usize = 3;
const ELF_FAILED: usize = 4;
const ELF_CONSUMED: usize = 5;
// Each logical AP has its own immutable publication, private syscall output
// and exact completion. Index 0 is unused. BSP alone publishes/consumes.
static ELF_STATE:[AtomicUsize;MAX_CPUS]=[const {AtomicUsize::new(ELF_IDLE)};MAX_CPUS];
static mut ELF_JOB:[Option<ElfJob>;MAX_CPUS]=[None;MAX_CPUS];
static mut ELF_OUTPUT:[ElfOutput;MAX_CPUS]=[ElfOutput::new();MAX_CPUS];
static mut ELF_ACK:[Option<ElfAck>;MAX_CPUS]=[None;MAX_CPUS];
static RUNTIME_ACTIVE:AtomicUsize=AtomicUsize::new(0);
// A failed lane parks permanently; retain its first reason without COM1
// contention. Zero means no AP-side reason was recorded.
static ELF_ERROR:[AtomicUsize;MAX_CPUS]=[const {AtomicUsize::new(0)};MAX_CPUS];
// AP-owned progress snapshots only. No live context or AP stack is read
// by BSP. Each counter is indexed by the hardware APIC ID, not lane.
static ELF_PHASE:[AtomicUsize;MAX_CPUS]=[const {AtomicUsize::new(0)};MAX_CPUS];
static ELF_TIMER_BASE:[AtomicU64;MAX_CPUS]=[const {AtomicU64::new(0)};MAX_CPUS];
static AP_USER_TIMER_HITS:[AtomicU64;256]=[const {AtomicU64::new(0)};256];
fn elf_phase(index:usize,phase:usize) {
    ELF_PHASE[index].store(phase,Ordering::Release);
}
pub(crate) fn elf_progress(index:usize)->(usize,u64) {
    let Some(id)=crate::smp::runtime_ap_id(index) else {return (0,0);};
    let phase=ELF_PHASE[index].load(Ordering::Acquire);
    let base=ELF_TIMER_BASE[index].load(Ordering::Acquire);
    let hits=AP_USER_TIMER_HITS[id as usize].load(Ordering::Acquire);
    (phase,hits.wrapping_sub(base))
}
// Timestamp completion after restoring the kernel root and storing the exact
// ACK, immediately before publishing DONE. The qualified QEMU TCG target
// uses a shared virtual TSC domain; reject backwards/invalid timestamps.
// Physical multicore clock synchronization is a separate qualification gate.
static ELF_FINISHED_TSC:[AtomicU64;MAX_CPUS]=[const {AtomicU64::new(0)};MAX_CPUS];
pub(crate) fn elf_completion_tsc(index:usize)->u64 {
    if index==0 || index>=MAX_CPUS || ELF_STATE[index].load(Ordering::Acquire)!=ELF_DONE {return 0;}
    ELF_FINISHED_TSC[index].load(Ordering::Acquire)
}
pub(crate) fn record_elf_error(index:usize,code:usize) {
    if let Some(slot)=ELF_ERROR.get(index) {
        let _=slot.compare_exchange(0,code,Ordering::Release,Ordering::Relaxed);
    }
}
pub(crate) fn elf_diagnostics(index:usize)->(usize,usize) {
    if index==0 || index>=MAX_CPUS {return (0,0);}
    (ELF_STATE[index].load(Ordering::Acquire),ELF_ERROR[index].load(Ordering::Acquire))
}
fn runtime_job_failure(index:usize,code:usize)->Option<ElfAck> {
    record_elf_error(index,code);
    None
}

pub(crate) fn elf_lane_busy(index:usize)->bool {
    index==0 || index>=MAX_CPUS || !matches!(ELF_STATE[index].load(Ordering::Acquire),ELF_IDLE|ELF_CONSUMED)
}
pub(crate) fn elf_busy()->bool {
    (1..MAX_CPUS).any(elf_lane_busy)
}
pub(crate) fn elf_pending(id:u8)->bool {
    crate::smp::runtime_ap_index(id).is_some_and(|i|ELF_STATE[i].load(Ordering::Acquire)==ELF_READY)
}
pub(crate) unsafe fn publish_elf_job(job:ElfJob)->bool {
    let Some(index)=crate::smp::runtime_ap_index(job.key.apic) else {return false;};
    let state=ELF_STATE[index].load(Ordering::Acquire);
    if !matches!(state,ELF_IDLE|ELF_CONSUMED) || job.key.generation==0 || job.key.pid==0
        || job.key.root==0 || job.key.root==paging::current_cr3()
        || job.key.apic==(__cpuid(1).ebx>>24) as u8 {return false;}
    let slot=addr_of_mut!(ELF_JOB).cast::<Option<ElfJob>>().add(index);
    if state==ELF_CONSUMED {
        let Some(previous)=slot.read() else {return false;};
        if job.key.generation<=previous.key.generation {return false;}
    }
    addr_of_mut!(ELF_ACK).cast::<Option<ElfAck>>().add(index).write(None);
    ELF_FINISHED_TSC[index].store(0,Ordering::Relaxed);
    ELF_PHASE[index].store(0,Ordering::Relaxed);
    ELF_TIMER_BASE[index].store(AP_USER_TIMER_HITS[job.key.apic as usize].load(Ordering::Acquire),Ordering::Relaxed);
    slot.write(Some(job));
    ELF_STATE[index].store(ELF_READY,Ordering::Release);
    true
}
pub(crate) fn elf_ack_for(index:usize)->Result<Option<ElfAck>,()> {
    if index==0 || index>=MAX_CPUS {return Err(());}
    match ELF_STATE[index].load(Ordering::Acquire) {
        ELF_READY|ELF_RUNNING=>Ok(None),
        ELF_DONE=>unsafe {Ok(core::ptr::addr_of!(ELF_ACK).cast::<Option<ElfAck>>().add(index).read())},
        _=>Err(()),
    }
}
// Existing boot diagnostics deliberately remain on lane 1.
pub(crate) fn elf_ack()->Result<Option<ElfAck>,()> {elf_ack_for(1)}
pub(crate) fn consume_elf_ack(key:ElfKey)->bool {
    let Some(index)=crate::smp::runtime_ap_index(key.apic) else {return false;};
    if ELF_STATE[index].load(Ordering::Acquire)!=ELF_DONE {return false;}
    let Some(ack)=(unsafe {core::ptr::addr_of!(ELF_ACK).cast::<Option<ElfAck>>().add(index).read()}) else {return false;};
    if ack.key!=key {return false;}
    ELF_STATE[index].store(ELF_CONSUMED,Ordering::Release);
    true
}

// AP-only returning syscall path. All arguments remain untrusted. Only the
// fixture's RX page and private stack are mapped for this one-segment image.
fn elf_read_phys(job: ElfJob, ptr: u64) -> Option<u64> {
    let delta=ptr.checked_sub(crate::elf::BASE)?;
    let p=match delta/4096 { 0=>job.code_phys, 2=>job.stack_phys, _=>return None };
    if p==0 { return None; }
    p.checked_add(delta%4096)
}
unsafe extern "efiapi" fn elf_syscall(number:u64, ptr:u64, len:u64) -> u64 {
    let id=(__cpuid(1).ebx>>24) as u8;
    let Some(index)=crate::smp::runtime_ap_index(id) else {return (-38i64) as u64;};
    if ELF_STATE[index].load(Ordering::Acquire)!=ELF_RUNNING {return (-38i64) as u64;}
    let Some(job)=core::ptr::addr_of!(ELF_JOB).cast::<Option<ElfJob>>().add(index).read() else {return (-38i64) as u64;};
    if job.key.apic!=id || paging::current_cr3()!=job.key.root {return (-38i64) as u64;}
    // Discovery is available only after this AP's actual running job/root
    // are validated. No BSP state, user pointer or privilege is involved.
    if number==crate::user::abi::QUERY {return crate::user::abi::query(ptr,len);}
    // AP placement admits ordinary guest ELF only, never service credentials.
    if number==crate::user::abi::GETUID {return crate::user::abi::identity(crate::user::abi::UID_GUEST,ptr,len);}
    let out=&mut *addr_of_mut!(ELF_OUTPUT).cast::<ElfOutput>().add(index);
    if job.pair && number==crate::user::pair::SYSCALL {
        return crate::user::pair::ap_step(job,ptr,len,out.since,out.rate);
    }
    match number {
        crate::user::abi::GETPID => { out.pid_calls=out.pid_calls.saturating_add(1); job.key.pid }
        crate::user::abi::WRITE if len==0 => 0,
        crate::user::abi::WRITE if len>crate::user::abi::MAX_WRITE => (-22i64) as u64,
        crate::user::abi::WRITE => {
            let Some(end)=ptr.checked_add(len) else { return (-14i64) as u64; };
            if !(ptr..end).all(|p|elf_read_phys(job,p).is_some()) { return (-14i64) as u64; }
            let Some(next)=out.len.checked_add(len as usize).filter(|&n|n<=out.bytes.len()) else { return (-22i64) as u64; };
            for i in 0..len {
                let Some(p)=elf_read_phys(job,ptr+i) else { return (-14i64) as u64; };
                out.bytes[out.len+i as usize]=read_volatile(p as *const u8);
            }
            out.len=next;
            out.write_calls=out.write_calls.saturating_add(1);
            len
        }
        _ => (-38i64) as u64,
    }
}

// Hardware frame is 40 bytes. 15 GPR pushes align RSP for FXSAVE and the EFI
// ABI call (32-byte shadow space). Restore all user GPRs except return RAX.
// Exit(60,RDX) uses the proven AP-local Exit record, not BSP syscall globals.
#[unsafe(naked)]
unsafe extern "efiapi" fn elf_gate() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "cmp rax, 60", "jne 1f", "mov rax, rdx", "jmp {exit_gate}",
        "1:", "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        // Extended migration may only exit on AP. The scratch GPR is saved.
        "mov r10, cr4", "test r10d, 0x40000", "jnz 9f",
        "sub rsp, 512", "fxsave64 [rsp]", "cld", "sub rsp, 32", "mov rcx, rax", "call {syscall}",
        "mov [rsp + 656], rax", "add rsp, 32", "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        "9:", "cli", "8:", "hlt", "jmp 8b",
        exit_gate=sym exit, syscall=sym elf_syscall,
    );
}

// Stay on this AP and on the leased root for the whole bounded sequence.
 // Copy each IRQ image before re-entering the same RSP0 stack.
unsafe fn extended_migration_slices(index:usize, job:&ElfJob, record:*mut Exit,
    top:u64, saved:&MigrationFrame, xs:&ExtendedMigration)->Option<usize> {
    let mut frame=saved.0;
    let mut image=*xs;
    let pid=job.key.pid;
    let counter=(job.stack_phys+4072) as *mut u64;
    let stop=(job.stack_phys+4064) as *mut u64;
    if read_volatile(counter)!=0 || read_volatile(stop)!=0 {return None;}
    let mut progress=0u64;
    let mut slices=0usize;
    for _ in 0..8 {
        frame.0[81]|=0x200;
        record.write(Exit([0;8]));
        if !crate::timer::start_ap_user_slice(index,extended_slice_irq) {return None;}
        resume_extended(record,frame.0.as_ptr() as u64,&image);
        crate::timer::stop_smp_preempt(index);
        let Exit([kernel_sp,irq_sp,irq_exit,_,_,_,_,_])=record.read();
        if kernel_sp==0 || irq_exit!=0 || irq_sp!=top-SLICE_FRAME_BYTES || paging::current_cr3()!=job.key.root {return None;}
        core::ptr::copy_nonoverlapping(irq_sp as *const u64,frame.0.as_mut_ptr(),frame.0.len());
        let xs_ptr=((irq_sp-832)&!63) as *const ExtendedMigration;
        core::ptr::copy_nonoverlapping(xs_ptr,&mut image,1);
        let f=&frame.0[64..];
        if f[11]!=pid || f[12]!=!pid || f[15]<job.entry+crate::user::migration::EXTENDED_YIELD
            || f[15]>=job.entry+crate::user::migration::EXTENDED_LOOP_END
            || f[16]!=0x33 || f[17]&0x3202!=0x202 || f[18]!=job.stack || f[19]!=0x2b
            || !crate::runtime_context::valid_xsave_image(&image.0) || image.0[512]&6!=6
            || image.0[400..408]!=pid.to_le_bytes() || image.0[408..416]!=[0;8]
            || image.0[816..824]!=(!pid).to_le_bytes() || image.0[824..832]!=[0;8]
            || read_volatile(stop)!=0 || read_volatile((job.stack_phys+4080) as *const u64)!=0 {return None;}
        let now=read_volatile(counter);
        if now<progress {return None;}
        if now>progress {slices+=1; progress=now;}
        if slices==4 {break;}
    }
    if slices!=4 {return None;}
    // Last resume is non-timed; only the trusted payload's exit can finish.
    frame.0[81]&=!0x200;
    core::ptr::write_volatile(stop,1);
    record.write(Exit([0;8]));
    resume_extended(record,frame.0.as_ptr() as u64,&image);
    if read_volatile(counter)<=progress || read_volatile(stop)!=1 {return None;}
    Some(slices)
}

// Owner AP only, IF=0. On successful return record actual identity, status,
// progress and frame evidence AFTER restoring this AP's kernel state.
pub(crate) unsafe fn run_elf_job(index:usize,id:u8) -> bool {
    if crate::smp::runtime_ap_index(id)!=Some(index) || !elf_pending(id)
        || ELF_STATE[index].compare_exchange(ELF_READY,ELF_RUNNING,Ordering::AcqRel,Ordering::Acquire).is_err() {record_elf_error(index,100);return false;}
    elf_phase(index,1);
    let ack=(|| -> Option<ElfAck> {
        let job=core::ptr::addr_of!(ELF_JOB).cast::<Option<ElfJob>>().add(index).read()?;
        if job.runtime {return run_runtime_job(index,id,job);}
        let actual_id=(__cpuid(1).ebx>>24) as u8;
        let old=paging::current_cr3();
        let raw=if job.pair { crate::user::pair::AP_ELF } else { crate::elf::HELLO };
        let migration=job.resume.is_some();
        let extended=job.extended.is_some();
        if extended && !migration {return None;}
        if actual_id!=id || actual_id!=job.key.apic || old==job.key.root || index==0
            || !cpu::runtime_entry_state(index) || cpu::read_active_context_slot(id)!=Some(0)
            || (!migration && job.entry!=crate::elf::parse(raw)?.entry)
            || job.stack!=crate::elf::BASE+12288 || job.code_phys==0 || job.stack_phys==0 { return None; }
        if let Some(saved)=job.resume.as_ref() {
            if job.pair || job.key.pid!=(if extended {crate::user::migration::EXTENDED_PID} else {crate::user::migration::PID}) || job.entry!=crate::elf::BASE
                || !saved.valid_migration(&job) { return None; }
        }
        let mut output=ElfOutput::new();
        output.since=crate::timer::tsc(); output.rate=crate::timer::calibrated_tsc_rate();
        if job.pair && output.rate==0 { return None; }
        addr_of_mut!(ELF_OUTPUT).cast::<ElfOutput>().add(index).write(output);
        let record=addr_of_mut!(EXITS).cast::<Exit>().add(id as usize);
        record.write(Exit([0;8]));
        let top=cpu::ap_user_entry_top(index-1);
        let before:u64;
        asm!("mov {}, rsp",out(reg) before,options(nostack,preserves_flags));
        cpu::set_ap_user_gate(index-1,Some(elf_gate));
        paging::switch_test_root(job.key.root);
        let mut extended_slices=0usize;
        if let Some(saved)=job.resume.as_ref() {
            if let Some(xs)=job.extended.as_ref() {
                if !crate::runtime_context::with_ap_extended(index,|| {
                    if let Some(slices)=extended_migration_slices(index,&job,record,top,saved,xs) {
                        extended_slices=slices;
                        true
                    } else {false}
                }) { return None; }
            } else { resume(record,saved.0.0.as_ptr() as u64); }
        } else {
            enter(job.entry,job.stack,record,0,2);
        }
        let actual_root=paging::current_cr3();
        paging::switch_test_root(old);
        cpu::set_ap_user_gate(index-1,None);
        let after:u64;
        asm!("mov {}, rsp",out(reg) after,options(nostack,preserves_flags));
        let Exit([saved,status,rip,cs,rsp,ss,handler,flags])=record.read();
        record.write(Exit([0;8]));
        let output=core::ptr::addr_of!(ELF_OUTPUT).cast::<ElfOutput>().add(index).read();
        let progress=read_volatile((job.stack_phys+4080) as *const u64);
        if saved==0 || before!=after || actual_root!=job.key.root || paging::current_cr3()!=old
            || !cpu::runtime_entry_state(index) || cpu::read_active_context_slot(id)!=Some(0)
            || cs!=0x33 || rsp!=job.stack || ss!=0x2b || handler!=top-40 || flags&0x3202!=2
            || status!=job.key.pid || progress!=job.key.pid || output.pid_calls!=(if migration {0} else {1}) { return None; }
        let (progress,bytes)=if migration {
            // The existing resume payload exits with PID only after checking
            // saved GPRs, flags, both SSE registers, x87 and its private stack.
            if rip!=job.entry+(if extended {crate::user::migration::EXTENDED_EXIT} else {crate::user::migration::EXIT_RETURN})
                || output.write_calls!=0 || output.len!=0 { return None; }
            (progress,[0;19])
        } else if job.pair {
            if rip!=crate::user::pair::AP_EXIT || output.write_calls!=0 || output.len!=0
                || !crate::user::pair::ap_finished(job) { return None; }
            (read_volatile((job.stack_phys+4064) as *const u64),[0;19])
        } else {
            if rip!=crate::elf::EXIT_RETURN || output.write_calls!=1 || output.len!=b"Hello from ELF64!\r\n".len()
                || &output.bytes[..output.len]!=b"Hello from ELF64!\r\n" { return None; }
            (progress,output.bytes[..output.len].try_into().ok()?)
        };
        Some(ElfAck { key:ElfKey { apic:actual_id, root:actual_root, ..job.key }, status, progress, index, output:bytes, pair:job.pair, resumed:migration, extended, extended_slices, runtime:None })
    })();
    let ok=ack.is_some();
    if !ok {record_elf_error(index,101);}
    addr_of_mut!(ELF_ACK).cast::<Option<ElfAck>>().add(index).write(ack);
    if ok {
        elf_phase(index,9);
        ELF_FINISHED_TSC[index].store(crate::timer::tsc(),Ordering::Release);
    }
    ELF_STATE[index].store(if ok {ELF_DONE} else {ELF_FAILED},Ordering::Release);
    ok
}


// Generic, explicitly AP-pinned ELF jobs use one quantum per publication.
// Old fixture-only paths and their exact evidence remain unchanged.
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_yield_legacy() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]",
        "mov r11, [rip + {base}]",
        "mov edx, [r11 + 0x20]", "shr edx, 24", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 8f",
        "mov [r11 + 8], rsp", "mov qword ptr [r11 + 16], 1",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        // A pending timer IRQ outside CPL3 must not consume a saved user context.
        "9:", "cli", "hlt", "jmp 9b",
        "8:", "cli", "7:", "hlt", "jmp 7b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS,
    );
}

#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_yield_extended() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov r8, rsp",
        "lea r10, [rsp - 832]", "and r10, -64", "mov rsp, r10",
        "mov qword ptr [r10 + 512], 0", "mov qword ptr [r10 + 520], 0", "mov qword ptr [r10 + 528], 0", "mov qword ptr [r10 + 536], 0", "mov qword ptr [r10 + 544], 0", "mov qword ptr [r10 + 552], 0", "mov qword ptr [r10 + 560], 0", "mov qword ptr [r10 + 568], 0",
        "mov eax, 7", "xor edx, edx", "xsave64 [rsp]",
        "mov r11, [rip + {base}]",
        "mov edx, [r11 + 0x20]", "shr edx, 24", "shl rdx, 6",
        "lea r11, [rip + {records}]", "add r11, rdx", "cmp qword ptr [r11], 0", "je 8f",
        "mov [r11 + 8], r8", "mov qword ptr [r11 + 16], 1",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [r11]", "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "cli", "hlt", "jmp 9b",
        "8:", "cli", "7:", "hlt", "jmp 7b",
        base = sym crate::timer::MMIO_BASE, records = sym EXITS,
    );
}


#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_gate() {
    naked_asm!(
        "cmp qword ptr [rsp + 8],0x33","jne 9f",
        "cmp rax,60","jne 7f","mov rax,rdx","jmp {exit_gate}",
        "7:","cmp rax,24","je 2f","cmp rax,35","je 2f","cmp rax,61","je 2f","cmp rax,0x5b01","jne 1f","2:",
        "push rax","mov rax,cr4","test eax,0x40000","pop rax","jnz 8f","jmp {yield_legacy}",
        "8:","jmp {yield_extended}",
        "1:", "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        // TSS stack top is 16-byte aligned; hardware frame 40 + 15*8 = 160.
        // 32-byte EFI shadow space followed by an aligned 512-byte FX image.
        "sub rsp, 544", "fxsave64 [rsp + 32]", "cld", "mov rcx, rax",
        "mov r10, cr4", "test r10d, 0x40000", "jz 5f",
        // All user GPRs are already saved. RBX carries the original syscall
        // stack across the EFI call; R11 temporarily preserves argument RDX.
        "mov rbx, rsp", "lea r10, [rsp - 832]", "and r10, -64",
        "mov rsp, r10", "sub rsp, 32",
        "mov qword ptr [r10 + 512], 0", "mov qword ptr [r10 + 520], 0", "mov qword ptr [r10 + 528], 0", "mov qword ptr [r10 + 536], 0", "mov qword ptr [r10 + 544], 0", "mov qword ptr [r10 + 552], 0", "mov qword ptr [r10 + 560], 0", "mov qword ptr [r10 + 568], 0",
        "mov r11, rdx", "mov eax, 7", "xor edx, edx",
        "xsave64 [rsp + 32]", "mov rdx, r11",
        // Deliberately clobber the probe register after saving it, so a
        // missing restore cannot pass the returning-syscall test.
        "vxorps ymm15, ymm15, ymm15",
        "call {syscall}", "mov [rbx + 656], rax",
        "mov eax, 7", "xor edx, edx", "xrstor64 [rsp + 32]",
        "mov rsp, rbx", "jmp 6f",
        "5:", "call {syscall}", "mov [rsp + 656], rax",
        "6:", "fxrstor64 [rsp + 32]", "add rsp, 544",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        "9:","cli","hlt","jmp 9b",
        exit_gate=sym exit,syscall=sym elf_syscall,
        yield_legacy=sym runtime_yield_legacy,yield_extended=sym runtime_yield_extended,
    );
}

// Normalize vector/error words, reject kernel exceptions, and unwind only
// the active AP's private dispatcher stack. Faults never call BSP globals.
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_0() {
    naked_asm!("push 0", "push 0", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_1() {
    naked_asm!("push 0", "push 1", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_3() {
    naked_asm!("push 0", "push 3", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_4() {
    naked_asm!("push 0", "push 4", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_5() {
    naked_asm!("push 0", "push 5", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_6() {
    naked_asm!("push 0", "push 6", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_7() {
    naked_asm!("push 0", "push 7", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_10() {
    naked_asm!("push 10", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_11() {
    naked_asm!("push 11", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_12() {
    naked_asm!("push 12", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_13() {
    naked_asm!("push 13", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_14() {
    naked_asm!("push 14", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_16() {
    naked_asm!("push 0", "push 16", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_17() {
    naked_asm!("push 17", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault_19() {
    naked_asm!("push 0", "push 19", "jmp {common}",common=sym runtime_fault);
}
#[unsafe(naked)]
unsafe extern "efiapi" fn runtime_fault() {
    naked_asm!(
        "cmp qword ptr [rsp+24],0x33","jne 9f",
        "mov r11,[rip + {base}]","mov edx,[r11+0x20]","shr edx,24","shl rdx,6",
        "lea r11,[rip + {records}]","add r11,rdx","cmp qword ptr [r11],0","je 9f",
        "mov rax,[rsp]","mov [r11+8],rax","mov rax,[rsp+16]","mov [r11+16],rax",
        "mov rax,[rsp+24]","mov [r11+24],rax","mov rax,[rsp+40]","mov [r11+32],rax",
        "mov rax,[rsp+48]","mov [r11+40],rax","mov [r11+48],rsp","mov rax,[rsp+32]","mov [r11+56],rax",
        "cld","mov dx,0x10","mov ds,dx","mov es,dx","mov ss,dx",
        "mov rsp,[r11]","mov rax,cr4","test eax,0x40000","jz 6f",
        "lea r10,[rsp-832]","and r10,-64","mov eax,7","xor edx,edx","xrstor64 [r10]","6:",
        "fxrstor64 [rsp]","add rsp,512",
        "pop r15","pop r14","pop r13","pop r12","pop rsi","pop rdi","pop rbp","pop rbx","popfq","ret",
        "9:","cli","hlt","jmp 9b",
        base=sym crate::timer::MMIO_BASE,records=sym EXITS,
    );
}
const RUNTIME_FAULTS:[(u8,unsafe extern "efiapi" fn());15]=[
    (0,runtime_fault_0),(1,runtime_fault_1),(3,runtime_fault_3),(4,runtime_fault_4),(5,runtime_fault_5),(6,runtime_fault_6),(7,runtime_fault_7),(10,runtime_fault_10),(11,runtime_fault_11),(12,runtime_fault_12),(13,runtime_fault_13),(14,runtime_fault_14),(16,runtime_fault_16),(17,runtime_fault_17),(19,runtime_fault_19)
];

unsafe fn run_runtime_job(index:usize,id:u8,job:ElfJob)->Option<ElfAck> {
    let old=paging::current_cr3();
    let Some(saved)=job.resume.as_ref() else {return runtime_job_failure(index,110);};
    let extended=job.extended.is_some();
    if index==0 || job.key.apic!=id || (__cpuid(1).ebx>>24) as u8!=id
        || old==job.key.root || !cpu::runtime_entry_state(index) || cpu::read_active_context_slot(id)!=Some(0)
        || job.pair || job.stack!=crate::elf::BASE+12288 || job.code_phys==0 || job.stack_phys==0
        || !saved.valid_runtime(&job)
        || job.extended.as_ref().is_some_and(|x|!crate::runtime_context::valid_xsave_image(&x.0)) {return runtime_job_failure(index,111);}
    addr_of_mut!(ELF_OUTPUT).cast::<ElfOutput>().add(index).write(ElfOutput::new());
    let record=addr_of_mut!(EXITS).cast::<Exit>().add(id as usize);
    record.write(Exit([0;8]));
    let top=cpu::ap_user_entry_top(index-1);
    let before:u64;
    asm!("mov {},rsp",out(reg) before,options(nostack,preserves_flags));
    cpu::set_ap_user_gate(index-1,Some(runtime_gate));
    for (vector,handler) in RUNTIME_FAULTS {cpu::set_ap_fault_gate(index-1,vector,Some(handler));}
    elf_phase(index,2);
    paging::switch_test_root(job.key.root);
    elf_phase(index,3);
    let bit=1usize<<index;
    let mut overlap=false;
    let mut execute=|| {
        if !crate::timer::start_ap_user_slice(index,if extended {extended_slice_irq} else {slice_irq}) {record_elf_error(index,112);return false;}
        let active=RUNTIME_ACTIVE.fetch_or(bit,Ordering::AcqRel);
        if active&bit!=0 {record_elf_error(index,113);crate::halt();}
        overlap=active&!bit!=0;
        elf_phase(index,4);
        if let Some(xs)=job.extended.as_ref() {resume_extended(record,saved.0.0.as_ptr() as u64,xs);}
        else {resume(record,saved.0.0.as_ptr() as u64);}
        elf_phase(index,5);
        let active=RUNTIME_ACTIVE.fetch_and(!bit,Ordering::AcqRel);
        overlap|=active&!bit!=0;
        crate::timer::stop_smp_preempt(index);
        elf_phase(index,6);
        true
    };
    let ran=if extended {crate::runtime_context::with_ap_extended(index,execute)} else {execute()};
    let actual_root=paging::current_cr3();
    paging::switch_test_root(old);
    cpu::set_ap_user_gate(index-1,None);
    for (vector,_) in RUNTIME_FAULTS {cpu::set_ap_fault_gate(index-1,vector,None);}
    elf_phase(index,7);
    let after:u64;
    asm!("mov {},rsp",out(reg) after,options(nostack,preserves_flags));
    let Exit([sp,value,rip,cs,_rsp,ss,handler,flags])=record.read();
    record.write(Exit([0;8]));
    if !ran || sp==0 || before!=after || actual_root!=job.key.root || paging::current_cr3()!=old
        || cpu::read_active_context_slot(id)!=Some(0) {return runtime_job_failure(index,114);}
    let output=core::ptr::addr_of!(ELF_OUTPUT).cast::<ElfOutput>().add(index).read();
    let (reason,status,frame,xstate)=if cs==0 && handler==0 && (rip==0 || rip==1) && value==top-SLICE_FRAME_BYTES {
        let mut frame=MigrationFrame(SavedFrame([0; (SLICE_FRAME_BYTES/8) as usize]));
        core::ptr::copy_nonoverlapping(value as *const u64,frame.0.0.as_mut_ptr(),frame.0.0.len());
        let xs=if extended {
            let ptr=((value-832)&!63) as *const ExtendedMigration;
            Some(ptr.read())
        } else {None};
        if !frame.valid_runtime(&job) || xs.as_ref().is_some_and(|x|!crate::runtime_context::valid_xsave_image(&x.0)) {
            (4,255,None,None)
        } else {
            // Software gate saved the actual syscall number in RAX. Only
            // the scheduler may determine the eventual blocking return value.
            let reason=if rip==0 {1} else {
                let reason=match frame.0.0[78] {24=>2,35=>5,61=>6,0x5b01=>7,_=>return runtime_job_failure(index,115)};
                frame.0.0[78]=0;
                reason
            };
            (reason,0,Some(frame),xs)
        }
    } else if cs==0x33 && ss==0x2b && flags&0x3202==0x202 && handler==top-40 {
        (3,value,None,None)
    } else if cs==0x33 && ss==0x2b && handler==top-56 && RUNTIME_FAULTS.iter().any(|(v,_)|*v as u64==value) {
        (4,value,None,None)
    } else {return runtime_job_failure(index,116);};
    // INT 0x54 uses this AP's RSP0 as IST3: it overwrites the top of
    // the old hardware frame. Validate the CPU only after copying it.
    if !cpu::runtime_entry_state(index) {return runtime_job_failure(index,117);}
    elf_phase(index,8);
    Some(ElfAck{key:job.key,status,progress:0,index,output:[0;19],pair:false,resumed:true,extended,extended_slices:0,
        runtime:Some(RuntimeAck{reason,frame,extended:xstate,bytes:output.bytes,len:output.len,overlap,
            fault_rip:if reason==4 && cs==0x33 {Some(rip)} else {None}})})
}
