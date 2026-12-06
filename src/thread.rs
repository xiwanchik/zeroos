//! Cooperative kernel threads, IF=0. Extended state only in a bounded runtime lane.
//! Win64/EFI ABI: callee-saved GPRs, legacy FP/SIMD state, and independent RSP.
use core::{arch::{asm, naked_asm, x86_64::__cpuid}, ptr::{addr_of_mut, read_volatile, write_volatile}, sync::atomic::{AtomicUsize, Ordering}};
use crate::serial;

pub(crate) const STACK_BYTES: usize = 32 * 1024;
#[repr(C, align(64))]
struct Extended([u8; 832]);
#[repr(C, align(64))]
pub(crate) struct Context { regs: [u64; 10], fx: [u8; 512], extended: Extended }
impl Context { pub(crate) const ZERO: Self = Self { regs: [0; 10], fx: [0; 512], extended: Extended([0;832]) }; }
const _: () = {
    assert!(core::mem::offset_of!(Context, fx) == 80);
    assert!(core::mem::offset_of!(Context, extended) == 640);
    assert!(core::mem::align_of::<Context>() == 64);
};
#[repr(C, align(16))]
pub(crate) struct Stack([u8; STACK_BYTES]);
impl Stack { pub(crate) const ZERO: Self = Self([0; STACK_BYTES]); }
static mut MAIN: Context = Context::ZERO;
static mut A: Context = Context::ZERO;
static mut B: Context = Context::ZERO;
static mut A_STACK: Stack = Stack([0; STACK_BYTES]);
static mut B_STACK: Stack = Stack([0; STACK_BYTES]);
static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
static REGISTER_TESTS: AtomicUsize = AtomicUsize::new(0);

// Normal ABI call boundary, not an asynchronous interrupt frame. RSP points
// at the saved return address. IF stays zero; no context is borrowed in Rust.
#[unsafe(naked)]
pub(crate) unsafe extern "efiapi" fn switch(_old: *mut Context, _new: *const Context) {
    naked_asm!(
        "mov [rcx], rsp",
        "mov [rcx + 8], rbx",
        "mov [rcx + 16], rbp",
        "mov [rcx + 24], rdi",
        "mov [rcx + 32], rsi",
        "mov [rcx + 40], r12",
        "mov [rcx + 48], r13",
        "mov [rcx + 56], r14",
        "mov [rcx + 64], r15",
        // OSXSAVE is set only by the CPU-local validated mask-7 scope.
        "mov rax, cr4", "test eax, 0x40000", "jz 2f",
        "mov r10, rdx", "mov eax, 7", "xor edx, edx",
        "xsave64 [rcx + 640]", "xrstor64 [r10 + 640]",
        "mov rdx, r10", "jmp 3f",
        "2:", "fxsave64 [rcx + 80]", "fxrstor64 [rdx + 80]",
        "3:",
        "mov rbx, [rdx + 8]",
        "mov rbp, [rdx + 16]",
        "mov rdi, [rdx + 24]",
        "mov rsi, [rdx + 32]",
        "mov r12, [rdx + 40]",
        "mov r13, [rdx + 48]",
        "mov r14, [rdx + 56]",
        "mov r15, [rdx + 64]",
        "mov rsp, [rdx]",
        "ret",
    );
}

// Exercise all eight nonvolatile GPRs, XMM6, MXCSR and, in the scoped
// AVX path, all 64 qwords of YMM0..YMM15 with distinct per-lane and
// dispatcher/worker tags. Save all caller YMMs, including ABI nonvolatiles.
// Preserve the caller's original values even when the probe fails.
#[unsafe(naked)]
pub(crate) unsafe extern "efiapi" fn probe(_old: *mut Context, _new: *const Context, _tag: u64) -> u32 {
    naked_asm!(
        "push rbx",
        "push rbp",
        "push rdi",
        "push rsi",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "sub rsp, 1128",
        "movdqu [rsp + 32], xmm6",
        "mov [rsp + 48], r8",
        "stmxcsr [rsp + 56]",
        "mov eax, [rsp + 56]",
        "and eax, 0xffff9fff",
        "mov r9d, r8d",
        "and r9d, 3",
        "shl r9d, 13",
        "or eax, r9d",
        "mov [rsp + 60], eax",
        "ldmxcsr [rsp + 60]",
        "mov rbx, r8",
        "mov rbp, r8",
        "mov rdi, r8",
        "mov rsi, r8",
        "mov r12, r8",
        "mov r13, r8",
        "mov r14, r8",
        "mov r15, r8",
        "movq xmm6, r8",
        "mov rax, cr4", "test eax, 0x40000", "jz 4f",
        // Original full registers at 80..592; pattern/snapshot at 592..1104.
        // Slot 24 (low qword of YMM6) keeps the existing XMM6 tag check.
        "vmovdqu [rsp + 80], ymm0",
        "vmovdqu [rsp + 112], ymm1",
        "vmovdqu [rsp + 144], ymm2",
        "vmovdqu [rsp + 176], ymm3",
        "vmovdqu [rsp + 208], ymm4",
        "vmovdqu [rsp + 240], ymm5",
        "vmovdqu [rsp + 272], ymm6",
        "vmovdqu [rsp + 304], ymm7",
        "vmovdqu [rsp + 336], ymm8",
        "vmovdqu [rsp + 368], ymm9",
        "vmovdqu [rsp + 400], ymm10",
        "vmovdqu [rsp + 432], ymm11",
        "vmovdqu [rsp + 464], ymm12",
        "vmovdqu [rsp + 496], ymm13",
        "vmovdqu [rsp + 528], ymm14",
        "vmovdqu [rsp + 560], ymm15",
        "xor r9d, r9d",
        "7:",
        "mov rax, r9",
        "xor rax, 24",
        "xor rax, r8",
        "mov [rsp + 592 + r9 * 8], rax",
        "inc r9",
        "cmp r9, 64",
        "jb 7b",
        "vmovdqu ymm0, [rsp + 592]",
        "vmovdqu ymm1, [rsp + 624]",
        "vmovdqu ymm2, [rsp + 656]",
        "vmovdqu ymm3, [rsp + 688]",
        "vmovdqu ymm4, [rsp + 720]",
        "vmovdqu ymm5, [rsp + 752]",
        "vmovdqu ymm6, [rsp + 784]",
        "vmovdqu ymm7, [rsp + 816]",
        "vmovdqu ymm8, [rsp + 848]",
        "vmovdqu ymm9, [rsp + 880]",
        "vmovdqu ymm10, [rsp + 912]",
        "vmovdqu ymm11, [rsp + 944]",
        "vmovdqu ymm12, [rsp + 976]",
        "vmovdqu ymm13, [rsp + 1008]",
        "vmovdqu ymm14, [rsp + 1040]",
        "vmovdqu ymm15, [rsp + 1072]",
        "4:",
        "call {switch}",
        "mov r10, [rsp + 48]",
        "cmp rbx, r10",
        "jne 2f",
        "cmp rbp, r10",
        "jne 2f",
        "cmp rdi, r10",
        "jne 2f",
        "cmp rsi, r10",
        "jne 2f",
        "cmp r12, r10",
        "jne 2f",
        "cmp r13, r10",
        "jne 2f",
        "cmp r14, r10",
        "jne 2f",
        "cmp r15, r10",
        "jne 2f",
        "movq rax, xmm6",
        "cmp rax, r10",
        "jne 2f",
        "stmxcsr [rsp + 64]",
        "mov eax, [rsp + 64]",
        "cmp eax, [rsp + 60]",
        "jne 2f",
        "mov rax, cr4", "test eax, 0x40000", "jz 5f",
        // Capture every lane before modifying any SIMD register.
        "vmovdqu [rsp + 592], ymm0",
        "vmovdqu [rsp + 624], ymm1",
        "vmovdqu [rsp + 656], ymm2",
        "vmovdqu [rsp + 688], ymm3",
        "vmovdqu [rsp + 720], ymm4",
        "vmovdqu [rsp + 752], ymm5",
        "vmovdqu [rsp + 784], ymm6",
        "vmovdqu [rsp + 816], ymm7",
        "vmovdqu [rsp + 848], ymm8",
        "vmovdqu [rsp + 880], ymm9",
        "vmovdqu [rsp + 912], ymm10",
        "vmovdqu [rsp + 944], ymm11",
        "vmovdqu [rsp + 976], ymm12",
        "vmovdqu [rsp + 1008], ymm13",
        "vmovdqu [rsp + 1040], ymm14",
        "vmovdqu [rsp + 1072], ymm15",
        "xor r9d, r9d",
        "8:",
        "mov rax, r9",
        "xor rax, 24",
        "xor rax, r10",
        "cmp [rsp + 592 + r9 * 8], rax",
        "jne 2f",
        "inc r9",
        "cmp r9, 64",
        "jb 8b",
        "5:",
        "mov eax, 1",
        "jmp 3f",
        "2:",
        "xor eax, eax",
        "3:",
        "mov r10, cr4", "test r10d, 0x40000", "jz 6f",
        "vmovdqu ymm0, [rsp + 80]",
        "vmovdqu ymm1, [rsp + 112]",
        "vmovdqu ymm2, [rsp + 144]",
        "vmovdqu ymm3, [rsp + 176]",
        "vmovdqu ymm4, [rsp + 208]",
        "vmovdqu ymm5, [rsp + 240]",
        "vmovdqu ymm6, [rsp + 272]",
        "vmovdqu ymm7, [rsp + 304]",
        "vmovdqu ymm8, [rsp + 336]",
        "vmovdqu ymm9, [rsp + 368]",
        "vmovdqu ymm10, [rsp + 400]",
        "vmovdqu ymm11, [rsp + 432]",
        "vmovdqu ymm12, [rsp + 464]",
        "vmovdqu ymm13, [rsp + 496]",
        "vmovdqu ymm14, [rsp + 528]",
        "vmovdqu ymm15, [rsp + 560]",
        "6:",
        "ldmxcsr [rsp + 56]",
        "movdqu xmm6, [rsp + 32]",
        "add rsp, 1128",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rsi",
        "pop rdi",
        "pop rbp",
        "pop rbx",
        "ret",
        switch = sym switch,
    );
}

pub(crate) unsafe fn prepare(context: *mut Context, stack: *mut Stack, entry: extern "efiapi" fn() -> !) {
    let top = stack.cast::<u8>().add(STACK_BYTES) as usize;
    // RET enters the thread with RSP % 16 == 8, a dummy return slot and
    // 32 bytes of Win64 home space. The entry function must never return.
    let sp = (top - 48) as *mut usize;
    sp.write(entry as usize);
    sp.add(1).write(0);
    addr_of_mut!((*context).regs).cast::<u64>().write(sp as u64);
    let cr4:u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack,preserves_flags));
    if cr4 & (1<<18) != 0 {
        let area=addr_of_mut!((*context).extended);
        core::ptr::write_bytes(area,0,1);
        asm!("xsave64 [{}]", in(reg) area, in("eax") 7u32, in("edx") 0u32,
            options(nostack,preserves_flags));
    } else {
        let fx = addr_of_mut!((*context).fx);
        asm!("fxsave64 [{}]", in(reg) fx, options(nostack, preserves_flags));
    }
}

fn require(ok: bool) {
    if !ok { serial::line("THREAD_SELF_TEST_FAILED"); crate::halt(); }
}
fn step(expected: usize) {
    require(SEQUENCE.compare_exchange(expected - 1, expected, Ordering::SeqCst, Ordering::SeqCst).is_ok());
}
fn on_stack(local: *const u64, base: *mut Stack) -> bool {
    let addr = local as usize;
    let base = base as usize;
    let sp: usize;
    unsafe { asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags)); }
    addr >= base && addr <= base + STACK_BYTES - 8 && sp >= base && sp < base + STACK_BYTES
}
extern "efiapi" fn thread_a() -> ! {
    unsafe {
        let mut local = 0u64;
        let p = addr_of_mut!(local);
        write_volatile(p, 0xa123_4567_89ab_cdef);
        require(on_stack(p, addr_of_mut!(A_STACK)));
        step(1);
        require(probe(addr_of_mut!(A), addr_of_mut!(B), 0x1122_3344_5566_7701) == 1);
        REGISTER_TESTS.fetch_add(1, Ordering::SeqCst);
        require(on_stack(p, addr_of_mut!(A_STACK)) && read_volatile(p) == 0xa123_4567_89ab_cdef);
        step(3);
        switch(addr_of_mut!(A), addr_of_mut!(B));
        require(on_stack(p, addr_of_mut!(A_STACK)) && read_volatile(p) == 0xa123_4567_89ab_cdef);
        step(5);
        switch(addr_of_mut!(A), addr_of_mut!(B));
        require(false); crate::halt()
    }
}
extern "efiapi" fn thread_b() -> ! {
    unsafe {
        let mut local = 0u64;
        let p = addr_of_mut!(local);
        write_volatile(p, 0xb123_4567_89ab_cdef);
        require(on_stack(p, addr_of_mut!(B_STACK)));
        step(2);
        require(probe(addr_of_mut!(B), addr_of_mut!(MAIN), 0x8877_6655_4433_2202) == 1);
        REGISTER_TESTS.fetch_add(1, Ordering::SeqCst);
        require(on_stack(p, addr_of_mut!(B_STACK)) && read_volatile(p) == 0xb123_4567_89ab_cdef);
        step(4);
        switch(addr_of_mut!(B), addr_of_mut!(MAIN));
        require(on_stack(p, addr_of_mut!(B_STACK)) && read_volatile(p) == 0xb123_4567_89ab_cdef);
        step(6);
        switch(addr_of_mut!(B), addr_of_mut!(MAIN));
        require(false); crate::halt()
    }
}

/// One-shot test after timer self-test (IF=0, APIC timer stopped).
/// No scheduler, preemption, AVX/XSAVE, user-mode or SMP yet.
pub unsafe fn self_test() -> bool {
    let (cr0, cr4, flags): (u64, u64, u64);
    asm!("mov {}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
    asm!("mov {}, cr4", out(reg) cr4, options(nomem, nostack, preserves_flags));
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    if __cpuid(1).edx & (1 << 24) == 0 || cr0 & 0x0c != 0 || cr4 & (1 << 9) == 0 || flags & (1 << 9) != 0 { return false; }
    SEQUENCE.store(0, Ordering::SeqCst);
    REGISTER_TESTS.store(0, Ordering::SeqCst);
    prepare(addr_of_mut!(A), addr_of_mut!(A_STACK), thread_a);
    prepare(addr_of_mut!(B), addr_of_mut!(B_STACK), thread_b);
    if probe(addr_of_mut!(MAIN), addr_of_mut!(A), 0x1234_5678_90ab_cd03) != 1 { return false; }
    if SEQUENCE.load(Ordering::SeqCst) != 2 || !crate::cpu::on_boot_stack() { return false; }
    switch(addr_of_mut!(MAIN), addr_of_mut!(A));
    if SEQUENCE.load(Ordering::SeqCst) != 4 || !crate::cpu::on_boot_stack() || REGISTER_TESTS.load(Ordering::SeqCst) != 2 { return false; }
    serial::line("THREAD_REGISTER_SELF_TEST_OK");
    switch(addr_of_mut!(MAIN), addr_of_mut!(A));
    if SEQUENCE.load(Ordering::SeqCst) != 6 || !crate::cpu::on_boot_stack() { return false; }
    serial::line("THREAD STACKS: 2");
    serial::line("THREAD_STACK_SELF_TEST_OK");
    serial::line("THREAD SEQUENCE: 6");
    serial::line("THREAD_SWITCH_SELF_TEST_OK");
    true
}
