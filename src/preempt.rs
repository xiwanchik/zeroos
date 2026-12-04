//! Bounded BSP-only preemption test. Independent asynchronous IRQ contexts;
//! never reuse the cooperative ABI context as an interrupt frame.
use core::{arch::{asm, naked_asm}, ptr::addr_of_mut, sync::atomic::{AtomicU64, Ordering}};
use crate::{serial, timer};

const STACK_BYTES: usize = 32 * 1024;
#[repr(C, align(16))]
struct Stack([u8; STACK_BYTES]);
#[repr(C, align(16))]
struct Fx([u8; 512]);
static mut A_STACK: Stack = Stack([0; STACK_BYTES]);
static mut B_STACK: Stack = Stack([0; STACK_BYTES]);
static mut SAVED_SP: [u64; 3] = [0; 3];
static mut FX: [Fx; 3] = [const { Fx([0; 512]) }; 3];
static mut CURRENT: u64 = 0;
static mut IRQ_COUNT: u64 = 0;
static mut LAST: [u64; 3] = [0; 3];
static mut SLICES: [u64; 3] = [0; 3];
static WORK_A: AtomicU64 = AtomicU64::new(0);
static WORK_B: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static DONE: AtomicU64 = AtomicU64::new(0);

// 15 GPR pushes, followed by the CPU's five-qword long-mode IRQ frame.
// Save FP/SSE to independent aligned areas; no Rust call in the IRQ.
// Schedule: main -> A -> B -> A -> B -> A -> B -> A -> B -> main.
#[unsafe(naked)]
pub(crate) unsafe extern "efiapi" fn irq() {
    naked_asm!(
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        // acknowledge APIC before any return, including late IRQs
        "mov rax, qword ptr [rip + {base}]", "test rax, rax", "jz 2f",
        "mov dword ptr [rax + 0xb0], 0", "jmp 3f",
        "2:", "mov ecx, 0x80b", "xor eax, eax", "xor edx, edx", "wrmsr",
        "3:", "cmp qword ptr [rip + {done}], 0", "jne 9f",
        "inc qword ptr [rip + {count}]",
        "mov rbx, qword ptr [rip + {current}]",
        "lea rax, [rip + {saved}]", "mov [rax + rbx*8], rsp",
        "lea rax, [rip + {fx}]", "mov rcx, rbx", "shl rcx, 9", "fxsave64 [rax + rcx]",
        // Validate that each worker made progress during its previous time slice.
        "test rbx, rbx", "jz 5f",
        "mov rdx, qword ptr [rip + {work_a}]", "cmp rbx, 1", "je 4f",
        "mov rdx, qword ptr [rip + {work_b}]",
        "4:", "lea rax, [rip + {last}]", "cmp rdx, [rax + rbx*8]", "ja 6f",
        "mov qword ptr [rip + {failed}], 1",
        "6:", "mov [rax + rbx*8], rdx", "lea rax, [rip + {slices}]", "inc qword ptr [rax + rbx*8]",
        "5:", "cmp qword ptr [rip + {count}], 9", "je 7f",
        "mov ebx, 3", "sub rbx, qword ptr [rip + {current}]", // 1->2, 2->1, 0 handled below
        "cmp ebx, 3", "jne 8f", "mov ebx, 1", "jmp 8f",
        "7:", "xor ebx, ebx", "mov qword ptr [rip + {done}], 1",
        "8:", "mov qword ptr [rip + {current}], rbx",
        "lea rax, [rip + {fx}]", "mov rcx, rbx", "shl rcx, 9", "fxrstor64 [rax + rcx]",
        "lea rax, [rip + {saved}]", "mov rsp, [rax + rbx*8]",
        "9:", "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        base = sym timer::MMIO_BASE, done = sym DONE, count = sym IRQ_COUNT, current = sym CURRENT,
        saved = sym SAVED_SP, fx = sym FX, work_a = sym WORK_A, work_b = sym WORK_B,
        last = sym LAST, failed = sym FAILED, slices = sym SLICES,
    );
}

// CPU-bound workers never yield or call Rust. Distinct GPR and SIMD/MXCSR
// signatures detect corruption across asynchronous interrupts. The live
// stack slot is above the interrupt frame, not in the red zone.
macro_rules! worker {
    ($name:ident, $tag:expr, $mxcsr:expr, $work:ident) => {
        #[unsafe(naked)]
        unsafe extern "efiapi" fn $name() -> ! {
            naked_asm!(
                "sub rsp, 16", "mov dword ptr [rsp], {mxcsr}", "ldmxcsr [rsp]",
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
                "lock inc qword ptr [rip + {work}]", "jmp 2b",
                "3:", "mov qword ptr [rip + {failed}], 1", "4:", "pause", "jmp 4b",
                tag = const $tag, mxcsr = const $mxcsr, work = sym $work, failed = sym FAILED,
            );
        }
    };
}
worker!(worker_a, 0x13572468, 0x1f80, WORK_A);
worker!(worker_b, 0x24681357, 0x3f80, WORK_B);

unsafe fn prepare(slot: usize, stack: *mut Stack, entry: unsafe extern "efiapi" fn() -> !) {
    let top = stack.cast::<u8>().add(STACK_BYTES) as u64;
    let sp = (top - 160) as *mut u64;
    for i in 0..15 { sp.add(i).write(0); }
    sp.add(15).write(entry as usize as u64); // RIP
    sp.add(16).write(0x08); // CS
    sp.add(17).write(0x202); // RFLAGS, IF=1
    sp.add(18).write(top); // RSP
    sp.add(19).write(0x10); // SS
    addr_of_mut!(SAVED_SP).cast::<u64>().add(slot).write(sp as u64);
    let fx = addr_of_mut!(FX).cast::<Fx>().add(slot);
    asm!("fxsave64 [{}]", in(reg) fx, options(nostack, preserves_flags));
}

pub unsafe fn self_test() -> bool {
    // One-shot boot test. Timer calibration and cooperative tests already passed.
    let flags: u64;
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    if flags & 0x200 != 0 { return false; }
    prepare(1, addr_of_mut!(A_STACK), worker_a);
    prepare(2, addr_of_mut!(B_STACK), worker_b);
    let Some(rate) = timer::start_preempt(irq) else { return false; };
    let start = timer::tsc();
    asm!("sti", options(nostack));
    while DONE.load(Ordering::Acquire) == 0 {
        if timer::tsc().wrapping_sub(start) > rate.saturating_mul(3) { break; }
        core::hint::spin_loop();
    }
    asm!("cli", options(nostack));
    timer::stop_preempt();
    let a = WORK_A.load(Ordering::Relaxed);
    let b = WORK_B.load(Ordering::Relaxed);
    let count = core::ptr::read_volatile(core::ptr::addr_of!(IRQ_COUNT));
    let slices = core::ptr::read_volatile(core::ptr::addr_of!(SLICES));
    serial::write("PREEMPT IRQ COUNT: "); serial::number(count); serial::line("");
    serial::write("PREEMPT WORK A: "); serial::number(a); serial::line("");
    serial::write("PREEMPT WORK B: "); serial::number(b); serial::line("");
    if DONE.load(Ordering::Relaxed) != 1 || count != 9 || slices != [0, 4, 4] || a == 0 || b == 0 { return false; }
    serial::line("PREEMPT_PROGRESS_SELF_TEST_OK");
    if FAILED.load(Ordering::Relaxed) != 0 { return false; }
    serial::line("PREEMPT_REGISTER_SELF_TEST_OK");
    if !crate::cpu::on_boot_stack() { return false; }
    serial::line("PREEMPT_RETURN_SELF_TEST_OK");
    true
}
