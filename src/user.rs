//! Trusted Ring-3 tasks on BSP, APs stopped; interrupts enabled only in timed user slices.
//! Bounded syscall ABI for one trusted payload; not a general process sandbox.
use core::{arch::{asm, naked_asm}, ptr::{addr_of, addr_of_mut, read_volatile, write_volatile}};
use crate::{cpu, memory::EarlyAllocator, paging, serial};

// Kernel and independently compiled user SDK share numeric ABI constants.
#[path = "../apps/abi.rs"]
pub(crate) mod abi;

#[path = "user_stdio.rs"]
mod stdio;
#[path = "user_surface.rs"]
pub(crate) mod surface;

#[path = "user_principal.rs"]
mod principal;

#[path = "tasktable_pair.rs"]
pub(crate) mod pair;
#[path = "tasktable_migration.rs"]
pub(crate) mod migration;

const PAYLOAD: &[u8] = include_bytes!("user_payload.bin");
const EXIT_RETURN_OFFSET: u64 = 268;
const MAGIC: u64 = 0x5a45_4f52_494e_4733;
static mut ACTIVE_PID: u64 = 1;
// BSP only, installed with the active process and cleared on return.
static mut ACTIVE_UID: u64 = 0;
static mut KERNEL_SP: u64 = 0;
static mut CODE_VA: u64 = 0;
static mut PROTECTED_VA: u64 = 0;
static mut FAULTS: u64 = 0;
// BSP only, IF=0, no concurrent writers. [pid, unknown, writes, bad address, bad length].
static mut CALLS: [u64; 5] = [0; 5];
static mut USER_PHYS: [u64; 2] = [0; 2];

static mut GFX_BATCH: Option<crate::graphics::Batch> = None;
static mut USER_EXTRA: [u64; 16] = [0; 16];

fn user_read_phys(base: u64, ptr: u64, phys: &[u64; 2], extra: &[u64; 16]) -> Option<u64> {
    let delta = ptr.checked_sub(base)?;
    let page = delta / 4096;
    let p = match page { 0 => phys[0], 2 => phys[1], 16..=31 => extra[(page-16) as usize], _ => return None };
    if p == 0 { return None; }
    p.checked_add(delta % 4096)
}
fn valid_user_read(base: u64, ptr: u64, len: u64, phys: &[u64; 2], extra: &[u64; 16]) -> bool {
    let Some(end) = ptr.checked_add(len) else { return false; };
    (ptr..end).all(|p| user_read_phys(base,p,phys,extra).is_some())
}

unsafe extern "efiapi" fn syscall_dispatch(number: u64, ptr: u64, len: u64) -> u64 {
    // Scalar-only, before legacy diagnostic syscall counters; no grants.
    if number == abi::QUERY { return abi::query(ptr, len); }
    if number == abi::GETUID { return abi::identity(read_volatile(addr_of!(ACTIVE_UID)),ptr,len); }
    let base = read_volatile(addr_of!(CODE_VA));
    let phys = read_volatile(addr_of!(USER_PHYS));
    let extra = read_volatile(addr_of!(USER_EXTRA));
    if number == crate::graphics::SYSCALL {
        // This capability is enabled only around the dedicated graphics process.
        if let Some(mut batch) = read_volatile(addr_of!(GFX_BATCH)) {
            let result = if len != crate::graphics::REQUEST_SIZE {batch.reject(-22)}
                else if !valid_user_read(base,ptr,len,&phys,&extra) {batch.reject(-14)}
                else {
                    let mut raw=[0u8;20];
                    for (i,b) in raw.iter_mut().enumerate(){
                        let Some(p)=user_read_phys(base,ptr+i as u64,&phys,&extra) else {return -14i64 as u64;};
                        *b=read_volatile(p as *const u8);
                    }
                    batch.push(raw)
                };
            write_volatile(addr_of_mut!(GFX_BATCH),Some(batch));
            return result;
        }
        // Fall through to the existing ENOSYS accounting for other processes.
    }
    if number==pair::SYSCALL { if let Some(result)=pair::bsp_step(ptr,len) { return result; } }
    let (result, bucket) = match number {
        abi::GETPID => (read_volatile(addr_of!(ACTIVE_PID)), 0),
        abi::WRITE if len == 0 => (0, 2),
        abi::WRITE if len > abi::MAX_WRITE => (-22i64 as u64, 4),
        abi::WRITE if !valid_user_read(base, ptr, len, &phys, &extra) => (-14i64 as u64, 3),
        abi::WRITE => {
            // Copy from the supervisor-only identity alias of the validated page.
            // No direct user dereference (including when SMAP is enabled).
            for i in 0..len {
                let Some(source) = user_read_phys(base,ptr+i,&phys,&extra) else { return -14i64 as u64; };
                serial::write_byte(read_volatile(source as *const u8));
            }
            (len, 2)
        }
        _ => (-38i64 as u64, 1),
    };
    let count = addr_of_mut!(CALLS).cast::<u64>().add(bucket);
    write_volatile(count, read_volatile(count) + 1);
    result
}
// Exit status, RIP, CS, RSP, SS, handler RSP
static mut RETURN_FRAME: [u64; 6] = [0; 6];

// EFI ABI: RCX=user RIP, RDX=user RSP, R8=supervisor probe VA.
// Save caller nonvolatile registers and FPU/SSE before entering the fixed test payload.
#[unsafe(naked)]
unsafe extern "efiapi" fn enter(_entry: u64, _stack: u64, _probe: u64) {
    naked_asm!(
        "pushfq", "push rbx", "push rbp", "push rdi", "push rsi",
        "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov [rip + {saved}], rsp", "mov r9, rcx",
        "push 0x2b", "push rdx", "push 2", "push 0x33", "push rcx",
        "mov ax, 0x2b", "mov ds, ax", "mov es, ax",
        "xor eax, eax", "xor ebx, ebx", "xor ecx, ecx", "xor edx, edx", "xor ebp, ebp",
        "xor edi, edi", "xor esi, esi", "xor r10d, r10d", "xor r11d, r11d",
        "xor r12d, r12d", "xor r13d, r13d", "xor r14d, r14d", "xor r15d, r15d", "iretq",
        saved = sym KERNEL_SP,
    );
}

// Exact expected user fault instructions only. Do not recover kernel faults or
// arbitrary user faults. Hardware error frame: error, RIP, CS, RFLAGS, RSP, SS.
#[unsafe(naked)]
unsafe extern "efiapi" fn user_pf() {
    naked_asm!(
        "cmp qword ptr [rsp + 16], 0x33", "jne 9f",
        "mov rax, cr2", "mov rcx, [rip + {code}]",
        "cmp [rsp + 8], rcx", "jne 3f",
        "cmp qword ptr [rsp], 5", "jne 9f",
        "cmp rax, [rip + {probe}]", "jne 9f",
        "cmp qword ptr [rip + {faults}], 0", "jne 9f",
        "mov qword ptr [rip + {faults}], 1", "add qword ptr [rsp + 8], 3", "jmp 5f",
        "3:", "add rcx, 3", "cmp [rsp + 8], rcx", "jne 9f",
        "cmp qword ptr [rsp], 7", "jne 9f", "cmp rax, [rip + {code}]", "jne 9f",
        "cmp qword ptr [rip + {faults}], 1", "jne 9f",
        "mov qword ptr [rip + {faults}], 3", "add qword ptr [rsp + 8], 4",
        "5:", "add rsp, 8", "iretq",
        "9:", "jmp {fatal}",
        code = sym CODE_VA, probe = sym PROTECTED_VA, faults = sym FAULTS, fatal = sym cpu::page_fault,
    );
}

// P1 resumable context: trusted BSP-only slices; IF=1 only for timed user tasks.
// Hardware return frame follows the 15 saved GPRs. The FX image is aligned.
// No suspended kernel frames: a slice returns to the caller before another runs.
#[repr(C, align(64))]
struct UserExtended([u8;832]);
#[repr(C, align(16))]
struct ResumeContext { frame: [u64; 20], fx: [u8; 512], timed: bool, use_xsave: bool, extended: UserExtended }
const _: () = {
    assert!(core::mem::offset_of!(ResumeContext,fx)==160);
    assert!(core::mem::offset_of!(ResumeContext,extended)==704);
    assert!(core::mem::align_of::<ResumeContext>()==64);
};
static mut CONTEXT_YIELDED: u64 = 0;
static mut CONTEXT_ENTRY_SP: u64 = 0;
impl ResumeContext {
    fn new(entry: u64, stack: u64) -> Self {
        let mut c = Self { frame: [0; 20], fx: [0; 512], timed: false, use_xsave: false, extended:UserExtended([0;832]) };
        c.frame[15..].copy_from_slice(&[entry, 0x33, 2, stack, 0x2b]);
        c.fx[..2].copy_from_slice(&0x037fu16.to_le_bytes());
        c.fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
        c
    }
    fn timed(entry: u64, stack: u64) -> Self {
        let mut c = Self::new(entry, stack);
        c.timed = true;
        c.frame[17] |= 0x200;
        c
    }
    // Only at task creation, never on a resumed context. Use an explicit
    // standard image of all three enabled components, with architectural
    // reset FP controls, empty x87 stack and zero XMM/YMM data.
    fn select_xsave(&mut self, enabled:bool) {
        self.use_xsave=enabled;
        self.extended.0.fill(0);
        if enabled {
            self.extended.0[..2].copy_from_slice(&0x037fu16.to_le_bytes());
            self.extended.0[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
            self.extended.0[512]=7;
        }
    }
    fn valid(&self, p: &Process) -> bool {
        self.frame[16] == 0x33 && self.frame[19] == 0x2b
            && self.frame[17] & 0x202 == (if self.timed { 0x202 } else { 2 })
            && self.frame[15] >= p.space.code && self.frame[15] < p.space.code + 4096
            && self.frame[18] >= p.space.stack_top - 4096 && self.frame[18] <= p.space.stack_top
            && (!self.use_xsave || crate::runtime_context::valid_xsave_image(&self.extended.0))
    }
}

#[unsafe(naked)]
unsafe extern "efiapi" fn resume_enter(_context: *mut ResumeContext) {
    naked_asm!(
        "pushfq", "push rbx", "push rbp", "push rdi", "push rsi",
        "push r12", "push r13", "push r14", "push r15",
        "sub rsp, 512", "fxsave64 [rsp]", "mov [rip + {saved}], rsp",
        "mov rsi, rcx",
        // OSXSAVE is live only in the bounded BSP task scope. Keep the
        // legacy saved RSP; place an aligned standard image immediately below.
        "mov rax, cr4", "test eax, 0x40000", "jz 2f",
        "lea r10, [rsp - 832]", "and r10, -64", "mov rsp, r10",
        "mov qword ptr [r10 + 512], 0", "mov qword ptr [r10 + 520], 0", "mov qword ptr [r10 + 528], 0", "mov qword ptr [r10 + 536], 0", "mov qword ptr [r10 + 544], 0", "mov qword ptr [r10 + 552], 0", "mov qword ptr [r10 + 560], 0", "mov qword ptr [r10 + 568], 0",
        "mov eax, 7", "xor edx, edx", "xsave64 [rsp]",
        "mov eax, 7", "xrstor64 [rsi + 704]", "jmp 3f",
        "2:", "fxrstor64 [rsi + 160]",
        "3:", "sub rsp, 160",
        "mov rdi, rsp", "mov ecx, 20", "cld", "rep movsq",
        "mov ax, 0x2b", "mov ds, ax", "mov es, ax",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        saved = sym KERNEL_SP,
    );
}

#[unsafe(naked)]
unsafe extern "efiapi" fn yield_finish() {
    naked_asm!(
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "mov eax, 1", "cpuid", "shr ebx, 24", "and ebx, 0xff", "shl rbx, 3",
        "lea rdi, [rip + {active}]", "add rdi, rbx", "mov rdi, [rdi]",
        "test rdi, rdi", "je 9f",
        "lea rax, [rsp + 120]", "mov [rip + {entry_sp}], rax",
        "mov qword ptr [rip + {yielded}], 1",
        "cmp qword ptr [rsp + 112], 35", "jne 4f", "mov qword ptr [rip + {yielded}], 3", "jmp 5f",
        "4:", "cmp qword ptr [rsp + 112], 61", "jne 6f", "mov qword ptr [rip + {yielded}], 4", "jmp 5f",
        "6:", "cmp qword ptr [rsp + 112], 0x5b01", "jne 5f", "mov qword ptr [rip + {yielded}], 5", "5:",
        "cmp qword ptr [rsp + 112], 0x5b02", "jne 1f", "mov qword ptr [rip + {yielded}], 6", "1:",
        "cmp qword ptr [rsp + 112], 0x5b03", "jne 2f", "mov qword ptr [rip + {yielded}], 7", "2:",
        "cmp qword ptr [rsp + 112], 0x5b04", "jne 3f", "mov qword ptr [rip + {yielded}], 8", "3:",
        "cmp qword ptr [rsp + 112], 0x5b06", "jne 1f", "mov qword ptr [rip + {yielded}], 9", "1:",
        "mov qword ptr [rsp + 112], 0", // return value, adjusted by scheduler on invalid request
        "fxsave64 [rdi + 160]",
        "mov rax, cr4", "test eax, 0x40000", "jz 7f",
        "mov eax, 7", "xor edx, edx", "xsave64 [rdi + 704]", "7:",
        "mov rsi, rsp", "mov ecx, 20", "cld", "rep movsq",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [rip + {saved}]",
        "mov rax, cr4", "test eax, 0x40000", "jz 8f",
        "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]", "8:",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "ud2",
        active = sym crate::cpu::ACTIVE_CONTEXT_SLOTS, yielded = sym CONTEXT_YIELDED, saved = sym KERNEL_SP,
        entry_sp = sym CONTEXT_ENTRY_SP,
    );
}

// LAPIC one-shot IRQ: only Ring 3 may be interrupted. All GPRs are saved
// before acknowledging the timer. Return to the suspended kernel caller, not
// directly to another task. The caller restores CR3/TSS and masks the timer.
#[unsafe(naked)]
unsafe extern "efiapi" fn user_timer_irq() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push rax", "push rcx", "push rdx", "push rbx", "push rbp", "push rsi", "push rdi",
        "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
        "mov eax, 1", "cpuid", "shr ebx, 24", "and ebx, 0xff", "shl rbx, 3",
        "lea rdi, [rip + {active}]", "add rdi, rbx", "mov rdi, [rdi]",
        "test rdi, rdi", "je 9f",
        "lea rax, [rsp + 120]", "mov [rip + {entry_sp}], rax",
        "fxsave64 [rdi + 160]",
        "mov rax, cr4", "test eax, 0x40000", "jz 7f",
        "mov eax, 7", "xor edx, edx", "xsave64 [rdi + 704]", "7:",
        "mov rsi, rsp", "mov ecx, 20", "cld", "rep movsq",
        "mov rax, qword ptr [rip + {base}]", "test rax, rax", "jz 2f",
        "mov dword ptr [rax + 0xb0], 0", "jmp 3f",
        "2:", "mov ecx, 0x80b", "xor eax, eax", "xor edx, edx", "wrmsr",
        "3:", "mov qword ptr [rip + {yielded}], 2",
        "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [rip + {saved}]",
        "mov rax, cr4", "test eax, 0x40000", "jz 8f",
        "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]", "8:",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "ud2",
        active = sym crate::cpu::ACTIVE_CONTEXT_SLOTS, yielded = sym CONTEXT_YIELDED, saved = sym KERNEL_SP,
        entry_sp = sym CONTEXT_ENTRY_SP, base = sym crate::timer::MMIO_BASE,
    );
}

// INT 0x80 enters via TSS.RSP0. RAX=number, RDX/R8=arguments.
// Returning calls preserve every GPR except RAX and FPU/SSE; exit restores caller.
#[unsafe(naked)]
unsafe extern "efiapi" fn user_exit() {
    naked_asm!(
        "cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "cmp rax, 60", "je 2f",
        "cmp rax, 24", "je 3f", "cmp rax, 35", "je 3f", "cmp rax, 61", "je 3f", "cmp rax, 0x5b01", "je 3f", "cmp rax, 0x5b02", "je 3f", "cmp rax, 0x5b03", "je 3f", "cmp rax, 0x5b04", "je 3f", "cmp rax, 0x5b06", "jne 1f",
        "3:", "push rax", "push rdx", "push rcx", "push rbx", "push rdi",
        "mov eax, 1", "cpuid", "shr ebx, 24", "and ebx, 0xff", "shl rbx, 3",
        "lea rdi, [rip + {active}]", "add rdi, rbx", "mov rdi, [rdi]",
        "test rdi, rdi", "jne 4f",
        "pop rdi", "pop rbx", "pop rcx", "pop rdx", "pop rax", "jmp 1f",
        "4:", "pop rdi", "pop rbx", "pop rcx", "pop rdx", "pop rax", "jmp {yield_gate}",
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
        "call {dispatch}", "mov [rbx + 656], rax",
        "mov eax, 7", "xor edx, edx", "xrstor64 [rsp + 32]",
        "mov rsp, rbx", "jmp 6f",
        "5:", "call {dispatch}", "mov [rsp + 656], rax",
        "6:", "fxrstor64 [rsp + 32]", "add rsp, 544",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop r11", "pop r10", "pop r9", "pop r8",
        "pop rdi", "pop rsi", "pop rbp", "pop rbx", "pop rdx", "pop rcx", "pop rax", "iretq",
        "2:", "mov [rip + {frame}], rdx", "mov rax, [rsp]", "mov [rip + {frame} + 8], rax",
        "mov rax, [rsp + 8]", "mov [rip + {frame} + 16], rax",
        "mov rax, [rsp + 24]", "mov [rip + {frame} + 24], rax",
        "mov rax, [rsp + 32]", "mov [rip + {frame} + 32], rax",
        "mov [rip + {frame} + 40], rsp",
        "cld", "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [rip + {saved}]",
        "mov rax, cr4", "test eax, 0x40000", "jz 8f",
        "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]", "8:",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        "9:", "ud2",
        frame = sym RETURN_FRAME, saved = sym KERNEL_SP, dispatch = sym syscall_dispatch,
        active = sym crate::cpu::ACTIVE_CONTEXT_SLOTS, yield_gate = sym yield_finish,
    );
}

pub unsafe fn self_test(a: &mut EarlyAllocator<'_>) -> bool {
    let flags: u64;
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    if flags & 0x200 != 0 { return false; }
    let old = paging::current_cr3();
    let Some(space) = paging::user_space(a, PAYLOAD) else { return false; };
    let probe = cpu::boot_stack_top() as u64 - 8;
    // The address is present in the inherited supervisor mappings.
    if !paging::identity_writable(probe) { return false; }
    write_volatile(addr_of_mut!(ACTIVE_PID), 1);
    write_volatile(addr_of_mut!(ACTIVE_UID), abi::UID_GUEST);
    write_volatile(addr_of_mut!(CODE_VA), space.code);
    write_volatile(addr_of_mut!(PROTECTED_VA), probe);
    write_volatile(addr_of_mut!(FAULTS), 0);
    write_volatile(addr_of_mut!(CALLS), [0; 5]);
    write_volatile(addr_of_mut!(USER_PHYS), [space.code_phys, space.stack_phys]);
    write_volatile(addr_of_mut!(RETURN_FRAME), [0; 6]);
    paging::switch_test_root(space.root);
    if paging::current_cr3() != space.root { paging::switch_test_root(old); return false; }
    serial::line("USER_ROOT_SELF_TEST_OK");
    cpu::install_user_test_gates(user_pf, user_exit);
    enter(space.code, space.stack_top, probe);
    write_volatile(addr_of_mut!(ACTIVE_UID), 0);
    cpu::restore_user_test_gates();
    paging::switch_test_root(old);
    let frame = read_volatile(addr_of!(RETURN_FRAME));
    let faults = read_volatile(addr_of!(FAULTS));
    let cs: u16;
    asm!("mov {cs:x}, cs", cs = out(reg) cs, options(nostack, preserves_flags));
    if frame[2] != 0x33 || frame[4] != 0x2b || frame[1] != space.code + EXIT_RETURN_OFFSET || cs != 8 { return false; }
    serial::line("USER_CPL_SELF_TEST_OK");
    if faults != 3 { return false; }
    serial::line("USER_SUPERVISOR_READ_FAULT_SELF_TEST_OK");
    serial::line("USER_CODE_WRITE_FAULT_SELF_TEST_OK");
    if frame[0] != MAGIC || frame[3] != space.stack_top || !cpu::on_ring0_entry_stack(frame[5])
        || read_volatile((space.stack_phys + 4088) as *const u64) != MAGIC { return false; }
    serial::line("USER_GATE_STACK_SELF_TEST_OK");
    if paging::current_cr3() != old || !cpu::on_boot_stack() { return false; }
    serial::line("USER_RETURN_SELF_TEST_OK");
    let calls = read_volatile(addr_of!(CALLS));
    if calls != [1, 1, 2, 3, 1] { return false; }
    // Successful exit token is reached only after checking all return values and GPR/XMM probes.
    serial::line("USER_SYSCALL_RETURN_SELF_TEST_OK");
    serial::line("USER_SYSCALL_WRITE_SELF_TEST_OK");
    serial::line("USER_SYSCALL_BAD_POINTER_SELF_TEST_OK");
    serial::line("USER_SYSCALL_UNKNOWN_SELF_TEST_OK");
    serial::line("USER_SYSCALL_CONTEXT_SELF_TEST_OK");
    serial::line("USER_SYSCALL_EXIT_SELF_TEST_OK");
    serial::write("USER RETURNING SYSCALLS: "); serial::number(calls.iter().sum()); serial::line("");
    serial::write("USER STACK NX: "); serial::number(space.nx as u64); serial::line("");
    true
}

// Only installed for a running BSP process. Normalize to vector,error,RIP,CS,
// RFLAGS,RSP,SS; a kernel-mode fault always goes to the existing fatal handler.
// Faults do not resume user execution. No Rust call on the exception stack.
static mut PROCESS_FAULT: [u64; 8] = [255, 0, 0, 0, 0, 0, 0, 0];
#[unsafe(naked)]
unsafe extern "efiapi" fn process_de() {
    naked_asm!("cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push 0", "push 0", "jmp {finish}", "9:", "jmp {fatal}",
        finish = sym process_fault_finish, fatal = sym cpu::divide,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn process_ud() {
    naked_asm!("cmp qword ptr [rsp + 8], 0x33", "jne 9f",
        "push 0", "push 6", "jmp {finish}", "9:", "jmp {fatal}",
        finish = sym process_fault_finish, fatal = sym cpu::invalid_opcode,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn process_gp() {
    naked_asm!("cmp qword ptr [rsp + 16], 0x33", "jne 9f",
        "push 13", "jmp {finish}", "9:", "jmp {fatal}",
        finish = sym process_fault_finish, fatal = sym cpu::general_protection,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn process_pf() {
    naked_asm!("cmp qword ptr [rsp + 16], 0x33", "jne 9f",
        "push 14", "jmp {finish}", "9:", "jmp {fatal}",
        finish = sym process_fault_finish, fatal = sym cpu::page_fault,
    );
}
// Synchronous faults/traps with the same normalized frame as DE/UD/GP/PF.
// Never unwind a kernel-origin fault as if it were a user task.
macro_rules! process_extra_fault {
    ($name:ident, $vector:expr, no_error) => {
        #[unsafe(naked)]
        unsafe extern "efiapi" fn $name() {
            naked_asm!("cmp qword ptr [rsp + 8], 0x33", "jne 9f",
                "push 0", "push {vector}", "jmp {finish}", "9:", "jmp {fatal}",
                vector = const $vector, finish = sym process_fault_finish, fatal = sym cpu::unexpected);
        }
    };
    ($name:ident, $vector:expr, error) => {
        #[unsafe(naked)]
        unsafe extern "efiapi" fn $name() {
            naked_asm!("cmp qword ptr [rsp + 16], 0x33", "jne 9f",
                "push {vector}", "jmp {finish}", "9:", "jmp {fatal}",
                vector = const $vector, finish = sym process_fault_finish, fatal = sym cpu::unexpected);
        }
    };
}
process_extra_fault!(process_db, 1, no_error);
process_extra_fault!(process_bp, 3, no_error);
process_extra_fault!(process_of, 4, no_error);
process_extra_fault!(process_br, 5, no_error);
process_extra_fault!(process_nm, 7, no_error);
process_extra_fault!(process_ts, 10, error);
process_extra_fault!(process_np, 11, error);
process_extra_fault!(process_ss, 12, error);
process_extra_fault!(process_mf, 16, no_error);
process_extra_fault!(process_ac, 17, error);
process_extra_fault!(process_xm, 19, no_error);
#[unsafe(naked)]
unsafe extern "efiapi" fn process_fault_finish() {
    naked_asm!(
        "mov rax, [rsp]", "mov [rip + {record}], rax",
        "mov rax, [rsp + 8]", "mov [rip + {record} + 8], rax",
        "mov rax, [rsp + 16]", "mov [rip + {record} + 16], rax",
        "mov rax, [rsp + 24]", "mov [rip + {record} + 24], rax",
        "mov rax, [rsp + 40]", "mov [rip + {record} + 32], rax",
        "mov rax, [rsp + 48]", "mov [rip + {record} + 40], rax",
        "mov [rip + {record} + 48], rsp", "mov rax, cr2", "mov [rip + {record} + 56], rax",
        "cld", "mov dx, 0x10", "mov ds, dx", "mov es, dx", "mov ss, dx",
        "mov rsp, [rip + {saved}]",
        "mov rax, cr4", "test eax, 0x40000", "jz 8f",
        "lea r10, [rsp - 832]", "and r10, -64",
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]", "8:",
        "fxrstor64 [rsp]", "add rsp, 512",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rsi", "pop rdi", "pop rbp", "pop rbx", "popfq", "ret",
        record = sym PROCESS_FAULT, saved = sym KERNEL_SP,
    );
}

// Sequential, BSP-only lifecycle test. No timer preemption or arbitrary ELF input.
const PROCESS_PAYLOAD: &[u8] = include_bytes!("process_payload.bin");
const PROCESS_EXIT_RETURN: u64 = 40;
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProcessState { Ready, Running, Blocked, Exited, Faulted, Cancelled }
struct Process { pid: u64, uid:u64, space: paging::UserSpace, entry: u64, state: ProcessState }
impl Process {
    // All process admission paths begin with the unprivileged guest identity.
    // Only the explicit operator-selected service role can change it before execution.
    fn guest(pid: u64, entry: u64, space: paging::UserSpace) -> Self {
        Self { pid, uid:abi::UID_GUEST, entry, space, state: ProcessState::Ready }
    }
    unsafe fn create(frames: &mut crate::allocator::Frames, pid: u64) -> Option<Self> {
        Self::create_payload(frames, pid, PROCESS_PAYLOAD)
    }
    unsafe fn create_payload(frames: &mut crate::allocator::Frames, pid: u64, payload: &[u8]) -> Option<Self> {
        let space = paging::process_space(frames, payload)?;
        // Seed the expected PID only; the payload must observe a zeroed data word.
        write_volatile((space.stack_phys + 4088) as *mut u64, pid);
        Some(Self::guest(pid, space.code, space))
    }
    unsafe fn data(&self) -> u64 { read_volatile((self.space.stack_phys + 4080) as *const u64) }
    unsafe fn execute(&mut self) -> bool { self.execute_inner(None) }
    unsafe fn execute_inner(&mut self, context: Option<&mut ResumeContext>) -> bool {
        let apic = execution_apic_id();
        if self.state != ProcessState::Ready || read_active_context_slot(apic) != Some(0) { return false; }
        if context.as_ref().is_some_and(|c| !c.valid(self)) { return false; }
        let cr4:u64;
        asm!("mov {}, cr4", out(reg) cr4, options(nostack,preserves_flags));
        // The saved image format belongs to the task. Never enter a task
        // with a different CPU ABI, even for an untimed or legacy task.
        let extended=cr4 & (1<<18)!=0;
        if extended != context.as_ref().is_some_and(|c| c.use_xsave) { return false; }
        let old = paging::current_cr3();
        let flags: u64;
        asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
        if flags & 0x200 != 0 || old == self.space.root { return false; }
        self.state = ProcessState::Running;
        write_volatile(addr_of_mut!(ACTIVE_PID), self.pid);
        write_volatile(addr_of_mut!(ACTIVE_UID), self.uid);
        write_volatile(addr_of_mut!(CODE_VA), self.space.code);
        write_volatile(addr_of_mut!(USER_PHYS), [self.space.code_phys, self.space.stack_phys]);
        write_volatile(addr_of_mut!(USER_EXTRA), self.space.extra);
        write_volatile(addr_of_mut!(CALLS), [0; 5]);
        write_volatile(addr_of_mut!(RETURN_FRAME), [0; 6]);
        paging::switch_test_root(self.space.root);
        if paging::current_cr3() != self.space.root { paging::switch_test_root(old); return false; }
        write_volatile(addr_of_mut!(PROCESS_FAULT), [255, 0, 0, 0, 0, 0, 0, 0]);
        cpu::install_process_gates(process_de, process_ud, process_gp, process_pf, user_exit);
        cpu::install_extra_process_gates([process_db, process_bp, process_of, process_br, process_nm,
            process_ts, process_np, process_ss, process_mf, process_ac, process_xm]);
        write_volatile(addr_of_mut!(CONTEXT_YIELDED), 0);
        write_volatile(addr_of_mut!(CONTEXT_ENTRY_SP), 0);
        if let Some(c) = context {
            let timed = c.timed;
            let ptr = c as *mut ResumeContext;
            if write_active_context_slot(apic, ptr as u64).is_none() { return false; }
            if timed && !crate::timer::start_user_slice(user_timer_irq) {
                serial::line("TASK_TIMER_ARM_FAILED"); crate::halt();
            }
            resume_enter(ptr);
            if timed { crate::timer::stop_preempt(); }
            if read_active_context_slot(apic) != Some(ptr as u64) { return false; }
            if write_active_context_slot(apic, 0).is_none() { return false; }
        } else {
            if read_active_context_slot(apic) != Some(0) { return false; }
            enter(self.entry, self.space.stack_top, 0);
        }
        cpu::restore_user_test_gates();
        paging::switch_test_root(old);
        write_volatile(addr_of_mut!(ACTIVE_PID), 0);
        write_volatile(addr_of_mut!(ACTIVE_UID), 0);
        write_volatile(addr_of_mut!(CODE_VA), 0);
        write_volatile(addr_of_mut!(USER_PHYS), [0; 2]);
        write_volatile(addr_of_mut!(USER_EXTRA), [0; 16]);
        self.state = if read_volatile(addr_of!(PROCESS_FAULT))[0] != 255 { ProcessState::Faulted }
            else if matches!(read_volatile(addr_of!(CONTEXT_YIELDED)), 3 | 4 | 5 | 6 | 7 | 8 | 9) { ProcessState::Blocked }
            else if matches!(read_volatile(addr_of!(CONTEXT_YIELDED)), 1 | 2) { ProcessState::Ready }
            else { ProcessState::Exited };
        let ok = paging::current_cr3() == old && cpu::on_boot_stack();
        ok
    }
    unsafe fn run(&mut self) -> bool {
        if !self.execute() || self.state != ProcessState::Exited { return false; }
        let frame = read_volatile(addr_of!(RETURN_FRAME));
        let calls = read_volatile(addr_of!(CALLS));
        frame[0] == self.pid && frame[1] == self.space.code + PROCESS_EXIT_RETURN
            && frame[2] == 0x33 && frame[3] == self.space.stack_top && frame[4] == 0x2b
            && cpu::on_ring0_entry_stack(frame[5]) && calls == [1, 0, 0, 0, 0]
            && self.data() == self.pid
    }
    unsafe fn destroy(self, frames: &mut crate::allocator::Frames) -> bool {
        if !matches!(self.state, ProcessState::Exited | ProcessState::Faulted | ProcessState::Cancelled) || paging::current_cr3() == self.space.root { return false; }
        // APs have stopped and the BSP has flushed this address space, including global TLB entries.
        // Only private frames are freed, never inherited supervisor page tables.
        for p in self.space.extra.into_iter().chain(self.space.pages).rev().filter(|&p|p!=0) {
            if !frames.release(p) { return false; }
        }
        true
    }
}

pub unsafe fn process_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    let Some(mut a) = Process::create(frames, 2) else { return false; };
    let Some(mut b) = Process::create(frames, 3) else { return false; };
    if frames.remaining() != before - 12 || a.space.root == b.space.root
        || a.space.code != b.space.code || a.space.stack_top != b.space.stack_top
        || a.space.pages.iter().any(|p| b.space.pages.contains(p))
        || a.data() != 0 || b.data() != 0 { return false; }
    serial::line("PROCESS_ADDRESS_SPACE_SELF_TEST_OK");
    if !a.run() || a.data() != 2 || b.data() != 0 || a.run() { return false; }
    if !b.run() || a.data() != 2 || b.data() != 3 || b.run() { return false; }
    serial::line("PROCESS_PID_SELF_TEST_OK");
    serial::line("PROCESS_ISOLATION_SELF_TEST_OK");
    let old_pages = a.space.pages;
    if !a.destroy(frames) || frames.remaining() != before - 6 { return false; }
    let Some(mut c) = Process::create(frames, 4) else { return false; };
    if !c.space.pages.iter().any(|p| old_pages.contains(p))
        || c.space.pages.iter().any(|p| b.space.pages.contains(p))
        || c.data() != 0 || b.data() != 3 || !c.run() || b.data() != 3 { return false; }
    serial::line("PROCESS_REUSE_SELF_TEST_OK");
    if !c.destroy(frames) || !b.destroy(frames) || frames.remaining() != before
        || paging::current_cr3() != kernel { return false; }
    serial::line("PROCESS_RECLAIM_SELF_TEST_OK");
    serial::line("PROCESS COMPLETED: 3");
    true
}

// Fixed relocation-free payloads; checked against assembly in tests/check_process_faults.py.
const UD_PAYLOAD: &[u8] = &[0x0f, 0x0b];
const DE_PAYLOAD: &[u8] = &[0x31, 0xd2, 0xb8, 1, 0, 0, 0, 0x31, 0xc9, 0xf7, 0xf1, 0x0f, 0x0b];
const GP_PAYLOAD: &[u8] = &[0xfa, 0x0f, 0x0b];
const PF_PAYLOAD: &[u8] = &[0x48, 0x8d, 0x05, 0xf9, 0x0f, 0, 0, 0x48, 0x8b, 0x00, 0x0f, 0x0b];

pub unsafe fn process_fault_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    let Some(mut survivor) = Process::create(frames, 10) else { return false; };
    for (i, (payload, vector, error, offset, marker)) in [
        (UD_PAYLOAD, 6u64, 0u64, 0u64, "PROCESS_FAULT_UD_SELF_TEST_OK"),
        (DE_PAYLOAD, 0, 0, 9, "PROCESS_FAULT_DE_SELF_TEST_OK"),
        (GP_PAYLOAD, 13, 0, 0, "PROCESS_FAULT_GP_SELF_TEST_OK"),
        (PF_PAYLOAD, 14, 4, 7, "PROCESS_FAULT_PF_SELF_TEST_OK"),
    ].into_iter().enumerate() {
        let Some(mut bad) = Process::create_payload(frames, 11 + i as u64, payload) else { return false; };
        if frames.remaining() != before - 12 || bad.space.pages.iter().any(|p| survivor.space.pages.contains(p))
            || !bad.execute() || bad.state != ProcessState::Faulted { return false; }
        let f = read_volatile(addr_of!(PROCESS_FAULT));
        if f[0] != vector || f[1] != error || f[2] != bad.space.code + offset
            || f[3] != 0x33 || f[4] != bad.space.stack_top || f[5] != 0x2b
            || !cpu::on_ring0_entry_stack(f[6].wrapping_add(16))
            || (vector == 14 && f[7] != bad.space.code + 4096)
            || read_volatile(addr_of!(RETURN_FRAME)) != [0; 6]
            || survivor.data() != 0 || bad.execute() { return false; }
        if !bad.destroy(frames) || frames.remaining() != before - 6
            || paging::current_cr3() != kernel { return false; }
        serial::line(marker);
    }
    if !survivor.run() || survivor.data() != 10 { return false; }
    serial::line("PROCESS_FAULT_SURVIVOR_SELF_TEST_OK");
    if !survivor.destroy(frames) || frames.remaining() != before || paging::current_cr3() != kernel { return false; }
    serial::line("PROCESS_FAULT_RECLAIM_SELF_TEST_OK");
    serial::line("PROCESS FAULTS: 4");
    true
}

// Resident BSP process table. Trusted finite, cooperative or timed CPU-bound payloads.
// A task owns its private address space until explicit reap. PIDs never wrap/reuse.
const TASK_CAPACITY: usize = cpu::TASK_ENTRY_STACK_COUNT;
const BASE_TASK_CAPACITY: usize = 4;
const _: () = assert!(TASK_CAPACITY == BASE_TASK_CAPACITY + 1);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Block { Until(u64), WaitPid(u64), IoRead(u64), FileRead(u64), Ipc(u64), Stdio(u64), Gui(u64) }

// One controller owns both BSP and AP blocking state. A wait may only
// name an older PID, so the dependency graph cannot contain a cycle.
fn resolve_block(pid:u64,arg:u64,reason:u64,states:&[Option<(u64,ProcessState)>;TASK_CAPACITY],ret:&mut u64)->Option<Block> {
    match reason {
        3 if (1..=1000).contains(&arg)=>{
            let rate=unsafe {crate::timer::calibrated_tsc_rate()};
            let now=unsafe {crate::timer::tsc()};
            Some(Block::Until(now.saturating_add((rate/1000).saturating_mul(arg))))
        },
        4 if arg<pid=>match states.iter().flatten().find(|(id,_)|*id==arg) {
            Some((_,state)) if finished(*state)=>None,
            Some(_)=>Some(Block::WaitPid(arg)),
            None=>{*ret=-3i64 as u64;None},
        },
        _=>{*ret=-22i64 as u64;None},
    }
}
// A1: explicit execution ownership, still a single BSP controller.  A lease
// identifies one slice, not a task's lifetime.  AP publication/completion is
// deliberately not implemented here; no other CPU may access this table yet.
// A2: the active execution context lives in a CPU-local slot selected by the
// owning APIC ID.  Only that CPU writes its slot; the slot is zero before any
// claim and cleared on the acknowledged return path.  Another CPU's live slot
// is never read or written here.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ExecutionLease { apic_id: u8, generation: u64, pid: u64, root: u64 }
fn execution_apic_id() -> u8 {
    unsafe { (core::arch::x86_64::__cpuid(1).ebx >> 24) as u8 }
}
fn context_slot_for_apic(apic_id: u8) -> Option<u64> {
    unsafe { cpu::active_context_slot_for_apic(apic_id) }
}
fn read_active_context_slot(apic_id: u8) -> Option<u64> {
    unsafe { cpu::read_active_context_slot(apic_id) }
}
fn write_active_context_slot(apic_id: u8, value: u64) -> Option<()> {
    unsafe { cpu::write_active_context_slot(apic_id, value) }
}
// Read-only file handles belong to a single task, never to a user pointer.
// IDs are not reused during the lifetime of that task.
#[derive(Clone,Copy)]
struct UserFile {id:u64,path:[u8;40],len:usize,size:u64,offset:u64}
struct UserFiles {slots:[Option<UserFile>;4],next:u64}
impl UserFiles {
    const fn new()->Self {Self{slots:[None;4],next:1}}
    fn index(&self,id:u64)->Option<usize>{self.slots.iter().position(|f|f.is_some_and(|f|f.id==id))}
}
// Only the explicitly admitted diagnostic task owns this bounded command plan.
struct MutationPlan {steps:[u8;18],len:usize,data:[u8;24],copy_data:[u8;1024],copy_len:usize,copy_initial_len:usize,copy_src:[u8;24],copy_src_len:usize,copy_dst:[u8;24],copy_dst_len:usize,consumed:bool,committed:bool,binary:bool,batch:bool,repeat:bool,workspace:bool,repeat_seq:u64,repeat_next:u64,repeat_fd:Option<UserFile>,repeat_writes:u8,repeat_batches:u8}
impl MutationPlan {
    const fn new()->Self{Self{steps:[0;18],len:0,data:[0;24],copy_data:[0;1024],copy_len:0,copy_initial_len:0,copy_src:[0;24],copy_src_len:0,copy_dst:[0;24],copy_dst_len:0,consumed:false,committed:false,binary:false,batch:false,repeat:false,workspace:false,repeat_seq:1,repeat_next:1,repeat_fd:None,repeat_writes:0,repeat_batches:0}}
}
// BSP-owned, fixed capacity, FIFO mailbox. No shared user memory or heap.
#[derive(Clone, Copy)]
struct Message { sender:u64, value:u64 }
struct Mailbox { slots:[Option<Message>;2] }
impl Mailbox {
    const fn new()->Self {Self{slots:[None;2]}}
    fn push(&mut self,msg:Message)->bool {
        let Some(slot)=self.slots.iter_mut().find(|s|s.is_none()) else{return false;};
        *slot=Some(msg);true
    }
    fn pop(&mut self)->Option<Message> {
        let first=self.slots[0].take()?;
        self.slots[0]=self.slots[1].take();
        Some(first)
    }
}
struct Task { process: Process, fault_probe: bool, context: Option<ResumeContext>, progress_slices: u64,
    blocking_probe: bool, blocked: Option<Block>, elf_task: bool, io_probe:bool, file_probe:bool, file_pair:bool, file_mutation:Option<MutationPlan>, file_handles:UserFiles, mailbox:Option<Mailbox>, stdio:Option<stdio::Stdio>, surface:Option<surface::Surface>, service_stopping:bool, exit_status: Option<u64>,
    owner: Option<ExecutionLease>, affinity_apic: u8, ap_runtime:bool,
    last_ap_ack:Option<ExecutionLease>, ap_move:Option<ExecutionLease>, ready_since:u64, stress_progress:u64 }
impl Task {
    // The controller owns affinity. A ready, unleased task may be pinned;
    // neither a running task nor a completed task can be reassigned.
    fn pin_to(&mut self, apic_id: u8) -> bool {
        if self.owner.is_some() || self.process.state != ProcessState::Ready { return false; }
        // Service principal stays BSP-owned, including future placement paths.
        if self.process.uid!=abi::UID_GUEST || self.surface.is_some(){return false;}
        self.affinity_apic = apic_id;
        true
    }
    fn permits_cpu(&self, apic_id: u8) -> bool { self.affinity_apic == apic_id }

    fn claim_execution(&mut self, apic_id: u8, generation: u64) -> Option<ExecutionLease> {
        if self.owner.is_some() || self.process.state != ProcessState::Ready || generation == 0 { return None; }
        if !self.permits_cpu(apic_id) { return None; }
        // A2: the owning CPU's context slot must be empty before a slice starts.
        // Out-of-range APIC IDs are treated as occupied (fail closed).
        if read_active_context_slot(apic_id) != Some(0) { return None; }
        let lease = ExecutionLease { apic_id, generation, pid: self.process.pid, root: self.process.space.root };
        self.owner = Some(lease);
        Some(lease)
    }
    // Synchronous BSP completion is an acknowledgement only after the actual
    // return to the controller's root and entry stack. An AP will need its own
    // release/acquire completion protocol; this method must not be used as one.
    fn acknowledge_execution(&mut self, lease: ExecutionLease, kernel_root: u64) -> bool {
        if self.owner != Some(lease) || !self.permits_cpu(lease.apic_id) || lease.pid != self.process.pid || lease.root != self.process.space.root
            || execution_apic_id() != lease.apic_id || self.process.state == ProcessState::Running
            || unsafe { paging::current_cr3() } != kernel_root || kernel_root == lease.root
            || read_active_context_slot(lease.apic_id) != Some(0)
            || !cpu::default_entry_stack_selected() || !cpu::on_boot_stack() { return false; }
        self.owner = None;
        true
    }
}
// Private-stack-only experiment: original 64-byte LE request is compatible.
// Header: op/offset/destination/length/path length (u64 each). For paths
// longer than 24 bytes, validate the entire extended request (max 80 bytes)
// before copying its tail. No user pointer or borrow survives the call.
// Never dereference a user VA; translate only the task-owned RW stack page.
fn file_stack_alias(space:&paging::UserSpace,ptr:u64,len:u64)->Option<u64> {
    let base=space.stack_top.checked_sub(4096)?;
    let offset=ptr.checked_sub(base)?;
    if space.stack_phys==0 || offset.checked_add(len)?>4096 {return None;}
    space.stack_phys.checked_add(offset)
}
// Typed metadata is read-only and uses the same validated request for both
// explicitly admitted readers and the workspace writer. No capability upgrade.
fn serve_ext2_metadata(space:&paging::UserSpace,raw:&[u8],storage:&mut crate::nvme::Runtime)->i64 {
    use crate::vfs::{Error as E,ENTRY_METADATA_BYTES};
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    let (op,id,ptr,len)=(word(0),word(8),word(16),word(24));
    if word(32)!=0 || raw[40..].iter().any(|&b|b!=0){return -22;}
    if !matches!(op,23|24) || (op==23 && id!=0) || !(5..=70).contains(&len){return -22;}
    let Some(alias)=file_stack_alias(space,ptr,ENTRY_METADATA_BYTES as u64) else{return -14;};
    let mut name=[0u8;70];
    for (i,b) in name[..len as usize].iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
    let Ok(path)=core::str::from_utf8(&name[..len as usize]) else{return -22;};
    let index=if op==24{
        let Ok(index)=usize::try_from(id) else{return -22;};
        Some(index)
    }else{None};
    match storage.user_ext2_metadata(path,index){
        Ok(Some(entry))=>{
            let bytes=entry.encode();
            for (i,&b) in bytes.iter().enumerate(){unsafe{write_volatile((alias+i as u64) as *mut u8,b);}}
            1
        },
        Ok(None) if op==24=>0,
        Ok(None)=>-5,
        Err(E::Full)=>-28,Err(E::Missing)=>-2,Err(E::Path|E::Buffer)=>-22,Err(E::Handle)=>-9,
        Err(E::ReadOnly)=>-30,Err(E::Mount|E::Unsupported)=>-95,Err(_)=>-5,
    }
}
fn serve_desktop_files_request(space:&paging::UserSpace,ptr:u64,len:u64,storage:&mut crate::nvme::Runtime,cut:bool,home:bool)->i64{
    use crate::vfs::{DesktopFileCommand as C,Error as E};
    if len!=64{return -22;}
    let Some(alias)=file_stack_alias(space,ptr,len) else{return -14;};
    let mut raw=[0u8;64];for (i,b) in raw.iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    if word(0)!=27{return -38;}let n=word(8);
    if !(1..=32).contains(&n)||raw[16+n as usize..].iter().any(|&b|b!=0){return -22;}
    let Ok(command)=C::parse(&raw[16..16+n as usize]) else{return -22;};
    let mut out=[0u8;32];
    match storage.desktop_files(command,&mut out,cut,home){
        Ok(size)=>{if matches!(command,C::Open(_)|C::List(_)){for (i,&b) in out.iter().enumerate(){unsafe{write_volatile((alias+16+i as u64) as *mut u8,b);}}}size as i64},
        Err(E::Missing)=>-2,Err(E::Full)=>-28,Err(E::Path|E::Buffer)=>-22,Err(E::Unsupported)=>-95,Err(_)=>-5,
    }
}
fn serve_document_request(space:&paging::UserSpace,ptr:u64,len:u64,storage:&mut crate::nvme::Runtime,cut:bool,home:bool)->i64{
    use crate::{ext2::DOCUMENT_BYTES,vfs::Error as E};
    if len!=64{return -22;}
    let Some(source)=file_stack_alias(space,ptr,len) else{return -14;};
    let mut req=[0u8;64];for (i,b) in req.iter_mut().enumerate(){*b=unsafe{read_volatile((source+i as u64) as *const u8)};}
    let word=|i:usize|u64::from_le_bytes(req[i..i+8].try_into().unwrap());
    let op=word(0);if !matches!(op,25|26){return -38;}
    if word(8)!=0 || word(24)!=DOCUMENT_BYTES as u64 || req[32..].iter().any(|&b|b!=0){return -22;}
    let Some(dest)=file_stack_alias(space,word(16),DOCUMENT_BYTES as u64) else{return -14;};
    if dest<source+len && source<dest+DOCUMENT_BYTES as u64{return -22;}
    let mut payload=[0u8;DOCUMENT_BYTES];
    if op==26{for (i,b) in payload.iter_mut().enumerate(){*b=unsafe{read_volatile((dest+i as u64) as *const u8)};}}
    match storage.desktop_document(op==26,&mut payload,cut,home){
        Ok(())=>{if op==25{for (i,&b) in payload.iter().enumerate(){unsafe{write_volatile((dest+i as u64) as *mut u8,b);}}}DOCUMENT_BYTES as i64},
        Err(E::Buffer|E::Path)=>-22,Err(E::Unsupported)=>-95,Err(E::Missing)=>-2,Err(E::Full)=>-28,Err(_)=>-5,
    }
}
fn serve_file_request(space:&paging::UserSpace,files:&mut UserFiles,ptr:u64,storage:&mut crate::nvme::Runtime,workspace_writer:bool)->i64 {
    use crate::vfs::Error as E;
    let Some(source)=file_stack_alias(space,ptr,64) else {return -14;};
    let mut raw=[0u8;80];
    for (i,b) in raw[..64].iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    let (op,offset,dst,len,path_len)=(word(0),word(8),word(16),word(24),word(32));
    if matches!(op,23|24){return serve_ext2_metadata(space,&raw[..64],storage);}
    if !matches!(op,0|1|3|4|5|6) {return -38;}
    // Handle operations use the same copied header. Word 1 is the ID;
    // word 2 is a destination (read), absolute offset (seek), or zero (close).
    if matches!(op,4|5|6) {
        if path_len!=0 || len>256 || (op!=4 && len!=0) || (op==6 && dst!=0) {return -22;}
        let Some(slot)=files.index(offset) else {return -9;};
        let f=files.slots[slot].unwrap();
        if op==6 {files.slots[slot]=None;return 0;}
        if op==5 {files.slots[slot].as_mut().unwrap().offset=dst;return 0;}
        let Some(dest)=file_stack_alias(space,dst,len) else {return -14;};
        let count=f.size.saturating_sub(f.offset).min(len);
        if count==0 {return 0;}
        let Ok(path)=core::str::from_utf8(&f.path[..f.len]) else {return -5;};
        let mut bounce=[0u8;256];
        let result=storage.user_file_at(path,true,f.offset,&mut bounce[..count as usize]);
        match result {
            Ok(n) if n==count=>{
                let Some(next)=f.offset.checked_add(n) else {return -5;};
                for (i,&b) in bounce[..n as usize].iter().enumerate(){unsafe {write_volatile((dest+i as u64) as *mut u8,b);}}
                files.slots[slot].as_mut().unwrap().offset=next;
                return n as i64;
            },
            Err(E::Missing)=>return -2,
            _=>return -5,
        }
    }
    if path_len==0 || path_len>40 || len>256 || (matches!(op,0|3) && (offset!=0 || dst!=0 || len!=0)) {return -22;}
    if path_len>24 {
        let Some(full)=file_stack_alias(space,ptr,40+path_len) else {return -14;};
        for (i,b) in raw[64..40+path_len as usize].iter_mut().enumerate(){*b=unsafe {read_volatile((full+64+i as u64) as *const u8)};}
    }
    let Ok(path)=core::str::from_utf8(&raw[40..40+path_len as usize]) else {return -22;};
    let Ok((mount,_))=crate::vfs::split_user(path) else {return -22;};
    if !matches!(mount,"nvme"|"fat32"|"ntfs"|"exfat"|"ext2") {return -95;}
    if op==3 {
        // These legacy descriptors are pathname-based, not inode-pinned.
        // A live workspace writer may rename/delete/recreate the path. Do
        // not create a misleading handle; direct path reads remain available.
        if workspace_writer && mount=="ext2"{return -16;}
        let Some(slot)=files.slots.iter().position(Option::is_none) else {return -24;};
        let id=files.next;
        let Some(next)=id.checked_add(1).filter(|n|*n<=i64::MAX as u64) else {return -24;};
        let size=match storage.user_file_at(path,false,0,&mut []) {
            Ok(n)=>n,Err(E::Missing)=>return -2,Err(E::Path|E::Buffer)=>return -22,
            Err(E::Mount|E::Unsupported)=>return -95,Err(_)=>return -5,
        };
        let mut name=[0u8;40];name[..path_len as usize].copy_from_slice(path.as_bytes());
        files.slots[slot]=Some(UserFile{id,path:name,len:path_len as usize,size,offset:0});
        files.next=next;return id as i64;
    }
    let dest=if op==1 {match file_stack_alias(space,dst,len){Some(p)=>p,None=>return -14}} else {0};
    let mut bounce=[0u8;256];
    match storage.user_file_at(path,op==1,offset,&mut bounce[..len as usize]) {
        Ok(n)=>{
            if op==1 {
                if n>len {return -5;}
                // No partial copy on an error, even if a backend touched bounce.
                for (i,&b) in bounce[..n as usize].iter().enumerate(){unsafe {write_volatile((dest+i as u64) as *mut u8,b);}}
            }
            n as i64
        },
        Err(E::Missing)=>-2,Err(E::Path|E::Buffer)=>-22,Err(E::Mount|E::Unsupported)=>-95,
        Err(E::ReadOnly)=>-30,Err(_)=>-5,
    }
}
// Dedicated diagnostic capability: an exact fixture namespace transaction.
// Copy both the request and its data through the task-owned stack alias.
// No raw LBA, writable mount, or mutation privilege for ordinary file probes.
// Separate capability, admitted only for the diagnostic binary ELF. The
// fixed destination is not an arbitrary write path. Retain bytes from two
// user snapshots; the commit request carries no data or user pointer.
fn serve_binary_mutation(space:&paging::UserSpace,plan:&mut MutationPlan,raw:&[u8;64],storage:&mut crate::nvme::Runtime)->i64{
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    const PATH:&[u8]=b"/ext2/work/saved.bin";
    let op=word(0);
    if word(8)!=0 || word(32)!=PATH.len() as u64 || &raw[40..40+PATH.len()]!=PATH{return -22;}
    if op==7{
        if plan.len!=2 || word(16)!=0 || word(24)!=0{return -22;}
        plan.consumed=true;
        if !storage.ext2_binary_mutation(&plan.copy_data[..plan.copy_len],plan.copy_initial_len){return -5;}
        plan.committed=true;return plan.copy_len as i64;
    }
    let count=word(24);
    let offset=match (op,plan.len){
        (9,0) if (1..=511).contains(&count)=>0,
        (16,1) if count!=0 && count<=512-plan.copy_len as u64=>plan.copy_len,
        (9|16,_)=>return -22,_=>return -38,
    };
    let Some(source)=file_stack_alias(space,word(16),count) else{return -14;};
    let end=offset+count as usize;
    for (i,b) in plan.copy_data[offset..end].iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
    if op==9{plan.copy_initial_len=end;}
    plan.copy_len=end;plan.len+=1;0
}
fn serve_batch_mutation(space:&paging::UserSpace,plan:&mut MutationPlan,raw:&[u8;64],storage:&mut crate::nvme::Runtime)->i64{
    use crate::vfs::{Error as E,MutationBatch,BATCH_BYTES};
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    if word(0)!=17{return -38;}
    let len=word(24);
    if word(8)!=0 || word(32)!=0 || raw[40..].iter().any(|&b|b!=0) || !(4..=BATCH_BYTES as u64).contains(&len){return -22;}
    let Some(source)=file_stack_alias(space,word(16),len) else{return -14;};
    let mut bytes=[0u8;BATCH_BYTES];
    for (i,b) in bytes[..len as usize].iter_mut().enumerate(){*b=unsafe{read_volatile((source+i as u64) as *const u8)};}
    let Ok(batch)=MutationBatch::parse(&bytes[..len as usize]) else{return -22;};
    // A validated batch is a one-shot capability. Even a failed commit
    // cannot be retried on an uncertain medium by replaying the request.
    plan.consumed=true;
    match storage.ext2_batch_mutation(&batch){
        Ok(n) if n==batch.len()=>{plan.committed=true;n as i64},
        Err(E::Full)=>-28,Err(E::Missing)=>-2,Err(E::Path|E::Buffer)=>-22,
        Err(E::ReadOnly)=>-30,Err(E::Unsupported)=>-95,_=>-5,
    }
}
// Separate exclusive repeat capability. A namespace transaction is
// forbidden while a writable descriptor is open, so path-based descriptors
// cannot silently refer to a replacement inode. IDs never repeat in a task.
// Data writes are individually durable and offsets advance only on success.
fn serve_repeat_mutation(space:&paging::UserSpace,plan:&mut MutationPlan,raw:&[u8;64],storage:&mut crate::nvme::Runtime)->i64{
    use crate::vfs::{Error as E,Mutation,MutationBatch,BATCH_BYTES};
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    let (op,id,ptr,len)=(word(0),word(8),word(16),word(24));
    if word(32)!=0 || raw[40..].iter().any(|&b|b!=0){return -22;}
    let errno=|e|match e{
        E::Full=>-28,E::Missing=>-2,E::Path|E::Buffer=>-22,E::Handle=>-9,
        E::ReadOnly=>-30,E::Mount|E::Unsupported=>-95,_=>-5,
    };
    if op==17{
        if plan.repeat_fd.is_some(){return -16;}
        if id<plan.repeat_seq{return -1;}
        if id!=plan.repeat_seq || !(4..=BATCH_BYTES as u64).contains(&len){return -22;}
        let Some(source)=file_stack_alias(space,ptr,len) else{return -14;};
        let mut bytes=[0u8;BATCH_BYTES];
        for (i,b) in bytes[..len as usize].iter_mut().enumerate(){*b=unsafe{read_volatile((source+i as u64) as *const u8)};}
        let Ok(batch)=MutationBatch::parse(&bytes[..len as usize]) else{return -22;};
        let Some(next)=id.checked_add(1) else{return -22;};
        // Consume a validated request even when its staging fails. A busy
        // descriptor or malformed request never consumes the sequence.
        plan.repeat_seq=next;
        let result=if plan.workspace{storage.ext2_workspace_mutation(batch.operations())}else{storage.ext2_repeat_mutation(batch.operations())};
        return match result{
            Ok(n) if n==batch.len()=>{plan.committed=true;plan.repeat_batches=plan.repeat_batches.saturating_add(1);n as i64},
            Err(e)=>errno(e),_=>-5,
        };
    }
    if op==18{
        if id!=0 || !(1..=40).contains(&len){return -22;}
        if plan.repeat_fd.is_some(){return -24;}
        let Some(source)=file_stack_alias(space,ptr,len) else{return -14;};
        let mut name=[0u8;40];
        for (i,b) in name[..len as usize].iter_mut().enumerate(){*b=unsafe{read_volatile((source+i as u64) as *const u8)};}
        let Ok(path)=core::str::from_utf8(&name[..len as usize]) else{return -22;};
        let Ok((mount,_))=crate::vfs::split_user(path) else{return -22;};
        if mount!="ext2"{return -30;}
        let size=match storage.user_file_at(path,false,0,&mut []){Ok(n)=>n,Err(e)=>return errno(e)};
        let next=plan.repeat_next;
        let Some(after)=next.checked_add(1).filter(|n|*n<=i64::MAX as u64) else{return -24;};
        plan.repeat_fd=Some(UserFile{id:next,path:name,len:len as usize,size,offset:0});plan.repeat_next=after;
        return next as i64;
    }
    // Only the workspace variant of the legacy mutation protocol has typed metadata.
    if matches!(op,23|24){
        if !plan.workspace{return -38;}
        return serve_ext2_metadata(space,raw,storage);
    }
    if !matches!(op,19..=22){return -38;}
    let Some(fd)=plan.repeat_fd.filter(|f|f.id==id) else{return -9;};
    if op==20{
        if len!=0 || ptr>fd.size{return -22;}
        plan.repeat_fd.as_mut().unwrap().offset=ptr;return 0;
    }
    if op==21{
        if ptr!=0 || len!=0{return -22;}
        plan.repeat_fd=None;return 0;
    }
    if !(1..=512).contains(&len){return -22;}
    let Some(alias)=file_stack_alias(space,ptr,len) else{return -14;};
    let Ok(path)=core::str::from_utf8(&fd.path[..fd.len]) else{return -5;};
    let Ok((_,relative))=crate::vfs::split_user(path) else{return -5;};
    let mut data=[0u8;512];
    if op==19{
        let Some(end)=fd.offset.checked_add(len) else{return -22;};
        for (i,b) in data[..len as usize].iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
        let result=if plan.workspace{storage.ext2_workspace_mutation(core::iter::once(Mutation::Write(relative,fd.offset,&data[..len as usize])))}else{storage.ext2_repeat_mutation(core::iter::once(Mutation::Write(relative,fd.offset,&data[..len as usize])))};
        return match result{
            Ok(1)=>{let f=plan.repeat_fd.as_mut().unwrap();f.offset=end;f.size=f.size.max(end);plan.committed=true;plan.repeat_writes=plan.repeat_writes.saturating_add(1);len as i64},
            Err(e)=>errno(e),_=>-5,
        };
    }
    let count=fd.size.saturating_sub(fd.offset).min(len);
    if count==0{return 0;}
    match storage.user_file_at(path,true,fd.offset,&mut data[..count as usize]){
        Ok(n) if n==count=>{
            for (i,&b) in data[..n as usize].iter().enumerate(){unsafe{write_volatile((alias+i as u64) as *mut u8,b);}}
            plan.repeat_fd.as_mut().unwrap().offset=fd.offset+n;n as i64
        },
        Err(e)=>errno(e),_=>-5,
    }
}
fn serve_mutation_request(space:&paging::UserSpace,plan:&mut MutationPlan,ptr:u64,storage:&mut crate::nvme::Runtime)->i64 {
    if plan.consumed {return -1;}
    let Some(source)=file_stack_alias(space,ptr,64) else {return -14;};
    let mut raw=[0u8;64];
    for (i,b) in raw.iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
    if plan.repeat{return serve_repeat_mutation(space,plan,&raw,storage);}
    if plan.batch{return serve_batch_mutation(space,plan,&raw,storage);}
    if plan.binary{return serve_binary_mutation(space,plan,&raw,storage);}
    let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
    const PATH:&[u8]=b"/ext2/work/saved.bin";
    const PAYLOAD:&[u8]=b"ZeroOS lifecycle payload";
    let op=word(0);
    if op==13 {
        if word(8)!=0 || word(16)!=0 || word(24)!=0 || word(32)!=0 {return -22;}
        *plan=MutationPlan::new();return 0;
    }
    if (8..=12).contains(&op) || (14..=16).contains(&op) {
        // Request paths are relative to the isolated ext2 capability. Rename
        // destination selectors 1/2 mean renamed-long.bin/saved.bin;
        // copy selector 3 means the separate root file copy-target.bin;
        // move selector 4 means work/saved.bin (regular file only).
        const COMMANDS:[(u64,&[u8],u64);18]=[
            (8,b"work",0),(9,b"work/draft.bin",0),(10,b"work/draft.bin",1),
            (11,b"work/renamed-long.bin",0),(9,b"work/saved.bin",0),
            (11,b"work/saved.bin",0),(12,b"work",0),
            (9,b"",0),(16,b"",0),(14,b"",3),(11,b"",0),(11,b"",0),
            (9,b"copy-source.bin",0),(16,b"copy-source.bin",0),(14,b"copy-source.bin",3),
            (11,b"copy-source.bin",0),(8,b"work",0),(15,b"copy-target.bin",4)];
        let Some(&(expected,path,arg))=COMMANDS.get(plan.len) else{return -22;};
        let path_len=word(32);
        if op!=expected || word(8)!=arg || !(1..=24).contains(&path_len){return -22;}
        let name=&raw[40..40+path_len as usize];
        let valid_name=|bytes:&[u8]|core::str::from_utf8(bytes).is_ok_and(crate::ext2::fixture_copy_name);
        let matches=match plan.len {
            7=>valid_name(name),
            8|9|10=>name==&plan.copy_src[..plan.copy_src_len],
            11=>name==&plan.copy_dst[..plan.copy_dst_len],
            _=>name==path,
        };
        if !matches{return -22;}
        if op==9 && plan.len==7 {
            // Copy source is independently supplied data, not the fixed
            // persistence payload. Retain bytes, never a user pointer.
            let count=word(24);
            if !(1..=512).contains(&count){return -22;}
            let Some(source)=file_stack_alias(space,word(16),count) else{return -14;};
            for (i,b) in plan.copy_data[..count as usize].iter_mut().enumerate(){
                *b=unsafe {read_volatile((source+i as u64) as *const u8)};
            }
            plan.copy_len=count as usize;plan.copy_initial_len=plan.copy_len;
            plan.copy_src[..name.len()].copy_from_slice(name);plan.copy_src_len=name.len();
        }else if op==16 && plan.len==8 {
            // Append a separately retained private-stack snapshot. No user
            // pointer survives queueing and no write occurs until commit.
            let count=word(24);
            if !(1..=512).contains(&count) || plan.copy_len!=plan.copy_initial_len{return -22;}
            let end=plan.copy_len+count as usize;
            if end>plan.copy_data.len(){return -22;}
            let Some(source)=file_stack_alias(space,word(16),count) else{return -14;};
            for (i,b) in plan.copy_data[plan.copy_len..end].iter_mut().enumerate(){
                *b=unsafe {read_volatile((source+i as u64) as *const u8)};
            }
            plan.copy_len=end;
        }else if op==14 && plan.len==9 {
            // Explicit second name, copied through the same private-stack
            // translation. Reject aliases, invalid UTF-8 and traversal.
            let count=word(24);
            if !(5..=24).contains(&count){return -22;}
            let Some(source)=file_stack_alias(space,word(16),count) else{return -14;};
            let mut dest=[0u8;24];
            for (i,b) in dest[..count as usize].iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
            let name=&dest[..count as usize];
            if !valid_name(name) || name==&plan.copy_src[..plan.copy_src_len]{return -22;}
            plan.copy_dst=dest;plan.copy_dst_len=count as usize;
        }else if (op==9 && plan.len==12) || (op==16 && plan.len==13) {
            // The final persistent payload is assembled from two separate
            // private-stack snapshots, not from the later commit argument.
            // Retain the exact previous fixture oracle and sector authority.
            let offset=if op==9{0}else{12};
            if word(24)!=12{return -22;}
            let Some(source)=file_stack_alias(space,word(16),12) else{return -14;};
            let mut half=[0u8;12];
            for (i,b) in half.iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
            if half.as_slice()!=&PAYLOAD[offset..offset+12]{return -22;}
            if op==9{plan.data=[0;24];}
            plan.data[offset..offset+12].copy_from_slice(&half);
        }else if op==9 {
            if word(24)!=PAYLOAD.len() as u64 {return -22;}
            let Some(source)=file_stack_alias(space,word(16),word(24)) else{return -14;};
            let mut data=[0u8;24];
            for (i,b) in data.iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
            if data.as_slice()!=PAYLOAD {return -22;}
            plan.data=data;
        }else if word(16)!=0 || word(24)!=0 {return -22;}
        plan.steps[plan.len]=op as u8;plan.len+=1;return 0;
    }
    if op!=7 {return -38;}
    if word(8)!=0 || word(24)!=PAYLOAD.len() as u64 || word(32)!=PATH.len() as u64 || &raw[40..40+PATH.len()]!=PATH {return -22;}
    let Some(source)=file_stack_alias(space,word(16),word(24)) else {return -14;};
    let mut payload=[0u8;24];
    for (i,b) in payload.iter_mut().enumerate(){*b=unsafe {read_volatile((source+i as u64) as *const u8)};}
    if payload.as_slice()!=PAYLOAD || plan.len!=plan.steps.len() || plan.data!=payload || !(1..=512).contains(&plan.copy_initial_len) || plan.copy_len>1024 || plan.copy_len<=plan.copy_initial_len || plan.copy_len-plan.copy_initial_len>512 {return -22;}
    let Ok(src)=core::str::from_utf8(&plan.copy_src[..plan.copy_src_len]) else{return -22;};
    let Ok(dst)=core::str::from_utf8(&plan.copy_dst[..plan.copy_dst_len]) else{return -22;};
    if !crate::ext2::fixture_copy_name(src) || !crate::ext2::fixture_copy_name(dst) || src==dst{return -22;}
    // Consume before any DMA, even on failure. Mark committed only after readback.
    plan.consumed=true;
    if !storage.ext2_user_mutation(&plan.data,&plan.steps,&plan.copy_data[..plan.copy_len],(src,dst),plan.copy_initial_len) {return -5;}
    plan.committed=true;PAYLOAD.len() as i64
}
fn finished(s: ProcessState) -> bool { matches!(s, ProcessState::Exited | ProcessState::Faulted | ProcessState::Cancelled) }
const BLOCK_PAYLOAD: &[u8] = include_bytes!("block_payload.bin");
#[derive(Clone,Copy)]
struct RuntimeFlight {lease:ExecutionLease,since:u64,rate:u64,before:u64,cancel:bool}
// Bounded rolling sample window. All timestamps are taken on the BSP,
// including AP publication; no assumption of synchronized AP TSC offsets.
const PERF_SAMPLES:usize=64;
#[derive(Clone,Copy)]
struct PerfLane {total:u64,ticks:[u64;PERF_SAMPLES]}
impl PerfLane {
    const fn new()->Self {Self{total:0,ticks:[0;PERF_SAMPLES]}}
    fn add(&mut self,ready:u64,dispatch:u64) {
        self.ticks[(self.total%PERF_SAMPLES as u64) as usize]=dispatch.saturating_sub(ready);
        self.total=self.total.saturating_add(1);
    }
    fn percentiles(&self,rate:u64)->(usize,u64,u64,u64) {
        let n=self.total.min(PERF_SAMPLES as u64) as usize;
        if n==0 || rate==0 {return (0,0,0,0);}
        let mut ticks=self.ticks;
        ticks[..n].sort_unstable();
        let rank=|p:usize|crate::timer::ticks_us(ticks[(n*p+99)/100-1],rate);
        (n,rank(50),rank(95),rank(99))
    }
}
pub struct TaskTable {
    slots: [Option<Task>; TASK_CAPACITY],
    home_capacity: bool,
    next_pid: u64,
    last_pid: u64,
    kernel_root: u64,
    controller_apic: u8,
    next_execution: u64,
    ap_flight:[Option<RuntimeFlight>;crate::smp::MAX_CPUS], ap_last_pid:[u64;crate::smp::MAX_CPUS],
    ap_overlap_reported:bool,
    perf:[PerfLane;crate::smp::MAX_CPUS],
}
impl ProcessState {
    fn name(self) -> &'static str {
        match self { Self::Ready => "READY", Self::Running => "RUNNING", Self::Exited => "EXITED",
            Self::Faulted => "FAULTED", Self::Cancelled => "CANCELLED", Self::Blocked => "BLOCKED" }
    }
}
impl TaskTable {
    pub fn new() -> Self {
        Self { slots: core::array::from_fn(|_| None), home_capacity: false, next_pid: 1000, last_pid: 0,
            kernel_root: unsafe { paging::current_cr3() },
            controller_apic: execution_apic_id(), next_execution: 1, ap_flight:[None;crate::smp::MAX_CPUS], ap_last_pid:[0;crate::smp::MAX_CPUS], ap_overlap_reported:false, perf:[PerfLane::new();crate::smp::MAX_CPUS] }
    }
    fn guard(&self) {
        let flags: u64;
        unsafe { asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags)); }
        if execution_apic_id() != self.controller_apic || flags & 0x200 != 0
            || unsafe { paging::current_cr3() } != self.kernel_root
            || !cpu::default_entry_stack_selected() || read_active_context_slot(execution_apic_id()) != Some(0) {
            serial::line("TASK_TABLE_CONTEXT_FAILED"); crate::halt();
        }
    }
    // Only the empty HOME session controller can extend admission; ordinary
    // tasks and all existing non-HOME profiles retain the four-task limit.
    pub(crate) fn set_home_capacity(&mut self, enabled:bool)->bool {
        self.guard();
        if self.slots.iter().any(Option::is_some) || self.ap_flight.iter().any(Option::is_some){return false;}
        self.home_capacity=enabled;true
    }
    fn free_task_slot(&self)->Option<usize>{
        let limit=if self.home_capacity{TASK_CAPACITY}else{BASE_TASK_CAPACITY};
        self.slots[..limit].iter().position(Option::is_none)
    }
    pub fn spawn(&mut self, frames: &mut crate::allocator::Frames) -> Option<u64> {
        self.spawn_inner(frames, false)
    }
    pub fn spawn_resume(&mut self, frames: &mut crate::allocator::Frames) -> Option<u64> {
        self.spawn_kind(frames, false, true, false, None, false)
    }
    pub fn spawn_timed(&mut self, frames: &mut crate::allocator::Frames) -> Option<u64> {
        self.spawn_kind(frames, false, true, true, None, false)
    }
    fn spawn_inner(&mut self, frames: &mut crate::allocator::Frames, fault_probe: bool) -> Option<u64> {
        self.spawn_kind(frames, fault_probe, false, false, None, false)
    }
    // target=0 sleeps; otherwise wait for an older resident PID (acyclic).
    pub fn spawn_blocking(&mut self, frames: &mut crate::allocator::Frames, target: u64) -> Option<u64> {
        self.spawn_kind(frames, false, true, true, Some(target), false)
    }
    fn spawn_kind(&mut self, frames: &mut crate::allocator::Frames, fault_probe: bool, resumable: bool, timed: bool, block_target: Option<u64>, use_xsave:bool) -> Option<u64> {
        self.guard();
        let index = self.free_task_slot()?;
        let pid = self.next_pid;
        let next = pid.checked_add(1)?;
        if use_xsave && (fault_probe || !resumable || !timed || block_target.is_some()
            || unsafe {crate::runtime_context::user_probe_mode()}!=Some(2)) {return None;}
        let process = unsafe { if use_xsave { Process::create_payload(frames,pid,USER_XSTATE_TIMER_PAYLOAD) }
            else if fault_probe { Process::create_payload(frames, pid, UD_PAYLOAD) }
            else if block_target.is_some() { Process::create_payload(frames, pid, BLOCK_PAYLOAD) }
            else if timed { Process::create_payload(frames, pid, TIMER_PAYLOAD) }
            else if resumable { Process::create_payload(frames, pid, RESUME_PAYLOAD) }
            else { Process::create(frames, pid) } }?;
        let mut context = if resumable {
            unsafe { cpu::reset_task_entry_stack(index); }
            Some(if timed { ResumeContext::timed(process.entry, process.space.stack_top) }
                else { ResumeContext::new(process.entry, process.space.stack_top) })
        } else { None };
        if let Some(target) = block_target { context.as_mut()?.frame[12] = target; }
        if use_xsave {context.as_mut()?.select_xsave(true);}
        self.slots[index] = Some(Task { process, fault_probe, context, progress_slices: 0,
            blocking_probe: block_target.is_some(), blocked: None, elf_task: false, io_probe:false, file_probe:false, file_pair:false, file_mutation:None, file_handles:UserFiles::new(), mailbox:None, stdio:None, surface:None, service_stopping:false, exit_status: None, owner: None, affinity_apic: self.controller_apic, ap_runtime:false, last_ap_ack:None, ap_move:None, ready_since:unsafe {crate::timer::tsc()}, stress_progress:0 });
        self.next_pid = next;
        Some(pid)
    }
    // Native static ELF, bounded existing one/three-segment ABI. No host files.
    // Only the BSP owns the scheduler; no graphics capability granted.
    // Existing legacy-only fixtures retain their explicit mode.
    pub fn spawn_elf(&mut self, frames: &mut crate::allocator::Frames, raw: &[u8]) -> Option<u64> {
        self.spawn_elf_mode(frames,raw,false)
    }
    // Runtime ELF admission chooses the qualified local ABI, not a filename
    // or an instruction scan. No unsupported XCR0 bits are enabled.
    pub fn spawn_runtime_elf(&mut self, frames: &mut crate::allocator::Frames, raw: &[u8]) -> Option<u64> {
        self.guard();
        let use_xsave=match unsafe {crate::runtime_context::user_probe_mode()} {
            Some(1)=>false,
            Some(2)=>true,
            _=>return None,
        };
        self.spawn_elf_mode(frames,raw,use_xsave)
    }
    fn spawn_elf_mode(&mut self, frames: &mut crate::allocator::Frames, raw: &[u8], use_xsave:bool) -> Option<u64> {
        self.guard();
        let index = self.free_task_slot()?;
        let pid = self.next_pid;
        let next = pid.checked_add(1)?;
        let (entry, space) = unsafe {
            if let Some(image) = crate::elf::parse(raw) {
                (image.entry, paging::process_space_at(frames, image.bytes, Some((crate::elf::BASE >> 39) as usize))?)
            } else {
                let image = crate::elf::parse_multi(raw)?;
                (image.entry, paging::multi_space(frames, &image)?)
            }
        };
        let mut process = Process::guest(pid, entry, space);
        if !process.space.nx {
            process.state = ProcessState::Cancelled;
            if !unsafe { process.destroy(frames) } { crate::halt(); }
            return None;
        }
        unsafe { cpu::reset_task_entry_stack(index); }
        let mut context = ResumeContext::timed(entry, process.space.stack_top);
        context.select_xsave(use_xsave);
        self.slots[index] = Some(Task { process, fault_probe: false, context: Some(context),
            progress_slices: 0, blocking_probe: false, blocked: None, elf_task: true, io_probe:false, file_probe:false, file_pair:false, file_mutation:None, file_handles:UserFiles::new(), mailbox:None, stdio:None, surface:None, service_stopping:false, exit_status: None, owner: None, affinity_apic: self.controller_apic, ap_runtime:false, last_ap_ack:None, ap_move:None, ready_since:unsafe {crate::timer::tsc()}, stress_progress:0 });
        self.next_pid = next;
        Some(pid)
    }
    // Dedicated trusted fixture: int80(0x5b01,0), exit with returned RAX.
    // The test receives a digest, never raw disk data or DMA addresses.
    pub(crate) fn spawn_io_probe(&mut self,frames:&mut crate::allocator::Frames,on_ap:bool)->Option<u64> {
        self.guard();
        if self.slots.iter().flatten().any(|t|t.io_probe) {return None;}
        const CODE:[u8;21]=[0xb8,0x01,0x5b,0,0,0x31,0xd2,0xcd,0x80,0x48,0x89,0xc2,0xb8,0x3c,0,0,0,0xcd,0x80,0x0f,0x0b];
        let template=crate::elf::HELLO;
        if crate::elf::parse(template).is_none() || template.len()<4096
            || u64::from_le_bytes(template[32..40].try_into().ok()?)!=64 {return None;}
        let mut raw=[0u8;4096+CODE.len()];
        raw[..4096].copy_from_slice(&template[..4096]);
        raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
        raw[40..48].fill(0);raw[58..64].fill(0);
        let size=(CODE.len() as u64).to_le_bytes();
        raw[96..104].copy_from_slice(&size);raw[104..112].copy_from_slice(&size);
        raw[4096..].copy_from_slice(&CODE);
        let pid=if on_ap {self.spawn_ap_runtime(frames,&raw)?} else {self.spawn_runtime_elf(frames,&raw)?};
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        t.io_probe=true;
        Some(pid)
    }
    pub(crate) fn spawn_file_probe(&mut self,frames:&mut crate::allocator::Frames)->Option<u64> {
        self.guard();
        if self.slots.iter().any(Option::is_some) {return None;}
        let pid=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_probe.elf"))?;
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?.file_probe=true;
        Some(pid)
    }
    pub(crate) fn spawn_file_mutation(&mut self,frames:&mut crate::allocator::Frames)->Option<u64> {
        self.guard();
        if self.slots.iter().any(Option::is_some) {return None;}
        let pid=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_mutation.elf"))?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        t.file_probe=true;t.file_mutation=Some(MutationPlan::new());Some(pid)
    }
    pub(crate) fn spawn_file_mutation_binary(&mut self,frames:&mut crate::allocator::Frames)->Option<u64> {
        self.guard();
        if self.slots.iter().any(Option::is_some){return None;}
        let pid=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_mutation_binary.elf"))?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut plan=MutationPlan::new();plan.binary=true;
        t.file_probe=true;t.file_mutation=Some(plan);Some(pid)
    }
    // Explicitly admitted, independently assembled CPL3 batch client.
    // Reuse the same validated ELF envelope as the small I/O fixture.
    pub(crate) fn spawn_file_mutation_batch(&mut self,frames:&mut crate::allocator::Frames)->Option<u64>{
        self.guard();
        if self.slots.iter().any(Option::is_some){return None;}
        const CODE:&[u8;869]=include_bytes!("../apps/file_mutation_batch.bin");
        let template=crate::elf::HELLO;
        if crate::elf::parse(template).is_none() || template.len()<4096
            || u64::from_le_bytes(template[32..40].try_into().ok()?)!=64{return None;}
        let mut raw=[0u8;4096+869];
        raw[..4096].copy_from_slice(&template[..4096]);
        raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
        raw[40..48].fill(0);raw[58..64].fill(0);
        let size=(CODE.len() as u64).to_le_bytes();
        raw[96..104].copy_from_slice(&size);raw[104..112].copy_from_slice(&size);
        raw[4096..].copy_from_slice(CODE);
        let pid=self.spawn_runtime_elf(frames,&raw)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut plan=MutationPlan::new();plan.batch=true;
        t.file_probe=true;t.file_mutation=Some(plan);Some(pid)
    }
    pub(crate) fn spawn_file_mutation_repeat(&mut self,frames:&mut crate::allocator::Frames)->Option<u64>{
        self.guard();
        if self.slots.iter().any(Option::is_some){return None;}
        const CODE:&[u8;1572]=include_bytes!("../apps/file_mutation_repeat.bin");
        let template=crate::elf::HELLO;
        if crate::elf::parse(template).is_none() || template.len()<4096
            || u64::from_le_bytes(template[32..40].try_into().ok()?)!=64{return None;}
        let mut raw=[0u8;4096+1572];
        raw[..4096].copy_from_slice(&template[..4096]);
        raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
        raw[40..48].fill(0);raw[58..64].fill(0);
        let size=(CODE.len() as u64).to_le_bytes();
        raw[96..104].copy_from_slice(&size);raw[104..112].copy_from_slice(&size);
        raw[4096..].copy_from_slice(CODE);
        let pid=self.spawn_runtime_elf(frames,&raw)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut plan=MutationPlan::new();plan.repeat=true;
        t.file_probe=true;t.file_mutation=Some(plan);Some(pid)
    }
    // File capabilities are explicit, BSP-only and never inherited from
    // ordinary EXEC. The caller must complete workspace recovery/admission
    // before invoking the writer path. Empty table guarantees no old
    // pathname-based reader descriptors or another write capability.
    pub(crate) fn spawn_workspace_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8])->Option<u64>{
        self.guard();
        if self.slots.iter().any(Option::is_some){return None;}
        let pid=self.spawn_runtime_elf(frames,raw)?;
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        let mut plan=MutationPlan::new();plan.repeat=true;plan.workspace=true;
        t.file_probe=true;t.file_mutation=Some(plan);Some(pid)
    }
    // Explicit console grant. All EXECI clients form one bounded trust
    // domain; ordinary ELF/AP/file clients have no mailbox authority.
    pub(crate) fn spawn_ipc_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8])->Option<u64>{
        self.guard();
        let pid=self.spawn_runtime_elf(frames,raw)?;
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?.mailbox=Some(Mailbox::new());
        Some(pid)
    }
    // Package roles are selected by the operator, never granted by the
    // envelope or inherited from a task. A service has its own mailbox domain.
    pub(crate) fn spawn_package(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8],role:crate::package::Role)->Option<u64>{
        use crate::package::Role;
        self.guard();
        if role==Role::Service && self.slots.iter().flatten().any(|t|t.process.uid==abi::UID_SERVICE){return None;}
        let pid=if role==Role::Service{self.spawn_ipc_elf(frames,raw)?}else{self.spawn_console_elf(frames,raw)?};
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        // The operator-selected service role is the sole source of this UID.
        // Metadata and user syscalls cannot mint or change credentials.
        t.process.uid=if role==Role::Service{abi::UID_SERVICE}else{abi::UID_GUEST};
        t.file_probe=role==Role::Cat;
        Some(pid)
    }
    pub(crate) fn task_uid(&self,pid:u64)->Option<u64>{
        self.guard();
        self.slots.iter().flatten().find(|t|t.process.pid==pid && t.owner.is_none()).map(|t|t.process.uid)
    }
    pub(crate) fn service_waiting(&self,pid:u64)->bool{
        self.guard();
        self.slots.iter().flatten().any(|t|t.process.pid==pid && t.process.uid==abi::UID_SERVICE && t.owner.is_none()
            && !t.service_stopping && t.process.state==ProcessState::Blocked && matches!(t.blocked,Some(Block::Ipc(_)))
            && t.mailbox.as_ref().is_some_and(|q|q.slots.iter().all(Option::is_none)))
    }
    pub(crate) fn service_stopping(&self,pid:u64)->bool{
        self.guard();
        self.slots.iter().flatten().any(|t|t.process.pid==pid && t.process.uid==abi::UID_SERVICE && t.service_stopping && !finished(t.process.state))
    }
    pub(crate) fn service_signal(&mut self,pid:u64,value:u64)->bool{
        self.guard();
        if !matches!(value,1|2){return false;}
        let Some(t)=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid && t.process.uid==abi::UID_SERVICE && t.owner.is_none() && !finished(t.process.state)) else{return false;};
        if t.service_stopping{return false;}
        if !t.mailbox.as_mut().is_some_and(|q|q.push(Message{sender:0,value})){return false;}
        // Mark shutdown only after successful enqueue; a full queue does not
        // lose the ability to retry STOP. No later ping or duplicate STOP.
        if value==2{t.service_stopping=true;}
        true
    }
    pub(crate) fn spawn_readonly_file_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8])->Option<u64>{
        self.guard();
        let pid=self.spawn_runtime_elf(frames,raw)?;
        self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?.file_probe=true;
        Some(pid)
    }
    // Add a distinct read-only task to the admitted binary writer. The
    // writer remains the only holder of the mutation capability.
    pub(crate) fn spawn_mixed_file_reader(&mut self,frames:&mut crate::allocator::Frames,writer:u64)->Option<u64>{
        self.guard();
        if self.slots.iter().flatten().count()!=1 || !self.slots.iter().flatten().any(|t|
            t.process.pid==writer && t.file_mutation.as_ref().is_some_and(|p|p.binary)){return None;}
        let reader=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_probe.elf"))?;
        let w=self.slots.iter().flatten().find(|t|t.process.pid==writer)?;
        let r=self.slots.iter().flatten().find(|t|t.process.pid==reader)?;
        if w.process.space.root==r.process.space.root
            || w.process.space.pages.iter().any(|p|r.process.space.pages.contains(p)){return None;}
        self.slots.iter_mut().flatten().find(|t|t.process.pid==reader)?.file_probe=true;
        Some(reader)
    }
    // Two actual BSP jobs, each with a fresh private address space and
    // descriptor table. Admission is atomic from the scheduler's perspective.
    pub(crate) fn spawn_file_pair(&mut self,frames:&mut crate::allocator::Frames)->Option<(u64,u64)> {
        self.guard();
        if self.slots.iter().any(Option::is_some) {return None;}
        let a=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_probe.elf"))?;
        let b=self.spawn_runtime_elf(frames,include_bytes!("../apps/file_probe.elf"))?;
        let first=self.slots.iter().flatten().find(|t|t.process.pid==a)?;
        let second=self.slots.iter().flatten().find(|t|t.process.pid==b)?;
        if first.process.space.root==second.process.space.root
            || first.process.space.pages.iter().any(|p|second.process.space.pages.contains(p)) {return None;}
        for t in self.slots.iter_mut().flatten() {
            if t.process.pid==a || t.process.pid==b {t.file_probe=true;t.file_pair=true;}
        }
        Some((a,b))
    }
    // Called only on the controller, after the actual CPL3 context and
    // execution lease have been released. No pointer is retained across calls.
    pub(crate) fn service_file_probe(&mut self,storage:&mut crate::nvme::Runtime)->bool {
        self.service_file_probe_for(storage,None)
    }
    pub(crate) fn service_file_probe_for(&mut self,storage:&mut crate::nvme::Runtime,pid:Option<u64>)->bool {
        self.guard();
        let workspace_writer=self.slots.iter().flatten().any(|t|t.file_mutation.as_ref().is_some_and(|p|p.workspace));
        let Some(t)=self.slots.iter_mut().flatten().find(|t| pid.is_none_or(|id|t.process.pid==id) && t.file_probe && !t.ap_runtime
            && t.owner.is_none() && t.process.state==ProcessState::Blocked
            && matches!(t.blocked,Some(Block::FileRead(_)))) else {return false;};
        let Some(Block::FileRead(token))=t.blocked else {crate::halt();};
        let Some(c)=t.context.as_mut() else {crate::halt();};
        if !c.valid(&t.process) || c.frame[14]!=0 {crate::halt();}
        serial::line("");
        let document=t.surface.as_ref().is_some_and(|s|s.document());
        let namespace=t.surface.as_ref().is_some_and(|s|s.namespace());
        let result=if namespace{serve_desktop_files_request(&t.process.space,c.frame[12],c.frame[7],storage,t.surface.as_ref().is_some_and(|s|s.namespace_cut()),t.surface.as_ref().is_some_and(|s|s.home()))}
        else if document{serve_document_request(&t.process.space,c.frame[12],c.frame[7],storage,t.surface.as_ref().is_some_and(|s|s.document_cut()),t.surface.as_ref().is_some_and(|s|s.home()))}
        else if let Some(committed)=t.file_mutation.as_mut() {
            serve_mutation_request(&t.process.space,committed,c.frame[12],storage)
        } else {serve_file_request(&t.process.space,&mut t.file_handles,c.frame[12],storage,workspace_writer)};
        c.frame[14]=result as u64;
        t.blocked=None;t.process.state=ProcessState::Ready;
        t.ready_since=unsafe {crate::timer::tsc()};
        serial::line("");serial::write(if namespace{"ZEROOS_P6_FILES_DATA_RET PID="}else if document{"ZEROOS_P6_DOCUMENT_RET PID="}else if t.file_mutation.is_some() {"ZEROOS_P3_USER_MUTATION_RET PID="} else if t.file_pair {"ZEROOS_P3_FILE_PAIR_RET PID="} else {"ZEROOS_P3_USER_FILE_RET PID="});serial::number(t.process.pid);
        serial::write(" TOKEN=");serial::number(token);serial::write(" RESULT=");serial::number(result as u64);serial::line("");
        true
    }
    pub(crate) fn file_probe_done(&self,pid:u64)->Option<bool> {
        self.guard();
        let Some(t)=self.slots.iter().flatten().find(|t|t.process.pid==pid && t.file_probe) else {return Some(false);};
        if t.owner.is_some() || !finished(t.process.state) {return None;}
        if let Some(p)=t.file_mutation.as_ref().filter(|p|p.workspace){
            return Some(t.process.state==ProcessState::Exited && t.exit_status==Some(77) && p.committed
                && p.repeat_fd.is_none() && p.repeat_batches==3 && p.repeat_writes==1 && p.repeat_seq==5 && p.repeat_next==4);
        }
        Some(t.process.state==ProcessState::Exited && t.exit_status==Some(77) && t.file_mutation.as_ref().map_or(true,|p|p.committed && (!p.repeat || (p.repeat_fd.is_none() && p.repeat_batches==2 && p.repeat_writes==2 && p.repeat_seq==4 && p.repeat_next==4))))
    }
    pub(crate) fn io_wait_request(&self)->Option<(u64,u64)> {
        self.guard();
        self.slots.iter().flatten().find_map(|t| {
            if !t.io_probe || t.owner.is_some() || t.process.state!=ProcessState::Blocked {return None;}
            let Some(Block::IoRead(token))=t.blocked else {return None;};
            Some((t.process.pid,token))
        })
    }
    pub(crate) fn finish_io_wait(&mut self,pid:u64,token:u64,result:u64)->bool {
        self.guard();
        let Some(t)=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid) else {return false;};
        if !t.io_probe || t.owner.is_some() || t.process.state!=ProcessState::Blocked
            || t.blocked!=Some(Block::IoRead(token)) {return false;}
        let Some(c)=t.context.as_mut() else {crate::halt();};
        if !c.valid(&t.process) || c.frame[14]!=0 {crate::halt();}
        c.frame[14]=result;
        t.blocked=None;t.process.state=ProcessState::Ready;
        t.ready_since=unsafe {crate::timer::tsc()};
        serial::line("");serial::write("ZEROOS_P3_IO_WAKE PID=");serial::number(pid);
        serial::write(" TOKEN=");serial::number(token);
        serial::write(" RESULT=");serial::number(result);
        serial::write(" SLICES=");serial::number(t.progress_slices);serial::line("");
        true
    }
    pub(crate) fn report_io_peers(&self,phase:&str,pid:u64,token:u64) {
        self.guard();
        serial::line("");
        for t in self.slots.iter().flatten().filter(|t|t.process.pid!=pid && !finished(t.process.state)) {
            serial::write("ZEROOS_P3_IO_PEER PHASE=");serial::write(phase);
            serial::write(" TOKEN=");serial::number(token);
            serial::write(" PID=");serial::number(t.process.pid);
            serial::write(" SLICES=");serial::number(t.progress_slices);
            serial::write(" DATA=");serial::number(t.stress_progress);serial::line("");
        }
    }
    pub fn list(&self) -> impl Iterator<Item=(u64, &'static str)> + '_ {
        self.slots.iter().filter_map(|s| s.as_ref().map(|t| (t.process.pid, t.process.state.name())))
    }
    // Service only an acknowledged, ownerless BSP execution generation.
    // The full fixed record is copied before inspecting its fields. A failed
    // receive never consumes a message or writes into the caller's memory.
    fn ipc_request(&mut self,index:usize,ptr:u64,len:u64)->Option<i64> {
        let Some(t)=self.slots[index].as_ref() else{return Some(-3);};
        if t.owner.is_some() || t.ap_runtime || t.mailbox.is_none(){return Some(-38);}
        if len!=abi::IPC_BYTES{return Some(-22);}
        let Some(alias)=file_stack_alias(&t.process.space,ptr,len) else{return Some(-14);};
        let pid=t.process.pid;let uid=t.process.uid;
        let mut raw=[0u8;32];
        for (i,b) in raw.iter_mut().enumerate(){*b=unsafe{read_volatile((alias+i as u64) as *const u8)};}
        let word=|i:usize|u64::from_le_bytes(raw[i..i+8].try_into().unwrap());
        let (op,peer,value,reserved)=(word(0),word(8),word(16),word(24));
        if reserved!=0{return Some(-22);}
        match op {
            abi::IPC_SEND=>{
                if uid!=abi::UID_GUEST{return Some(-13);}
                let Some(dst)=self.slots.iter_mut().flatten().find(|t|t.process.pid==peer && !finished(t.process.state)) else{return Some(-3);};
                if dst.ap_runtime || dst.owner.is_some() || dst.process.uid!=uid{return Some(-13);}
                let Some(queue)=dst.mailbox.as_mut() else{return Some(-13);};
                Some(if queue.push(Message{sender:pid,value}){0}else{-11})
            },
            abi::IPC_RECV|abi::IPC_WAIT if peer==0 && value==0=>{
                let Some(msg)=self.slots[index].as_mut().unwrap().mailbox.as_mut().unwrap().pop() else{return if op==abi::IPC_WAIT{None}else{Some(-11)};};
                raw[8..16].copy_from_slice(&msg.sender.to_le_bytes());
                raw[16..24].copy_from_slice(&msg.value.to_le_bytes());
                for (i,&b) in raw.iter().enumerate(){unsafe{write_volatile((alias+i as u64) as *mut u8,b);}}
                Some(0)
            },
            _=>Some(-22),
        }
    }
    fn service_ipc(&mut self){
        for index in 0..TASK_CAPACITY{
            let Some(t)=self.slots[index].as_ref() else{continue;};
            let Some(Block::Ipc(token))=t.blocked else{continue;};
            if token==0 || t.owner.is_some() || t.ap_runtime || t.mailbox.is_none()
                || t.process.state!=ProcessState::Blocked {crate::halt();}
            let Some(c)=t.context.as_ref() else{crate::halt();};
            if !c.valid(&t.process) || c.frame[14]!=0{crate::halt();}
            let (ptr,len)=(c.frame[12],c.frame[7]);
            let Some(result)=self.ipc_request(index,ptr,len) else{continue;};
            let t=self.slots[index].as_mut().unwrap();
            t.context.as_mut().unwrap().frame[14]=result as u64;
            t.blocked=None;t.process.state=ProcessState::Ready;
            t.ready_since=unsafe{crate::timer::tsc()};
        }
    }
    fn wake_blocked(&mut self) {
        self.guard();
        self.service_ipc();
        self.service_stdio();
        self.service_gui();
        if !self.slots.iter().flatten().any(|t| t.owner.is_none() && t.process.state == ProcessState::Blocked) { return; }
        let now = unsafe { crate::timer::tsc() };
        let done: [Option<u64>; TASK_CAPACITY] = core::array::from_fn(|i| self.slots[i].as_ref()
            .filter(|t| t.owner.is_none() && finished(t.process.state)).map(|t| t.process.pid));
        for t in self.slots.iter_mut().flatten() {
            if t.owner.is_some() || t.process.state != ProcessState::Blocked { continue; }
            let ready = match t.blocked {
                Some(Block::Until(deadline)) => now >= deadline,
                Some(Block::WaitPid(pid)) => done.contains(&Some(pid)),
                Some(Block::IoRead(_)) | None => false,
                Some(Block::FileRead(_)) | Some(Block::Ipc(_)) | Some(Block::Stdio(_)) | Some(Block::Gui(_)) => false,
            };
            if ready {
                t.blocked = None;
                t.process.state = ProcessState::Ready;
                t.ready_since=now;
                if t.ap_runtime {serial::line("");}
                serial::write("TASK WAKE: "); serial::number(t.process.pid); serial::line("");
            }
        }
    }
    pub fn dispatch(&mut self) -> Option<(u64, &'static str)> { self.dispatch_inner(false) }
    // Run one user quantum, then return to the console event loop. Never run
    // cooperative/legacy tasks automatically; their command contract stays intact.
    pub fn auto_slice(&mut self) -> bool {
        self.wake_blocked();
        if !self.slots.iter().flatten().any(|t| t.owner.is_none() && t.process.state == ProcessState::Ready
            && t.permits_cpu(self.controller_apic) && t.context.as_ref().is_some_and(|c| c.timed)) { return false; }
        self.dispatch_inner(true).is_some()
    }
    fn dispatch_inner(&mut self, timed_only: bool) -> Option<(u64, &'static str)> {
        self.wake_blocked();
        // Snapshot before borrowing the selected slot. A1 still has one controller.
        let states: [Option<(u64, ProcessState)>; TASK_CAPACITY] = core::array::from_fn(|i| self.slots[i].as_ref().map(|t|
            (t.process.pid, if t.owner.is_some() { ProcessState::Running } else { t.process.state })));
        // Round-robin in monotonic PID order, independent of slot reuse.
        let last = self.last_pid;
        let controller_apic = self.controller_apic;
        let (index, t) = self.slots.iter_mut().enumerate().filter_map(|(i,s)| s.as_mut().map(|t|(i,t)))
            .filter(|(_,t)| t.owner.is_none() && t.process.state == ProcessState::Ready
                && t.permits_cpu(controller_apic)
                && (!timed_only || t.context.as_ref().is_some_and(|c| c.timed)))
            .min_by_key(|(_,t)| (t.process.pid <= last, t.process.pid))?;
        let generation = self.next_execution;
        let Some(next) = generation.checked_add(1) else { crate::halt(); };
        let Some(lease) = t.claim_execution(self.controller_apic, generation) else { crate::halt(); };
        self.next_execution = next;
        let timed = t.context.as_ref().is_some_and(|c| c.timed);
        let ready_since=t.ready_since;
        let dispatch_tsc=unsafe {crate::timer::tsc()};
        let before = if timed && !t.elf_task { unsafe { t.process.data() } } else { 0 };
        let ok = unsafe { if let Some(c) = t.context.as_mut() {
            let expected = cpu::task_entry_stack_top(index) - 40;
            cpu::select_task_entry_stack(index);
            let executed = if c.use_xsave {
                crate::runtime_context::user_probe_mode()==Some(2)
                    && crate::runtime_context::with_user_extended(|| t.process.execute_inner(Some(c)))
            } else { t.process.execute_inner(Some(c)) };
            cpu::restore_entry_stack();
            let executed=executed && cpu::user_abi_bounded();
            if t.elf_task && executed && matches!(t.process.state, ProcessState::Ready | ProcessState::Blocked) && !c.valid(&t.process) {
                // A saved frame outside the bounded code/stack ABI cannot be resumed.
                t.process.state = ProcessState::Faulted;
                true
            } else if t.elf_task {
                executed && match t.process.state {
                    ProcessState::Ready => matches!(read_volatile(addr_of!(CONTEXT_YIELDED)), 1 | 2)
                        && read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected,
                    ProcessState::Blocked => matches!(read_volatile(addr_of!(CONTEXT_YIELDED)), 3 | 4 | 5 | 6 | 7 | 8 | 9)
                        && read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected,
                    ProcessState::Exited => {
                        let f = read_volatile(addr_of!(RETURN_FRAME));
                        t.exit_status = Some(f[0]);
                        f[2] == 0x33 && f[4] == 0x2b && f[5] == expected
                    },
                    ProcessState::Faulted => {
                        let f = read_volatile(addr_of!(PROCESS_FAULT));
                        matches!(f[0], 0 | 1 | 3 | 4 | 5 | 6 | 7 | 10 | 11 | 12 | 13 | 14 | 16 | 17 | 19) && f[3] == 0x33 && f[5] == 0x2b
                            && f[6].wrapping_add(16) == expected
                    },
                    _ => false,
                }
            } else { executed && match t.process.state {
                ProcessState::Ready if timed => c.valid(&t.process)
                    && read_volatile(addr_of!(CONTEXT_YIELDED)) == 2
                    && read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected
                    && t.process.data() >= before,
                ProcessState::Ready => check_yield(&t.process, c)
                    && read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected,
                ProcessState::Blocked if t.blocking_probe => c.valid(&t.process)
                    && matches!(read_volatile(addr_of!(CONTEXT_YIELDED)), 3 | 4 | 5 | 6)
                    && read_volatile(addr_of!(CONTEXT_ENTRY_SP)) == expected,
                ProcessState::Exited if t.blocking_probe => {
                    let f = read_volatile(addr_of!(RETURN_FRAME));
                    f[2] == 0x33 && f[4] == 0x2b && f[5] == expected
                        && f[1] >= t.process.space.code && f[1] < t.process.space.code + 4096
                        && f[3] == t.process.space.stack_top && f[0] == t.process.data()
                },
                ProcessState::Exited if !timed => check_resume_exit_at(&t.process, expected),
                // Only trusted probe code today: an unexpected fault is a regression.
                _ => false,
            } }
        } else if t.fault_probe {
            t.process.execute() && t.process.state == ProcessState::Faulted
                && read_volatile(addr_of!(PROCESS_FAULT))[0] == 6
                && read_volatile(addr_of!(RETURN_FRAME)) == [0; 6]
        } else { t.process.run() } };
        if !ok {
            serial::line("TASK_TABLE_EXECUTION_FAILED"); crate::halt();
        }
        if t.process.state == ProcessState::Blocked {
            let c = t.context.as_mut().unwrap();
            let arg = c.frame[12];
            let reason = unsafe { read_volatile(addr_of!(CONTEXT_YIELDED)) };
            t.blocked=if reason==5 {
                // Fixture capability, not a raw-disk syscall for ordinary ELF.
                if t.io_probe && !t.ap_runtime && arg==0 {Some(Block::IoRead(lease.generation))}
                else {c.frame[14]=-38i64 as u64;None}
            } else if reason==6 {
                // Explicit BSP-only file capability; unadmitted ELF receives ENOSYS.
                if t.file_probe && !t.ap_runtime && t.process.uid==abi::UID_GUEST {Some(Block::FileRead(lease.generation))}
                else {c.frame[14]=-38i64 as u64;None}
            } else if reason==7 {
                if t.elf_task && !t.ap_runtime && t.mailbox.is_some(){Some(Block::Ipc(lease.generation))}
                else {c.frame[14]=-38i64 as u64;None}
            } else if reason==8 {
                if t.elf_task && !t.ap_runtime && t.process.uid==abi::UID_GUEST && t.stdio.is_some(){Some(Block::Stdio(lease.generation))}
                else {c.frame[14]=-38i64 as u64;None}
            } else if reason==9 {
                if t.elf_task && !t.ap_runtime && t.process.uid==abi::UID_GUEST && t.surface.is_some(){Some(Block::Gui(lease.generation))}
                else {c.frame[14]=-38i64 as u64;None}
            } else {resolve_block(t.process.pid,arg,reason,&states,&mut c.frame[14])};
            if matches!(t.blocked,Some(Block::Stdio(_))|Some(Block::Gui(_))) {
                // Foreground byte stream: avoid interleaving kernel diagnostics.
            } else if t.blocked.is_some() {
                serial::write("TASK BLOCK: "); serial::number(t.process.pid); serial::line("");
            } else { t.process.state = ProcessState::Ready; }
        }
        if t.blocking_probe && t.process.state == ProcessState::Exited {
            serial::write("TASK BLOCK EXIT: "); serial::number(t.process.pid); serial::write(" STATUS: ");
            serial::number(unsafe { t.process.data() }); serial::line("");
        }
        if t.elf_task {
            if t.process.state == ProcessState::Ready && unsafe { read_volatile(addr_of!(CONTEXT_YIELDED)) } == 2 {
                t.progress_slices = t.progress_slices.saturating_add(1);
                if t.progress_slices == 2 && t.stdio.is_none() { serial::write("TASK ELF PREEMPT: "); serial::number(t.process.pid); serial::line(""); }
            }
            if let Some(status) = t.exit_status {
                if t.io_probe || t.file_probe {serial::line("");}
                serial::write("TASK ELF EXIT: "); serial::number(t.process.pid); serial::write(" STATUS: "); serial::number(status); serial::line("");
            }
        }
        if timed && !t.elf_task && !t.blocking_probe && unsafe { t.process.data() } > before {
            t.progress_slices = t.progress_slices.saturating_add(1);
            if t.progress_slices == 2 {
                serial::write("TASK TIMER PROGRESS: "); serial::number(t.process.pid); serial::line("");
            }
        }
        if !t.acknowledge_execution(lease, self.kernel_root) {
            serial::line("TASK_TABLE_EXECUTION_FAILED"); crate::halt();
        }
        if let Some(Block::IoRead(token))=t.blocked {
            // The execution lease has been acknowledged; no active user context.
            serial::line("");serial::write("ZEROOS_P3_IO_BLOCK PID=");serial::number(t.process.pid);
            serial::write(" TOKEN=");serial::number(token);
            serial::write(" SLICES=");serial::number(t.progress_slices);serial::line("");
        }
        if timed {self.perf[0].add(ready_since,dispatch_tsc);}
        if t.elf_task {t.stress_progress=unsafe {t.process.data()};}
        if t.process.state==ProcessState::Ready {t.ready_since=unsafe {crate::timer::tsc()};}
        self.last_pid = t.process.pid;
        Some((t.process.pid, if t.process.state == ProcessState::Ready {
            if timed { "PREEMPTED" } else { "YIELDED" }
        } else { t.process.state.name() }))
    }
    pub fn cancel(&mut self, pid: u64) -> bool {
        self.guard();
        let Some(t) = self.slots.iter_mut().filter_map(Option::as_mut).find(|t| t.process.pid == pid) else { return false; };
        if t.owner.is_some() || !matches!(t.process.state, ProcessState::Ready | ProcessState::Blocked) { return false; }
        t.blocked = None;
        t.mailbox=None;t.stdio=None;t.surface=None;
        t.process.state = ProcessState::Cancelled;
        true
    }
    pub fn reap(&mut self, frames: &mut crate::allocator::Frames) -> usize {
        self.reap_for(frames,None)
    }
    pub(crate) fn reap_for(&mut self,frames:&mut crate::allocator::Frames,pid:Option<u64>)->usize {
        self.wake_blocked();
        let mut count = 0;
        for slot in &mut self.slots {
            if !slot.as_ref().is_some_and(|t| pid.is_none_or(|id|id==t.process.pid) && t.owner.is_none() && matches!(t.process.state,
                ProcessState::Exited | ProcessState::Faulted | ProcessState::Cancelled)) { continue; }
            let before = frames.remaining();
            let t = slot.take().unwrap();
            let owned = 6 + t.process.space.extra.iter().filter(|&&p| p != 0).count() as u64;
            let pid=t.process.pid;
            // Count the separate writable capability as well as ordinary
            // read-only handles. Dropping the task releases both tables.
            let live_files=t.file_handles.slots.iter().flatten().count()
                + usize::from(t.file_mutation.as_ref().is_some_and(|p|p.repeat_fd.is_some()));
            if !unsafe { t.process.destroy(frames) } || frames.remaining() != before + owned {
                serial::line("TASK_TABLE_REAP_FAILED"); crate::halt();
            }
            if t.file_probe {
                // The slot and its owned descriptor table are no longer reachable.
                serial::line("");serial::write(if t.file_mutation.is_some() {"ZEROOS_P3_USER_MUTATION_REAP PID="} else if t.file_pair {"ZEROOS_P3_FILE_PAIR_REAP PID="} else {"ZEROOS_P3_USER_FILE_REAP PID="});serial::number(pid);
                serial::write(" HANDLES=");serial::number(live_files as u64);serial::line("");
            }
            if t.ap_runtime {
                serial::line("");serial::write("TASK AP RECLAIM_OK PID=");serial::number(pid);serial::line("");
            }
            count += 1;
        }
        count
    }
}

pub fn task_table_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let mut table = TaskTable::new();
    if table.spawn(frames) != Some(1000) || table.spawn_inner(frames, true) != Some(1001)
        || table.spawn(frames) != Some(1002) || table.spawn(frames) != Some(1003)
        || table.spawn(frames).is_some() || frames.remaining() != before - 24
        || table.reap(frames) != 0 || table.cancel(999) { return false; }
    if table.slots[BASE_TASK_CAPACITY..].iter().any(Option::is_some){return false;}
    for (i, a) in table.slots[..BASE_TASK_CAPACITY].iter().enumerate() {
        let Some(a) = a else { return false; };
        if a.process.state != ProcessState::Ready || unsafe { a.process.data() } != 0 { return false; }
        for b in table.slots.iter().skip(i+1).flatten() {
            if a.process.space.root == b.process.space.root || a.process.space.pages.iter().any(|p| b.process.space.pages.contains(p)) { return false; }
        }
    }
    serial::line("TASK_TABLE_CAPACITY_OK");
    if table.dispatch() != Some((1000, "EXITED")) || table.cancel(1000)
        || table.dispatch() != Some((1001, "FAULTED")) || !table.cancel(1002) || table.cancel(1002)
        || table.reap(frames) != 3 || frames.remaining() != before - 6
        || table.spawn(frames) != Some(1004) || table.cancel(1000)
        || table.dispatch() != Some((1003, "EXITED")) || table.dispatch() != Some((1004, "EXITED"))
        || table.dispatch().is_some() || table.next_execution != 5
        || table.slots.iter().flatten().any(|t| t.owner.is_some()) { return false; }
    serial::line("TASK_TABLE_DISPATCH_OK");
    if table.reap(frames) != 2 || table.reap(frames) != 0 || table.list().count() != 0
        || frames.remaining() != before || unsafe { paging::current_cr3() } != table.kernel_root { return false; }
    serial::line("TASK_TABLE_RECLAIM_OK");
    // A2: after every dispatch the owning CPU's context slot is empty again.
    if read_active_context_slot(table.controller_apic) != Some(0) { return false; }
    serial::line("TASK_TABLE_CONTEXT_SLOT_CLEARED_OK");
    // A2: a lease cannot be claimed while the CPU-local slot is live.
    let mut live = TaskTable::new();
    live.next_pid = 2000;
    if live.spawn(frames) != Some(2000) || frames.remaining() != before - 6 { return false; }
    let slot = context_slot_for_apic(live.controller_apic).unwrap();
    if slot == 0 { return false; }
    // Simulate a stale live slot from a previous unacknowledged dispatch: the
    // actual claim path must reject it without changing owner or generation.
    let t = live.slots.iter_mut().flatten().find(|t| t.process.pid == 2000).unwrap();
    let owner_before = t.owner;
    let generation_before = live.next_execution;
    write_active_context_slot(live.controller_apic, slot);
    if t.claim_execution(live.controller_apic, live.next_execution).is_some() { return false; }
    if t.owner != owner_before || live.next_execution != generation_before { return false; }
    write_active_context_slot(live.controller_apic, 0);
    if live.dispatch() != Some((2000, "EXITED")) { return false; }
    if read_active_context_slot(live.controller_apic) != Some(0) { return false; }
    if live.cancel(2000) || live.reap(frames) != 1 || frames.remaining() != before { return false; }
    serial::line("TASK_TABLE_CONTEXT_SLOT_OWNERSHIP_OK");
    true
}

// Shared trusted context payload for boot diagnostics and runtime cooperative dispatch.
const RESUME_PAYLOAD: &[u8] = include_bytes!("resume_payload.bin");
const RESUME_YIELD_RETURN: u64 = 84;
const RESUME_EXIT_RETURN: u64 = 296;
unsafe fn check_yield(p: &Process, c: &ResumeContext) -> bool {
    p.state == ProcessState::Ready && c.valid(p)
        && c.frame[..14].iter().enumerate().all(|(i, &v)| v == p.pid + i as u64 + 1)
        && c.frame[14] == 0 && c.frame[15] == p.space.code + RESUME_YIELD_RETURN
        && c.frame[17] & 0x41 == 0x41 && c.frame[18] == p.space.stack_top - 8
        && read_volatile((p.space.stack_phys + 4088) as *const u64) == p.pid
        && c.fx[160..168] == p.pid.to_le_bytes() && c.fx[400..408] == (p.pid+1).to_le_bytes()
        && read_volatile(addr_of!(RETURN_FRAME)) == [0; 6] && read_volatile(addr_of!(PROCESS_FAULT))[0] == 255
}
unsafe fn check_resume_exit(p: &Process) -> bool {
    let sp = read_volatile(addr_of!(RETURN_FRAME))[5];
    cpu::on_ring0_entry_stack(sp) && check_resume_exit_at(p, sp)
}
unsafe fn check_resume_exit_at(p: &Process, expected_sp: u64) -> bool {
    let f = read_volatile(addr_of!(RETURN_FRAME));
    p.state == ProcessState::Exited && p.data() == p.pid && f[0] == p.pid
        && f[1] == p.space.code + RESUME_EXIT_RETURN && f[2] == 0x33
        && f[3] == p.space.stack_top && f[4] == 0x2b && f[5] == expected_sp
}
pub unsafe fn resume_context_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining(); let kernel = paging::current_cr3();
    let Some(mut a) = Process::create_payload(frames, 70, RESUME_PAYLOAD) else { return false; };
    let Some(mut b) = Process::create_payload(frames, 90, RESUME_PAYLOAD) else { return false; };
    if frames.remaining() != before - 12 || a.space.root == b.space.root
        || a.space.pages.iter().any(|p| b.space.pages.contains(p)) { return false; }
    let mut ca = ResumeContext::new(a.entry, a.space.stack_top);
    let mut cb = ResumeContext::new(b.entry, b.space.stack_top);
    if !a.execute_inner(Some(&mut ca)) || !check_yield(&a, &ca) || b.data() != 0 { return false; }
    if !b.execute_inner(Some(&mut cb)) || !check_yield(&b, &cb) || a.data() != 0 { return false; }
    serial::line("USER_CONTEXT_SAVE_OK");
    if !a.execute_inner(Some(&mut ca)) || !check_resume_exit(&a) || b.data() != 0 { return false; }
    if !b.execute_inner(Some(&mut cb)) || !check_resume_exit(&b) || a.data() != a.pid { return false; }
    serial::line("USER_CONTEXT_RESUME_OK");
    if !a.destroy(frames) || !b.destroy(frames) || frames.remaining() != before
        || paging::current_cr3() != kernel || read_active_context_slot(execution_apic_id()) != Some(0) { return false; }
    serial::line("USER_CONTEXT_RECLAIM_OK");
    extended_resume_self_test(frames)
}

// Assembled from tests/user_xstate_payload.S. Trusted non-timed BSP only.
const USER_XSTATE_PAYLOAD: &[u8] = &[0x48,0x8b,0x5c,0x24,0xf8,0xc4,0x61,0xf9,0x6e,0xfb,0xc4,0x43,0x05,0x18,0xff,0x01,0xb8,0x27,0x00,0x00,0x00,0xcd,0x80,0x48,0x39,0xd8,0x75,0x1b,0xe8,0x18,0x00,0x00,0x00,0xb8,0x18,0x00,0x00,0x00,0xcd,0x80,0xe8,0x0c,0x00,0x00,0x00,0x48,0x89,0xda,0xb8,0x3c,0x00,0x00,0x00,0xcd,0x80,0x0f,0x0b,0xc4,0x61,0xf9,0x7e,0xf8,0x48,0x39,0xd8,0x75,0xf4,0xc4,0x63,0x7d,0x19,0xf8,0x01,0xc4,0xe1,0xf9,0x7e,0xc0,0x48,0x39,0xd8,0x75,0xe4,0xc3];
unsafe fn extended_resume_self_test(frames:&mut crate::allocator::Frames)->bool {
    let before=frames.remaining();
    let kernel=paging::current_cr3();
    let mode=crate::runtime_context::user_probe_mode();
    if mode==Some(1) { return true; }
    if mode!=Some(2) { return false; }
    // Allocate and construct private task contexts before enabling OSXSAVE.
    let Some(mut a)=Process::create_payload(frames,81,USER_XSTATE_PAYLOAD) else { return false; };
    let Some(mut b)=Process::create_payload(frames,97,USER_XSTATE_PAYLOAD) else { return false; };
    if frames.remaining()!=before-12 || a.space.root==b.space.root
        || a.space.pages.iter().any(|p|b.space.pages.contains(p)) { return false; }
    let mut xa=ResumeContext::new(a.entry,a.space.stack_top);
    let mut xb=ResumeContext::new(b.entry,b.space.stack_top);
    xa.select_xsave(true);
    xb.select_xsave(true);
    let ok=crate::runtime_context::with_user_extended(|| {
        let saved=|p:&Process,c:&ResumeContext| {
            p.state==ProcessState::Ready && c.valid(p)
                && c.frame[15]==p.space.code+40 && c.frame[18]==p.space.stack_top
                && c.extended.0[512]&4!=0
                && c.extended.0[400..408]==p.pid.to_le_bytes()
                && c.extended.0[816..824]==p.pid.to_le_bytes()
                && unsafe {read_volatile(addr_of!(CALLS))}==[1,0,0,0,0]
        };
        let exited=|p:&Process| {
            let f=unsafe {read_volatile(addr_of!(RETURN_FRAME))};
            p.state==ProcessState::Exited && f[0]==p.pid && f[1]==p.space.code+55
                && f[2]==0x33 && f[3]==p.space.stack_top && f[4]==0x2b
        };
        unsafe {
            a.execute_inner(Some(&mut xa)) && saved(&a,&xa)
                && b.execute_inner(Some(&mut xb)) && saved(&b,&xb)
                && a.execute_inner(Some(&mut xa)) && exited(&a)
                && b.execute_inner(Some(&mut xb)) && exited(&b)
        }
    });
    if !ok || !cpu::user_abi_bounded() || !a.destroy(frames) || !b.destroy(frames)
        || frames.remaining()!=before || paging::current_cr3()!=kernel
        || read_active_context_slot(execution_apic_id())!=Some(0) { return false; }
    serial::line("ZEROOS_P2_USER_XSTATE_OK");
    extended_timer_self_test(frames)
}

// CPU-bound, no syscall or voluntary yield; the actual one-shot LAPIC IRQ
// must return to the dispatcher. Both halves of YMM15 contain distinct tags.
const USER_XSTATE_TIMER_PAYLOAD: &[u8] = &[0x48,0x8b,0x5c,0x24,0xf8,0x48,0x89,0xda,0x48,0xf7,0xd2,0xc4,0x61,0xf9,0x6e,0xfb,0xc4,0xe1,0xf9,0x6e,0xc2,0xc4,0x63,0x05,0x18,0xf8,0x01,0xc4,0x61,0xf9,0x7e,0xf8,0x48,0x39,0xd8,0x75,0x17,0xc4,0x63,0x7d,0x19,0xf8,0x01,0xc4,0xe1,0xf9,0x7e,0xc0,0x48,0x39,0xd0,0x75,0x07,0x48,0xff,0x44,0x24,0xf0,0xeb,0xdf,0x0f,0x0b];
const XSTATE_TIMER_LOOP:u64=27;
const XSTATE_TIMER_FAIL:u64=60;
unsafe fn extended_timer_self_test(frames:&mut crate::allocator::Frames)->bool {
    let before=frames.remaining();
    let kernel=paging::current_cr3();
    let Some(mut a)=Process::create_payload(frames,83,USER_XSTATE_TIMER_PAYLOAD) else { return false; };
    let Some(mut b)=Process::create_payload(frames,101,USER_XSTATE_TIMER_PAYLOAD) else { return false; };
    if frames.remaining()!=before-12 || a.space.root==b.space.root
        || a.space.pages.iter().any(|p|b.space.pages.contains(p)) { return false; }
    let mut xa=ResumeContext::timed(a.entry,a.space.stack_top);
    let mut xb=ResumeContext::timed(b.entry,b.space.stack_top);
    xa.select_xsave(true);
    xb.select_xsave(true);
    let ok=crate::runtime_context::with_user_extended(|| {
        // Every counted slice must come from the hardware timer, execute
        // the loop without resetting RIP, and advance its private counter.
        // A bounded warm-up handles an IRQ arriving during initialization.
        let slice=|p:&mut Process,c:&mut ResumeContext| -> Option<bool> {
            unsafe {
                let progress=p.data();
                if !p.execute_inner(Some(c)) || p.state!=ProcessState::Ready || !c.valid(p)
                    || read_volatile(addr_of!(CONTEXT_YIELDED))!=2
                    || read_volatile(addr_of!(CALLS))!=[0;5]
                    || read_volatile(addr_of!(PROCESS_FAULT))[0]!=255
                    || read_volatile(addr_of!(RETURN_FRAME))!=[0;6]
                    || read_active_context_slot(execution_apic_id())!=Some(0)
                    || paging::current_cr3()!=kernel
                    || !cpu::default_entry_stack_selected()
                    || !cpu::on_ring0_entry_stack(read_volatile(addr_of!(CONTEXT_ENTRY_SP)))
                    || c.frame[18]!=p.space.stack_top { return None; }
                let now=p.data();
                if now<progress { return None; }
                if now==progress { return Some(false); }
                if c.frame[15]<p.space.code+XSTATE_TIMER_LOOP
                    || c.frame[15]>=p.space.code+XSTATE_TIMER_FAIL
                    || c.extended.0[512]&6!=6
                    || c.extended.0[400..408]!=p.pid.to_le_bytes()
                    || c.extended.0[408..416]!=[0;8]
                    || c.extended.0[816..824]!=(!p.pid).to_le_bytes()
                    || c.extended.0[824..832]!=[0;8]
                    || read_volatile((p.space.stack_phys+4088) as *const u64)!=p.pid { return None; }
                Some(true)
            }
        };
        let mut counts=[0usize;2];
        for _ in 0..8 {
            let b_before=unsafe { b.data() };
            let Some(pa)=slice(&mut a,&mut xa) else { return false; };
            if unsafe { b.data() }!=b_before { return false; }
            let a_before=unsafe { a.data() };
            let Some(pb)=slice(&mut b,&mut xb) else { return false; };
            if unsafe { a.data() }!=a_before { return false; }
            counts[0]+=pa as usize;
            counts[1]+=pb as usize;
            if counts[0]>=4 && counts[1]>=4 { break; }
        }
        if counts[0]<4 || counts[1]<4 { return false; }
        // Both contexts are suspended with acknowledged timer return, not
        // live on any CPU. Record measured progress, then cancel/reclaim.
        serial::write("ZEROOS_P2_USER_XSTATE_TIMER PID=83 SLICES=");
        serial::number(counts[0] as u64); serial::line("");
        serial::write("ZEROOS_P2_USER_XSTATE_TIMER PID=101 SLICES=");
        serial::number(counts[1] as u64); serial::line("");
        true
    });
    if !ok || !cpu::user_abi_bounded() || a.state!=ProcessState::Ready
        || b.state!=ProcessState::Ready || paging::current_cr3()!=kernel
        || read_active_context_slot(execution_apic_id())!=Some(0)
        || !cpu::default_entry_stack_selected() { return false; }
    a.state=ProcessState::Cancelled;
    b.state=ProcessState::Cancelled;
    if !a.destroy(frames) || !b.destroy(frames) || frames.remaining()!=before { return false; }
    serial::line("ZEROOS_P2_USER_XSTATE_TIMER_OK");
    extended_tasktable_self_test(frames)
}

// Use the same TaskTable dispatch, lease, TSS selection and reaper as
// the terminal. No outer OSXSAVE scope: every quantum chooses its own ABI.
unsafe fn extended_tasktable_self_test(frames:&mut crate::allocator::Frames)->bool {
    let before=frames.remaining();
    let allocated=match frames.audit_allocated() {Some(n)=>n,None=>return false};
    let mut table=TaskTable::new();
    table.next_pid=181;
    if table.spawn_kind(frames,false,true,true,None,true)!=Some(181)
        || table.spawn_timed(frames)!=Some(182)
        || table.spawn_kind(frames,false,true,true,None,true)!=Some(183)
        || frames.remaining()!=before-18 {return false;}
    for i in 0..3 {
        let p=&table.slots[i].as_ref().unwrap().process;
        for j in i+1..3 {
            let q=&table.slots[j].as_ref().unwrap().process;
            if p.space.root==q.space.root || p.space.pages.iter().any(|v|q.space.pages.contains(v)) {return false;}
        }
    }
    let mut counts=[0usize;3];
    for round in 0..8 {
        for i in 0..3 {
            let old:[u64;3]=core::array::from_fn(|j| table.slots[j].as_ref().unwrap().process.data());
            let generation=table.next_execution;
            let pid=181+i as u64;
            if table.dispatch()!=Some((pid,"PREEMPTED")) || table.next_execution!=generation+1
                || !cpu::user_abi_bounded() || !cpu::default_entry_stack_selected()
                || read_active_context_slot(execution_apic_id())!=Some(0)
                || paging::current_cr3()!=table.kernel_root
                || read_volatile(addr_of!(CONTEXT_YIELDED))!=2 {return false;}
            for j in 0..3 {
                let t=table.slots[j].as_ref().unwrap();
                if t.owner.is_some() || t.process.state!=ProcessState::Ready
                    || !t.permits_cpu(table.controller_apic) {return false;}
                let now=t.process.data();
                if j!=i {if now!=old[j] {return false;} continue;}
                let c=t.context.as_ref().unwrap();
                if !c.valid(&t.process) || c.use_xsave!=(i!=1) || now<old[j] {return false;}
                if i==1 && c.extended.0.iter().any(|&v|v!=0) {return false;}
                if now>old[j] {
                    if i!=1 && (c.frame[15]<t.process.space.code+XSTATE_TIMER_LOOP
                        || c.frame[15]>=t.process.space.code+XSTATE_TIMER_FAIL
                        || c.extended.0[512]&6!=6
                        || c.extended.0[400..408]!=pid.to_le_bytes()
                        || c.extended.0[408..416]!=[0;8]
                        || c.extended.0[816..824]!=(!pid).to_le_bytes()
                        || c.extended.0[824..832]!=[0;8]) {return false;}
                    counts[j]+=1;
                }
                if t.progress_slices!=counts[j] as u64 {return false;}
            }
        }
        if counts.iter().all(|&n|n>=4) {break;}
        if round==7 {return false;}
    }
    for i in 0..3 {
        if counts[i]<4 || !table.cancel(181+i as u64) {return false;}
    }
    if table.auto_slice() || table.reap(frames)!=3 || table.list().count()!=0
        || frames.remaining()!=before || frames.audit_allocated()!=Some(allocated) {return false;}
    for (i,n) in counts.into_iter().enumerate() {
        serial::write("ZEROOS_P2_XSTATE_TASKTABLE PID="); serial::number(181+i as u64);
        serial::write(" MODE="); serial::number(if i==1 {1} else {2});
        serial::write(" SLICES="); serial::number(n as u64); serial::line("");
    }
    serial::line("ZEROOS_P2_XSTATE_TASKTABLE_OK");
    runtime_elf_xstate_self_test(frames)
}

// Actual ELF admission path used by the terminal. The test image derives its
// PID from the syscall, not a host-seeded private register or stack word.
const RUNTIME_XSTATE_ELF_CODE:&[u8]=&[0x48,0xc7,0x44,0x24,0xe8,0x42,0x00,0x00,0x00,0xd9,0xbc,0x24,0xd0,0xfd,0xff,0xff,0x66,0x81,0xbc,0x24,0xd0,0xfd,0xff,0xff,0x7f,0x03,0x0f,0x85,0x1d,0x01,0x00,0x00,0x0f,0xae,0x9c,0x24,0xcc,0xfd,0xff,0xff,0x81,0xbc,0x24,0xcc,0xfd,0xff,0xff,0x80,0x1f,0x00,0x00,0x0f,0x85,0x04,0x01,0x00,0x00,0xc5,0xfe,0x7f,0x84,0x24,0xe0,0xfd,0xff,0xff,0xc5,0xfe,0x7f,0x8c,0x24,0x00,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0x94,0x24,0x20,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0x9c,0x24,0x40,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0xa4,0x24,0x60,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0xac,0x24,0x80,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0xb4,0x24,0xa0,0xfe,0xff,0xff,0xc5,0xfe,0x7f,0xbc,0x24,0xc0,0xfe,0xff,0xff,0xc5,0x7e,0x7f,0x84,0x24,0xe0,0xfe,0xff,0xff,0xc5,0x7e,0x7f,0x8c,0x24,0x00,0xff,0xff,0xff,0xc5,0x7e,0x7f,0x94,0x24,0x20,0xff,0xff,0xff,0xc5,0x7e,0x7f,0x9c,0x24,0x40,0xff,0xff,0xff,0xc5,0x7e,0x7f,0xa4,0x24,0x60,0xff,0xff,0xff,0xc5,0x7e,0x7f,0x6c,0x24,0x80,0xc5,0x7e,0x7f,0x74,0x24,0xa0,0xc5,0x7e,0x7f,0x7c,0x24,0xc0,0x48,0x8d,0xb4,0x24,0xe0,0xfd,0xff,0xff,0x31,0xc9,0x48,0x83,0x3c,0xce,0x00,0x75,0x6e,0xff,0xc1,0x83,0xf9,0x40,0x72,0xf2,0x48,0xc7,0x44,0x24,0xe8,0x41,0x00,0x00,0x00,0xb8,0x27,0x00,0x00,0x00,0xcd,0x80,0x48,0x89,0xc3,0x48,0x89,0xda,0x48,0xf7,0xd2,0xc4,0x61,0xf9,0x6e,0xfb,0xc4,0xe1,0xf9,0x6e,0xc2,0xc4,0x63,0x05,0x18,0xf8,0x01,0xb8,0x27,0x00,0x00,0x00,0xcd,0x80,0x48,0x39,0xd8,0x75,0x30,0xb8,0x18,0x00,0x00,0x00,0xcd,0x80,0xc4,0x61,0xf9,0x7e,0xf8,0x48,0x39,0xd8,0x75,0x1f,0xc4,0x63,0x7d,0x19,0xf8,0x01,0xc4,0xe1,0xf9,0x7e,0xc0,0x48,0x39,0xd0,0x75,0x0f,0x48,0x89,0x5c,0x24,0xf0,0x48,0x89,0xda,0xb8,0x3c,0x00,0x00,0x00,0xcd,0x80,0x0f,0x0b,0xff,0xc1,0x48,0x89,0x4c,0x24,0xe8,0x0f,0x0b];
const RUNTIME_XSTATE_YIELD:u64=276;
const RUNTIME_XSTATE_EXIT_GATE:u64=315;
const RUNTIME_XSTATE_EXIT:u64=317;
unsafe fn runtime_elf_xstate_self_test(frames:&mut crate::allocator::Frames)->bool {
    let before=frames.remaining();
    let Some(allocated)=frames.audit_allocated() else {return false;};
    let mut table=TaskTable::new();
    table.next_pid=191;
    if table.spawn_runtime_elf(frames,b"not ELF").is_some() || frames.remaining()!=before {return false;}
    let template=crate::elf::HELLO;
    if crate::elf::parse(template).is_none() || template.len()<4096 {return false;}
    let mut raw=[0u8;4096+RUNTIME_XSTATE_ELF_CODE.len()];
    raw[..4096].copy_from_slice(&template[..4096]);
    raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
    raw[40..48].fill(0); raw[58..64].fill(0);
    let len=(RUNTIME_XSTATE_ELF_CODE.len() as u64).to_le_bytes();
    raw[96..104].copy_from_slice(&len); raw[104..112].copy_from_slice(&len);
    raw[4096..].copy_from_slice(RUNTIME_XSTATE_ELF_CODE);
    if table.spawn_runtime_elf(frames,&raw)!=Some(191) {return false;}
    // Only the final exit instruction changes. A fault before this site or
    // before the validated progress store is NOT the expected fault.
    let at=4096+RUNTIME_XSTATE_EXIT_GATE as usize;
    raw[at..at+2].copy_from_slice(&[0x0f,0x0b]);
    if table.spawn_runtime_elf(frames,&raw)!=Some(192) || frames.remaining()!=before-12 {return false;}
    let a=table.slots[0].as_ref().unwrap();
    let b=table.slots[1].as_ref().unwrap();
    if a.process.space.root==b.process.space.root
        || a.process.space.pages.iter().any(|p|b.process.space.pages.contains(p)) {return false;}
    let mut yielded=[false;2];
    let mut done=[false;2];
    for _ in 0..32 {
        if done.iter().all(|&v|v) {break;}
        let Some((pid,state))=table.dispatch() else {return false;};
        if !(191..=192).contains(&pid) {return false;}
        let i=(pid-191) as usize;
        let t=table.slots[i].as_ref().unwrap();
        let c=t.context.as_ref().unwrap();
        if done[i] || !c.use_xsave || t.owner.is_some() || !cpu::user_abi_bounded()
            || !cpu::default_entry_stack_selected() || paging::current_cr3()!=table.kernel_root
            || read_active_context_slot(execution_apic_id())!=Some(0) {return false;}
        let reason=read_volatile(addr_of!(CONTEXT_YIELDED));
        let initial=read_volatile((t.process.space.stack_phys+4072) as *const u64);
        // Trace every actual return so a failed assertion is distinguishable
        // from an early fault or dirty initial register. Not success evidence.
        let fault=read_volatile(addr_of!(PROCESS_FAULT));
        let ret=read_volatile(addr_of!(RETURN_FRAME));
        serial::write("XSTATE ELF TRACE PID="); serial::number(pid);
        serial::write(" STATE="); serial::write(state);
        serial::write(" REASON="); serial::number(reason);
        serial::write(" INITIAL="); serial::number(initial);
        serial::write(" VECTOR="); serial::number(fault[0]);
        serial::write(" RIP=");
        serial::number(if fault[0]!=255 {fault[2]} else if state=="EXITED" {ret[1]} else {c.frame[15]});
        serial::line("");
        match state {
            "PREEMPTED" if reason==2 => {},
            "PREEMPTED" if reason==1 => {
                if initial!=65 || yielded[i] || !c.valid(&t.process) || c.frame[15]!=t.process.entry+RUNTIME_XSTATE_YIELD
                    || c.extended.0[512]&6!=6
                    || c.extended.0[400..408]!=pid.to_le_bytes() || c.extended.0[408..416]!=[0;8]
                    || c.extended.0[816..824]!=(!pid).to_le_bytes() || c.extended.0[824..832]!=[0;8] {return false;}
                yielded[i]=true;
            },
            "EXITED" if i==0 => {
                let f=read_volatile(addr_of!(RETURN_FRAME));
                if initial!=65 || !yielded[i] || t.exit_status!=Some(pid) || t.process.data()!=pid
                    || f[0]!=pid || f[1]!=t.process.entry+RUNTIME_XSTATE_EXIT {return false;}
                done[i]=true;
            },
            "FAULTED" if i==1 => {
                let f=read_volatile(addr_of!(PROCESS_FAULT));
                if initial!=65 || !yielded[i] || t.exit_status.is_some() || t.process.data()!=pid
                    || f[0]!=6 || f[2]!=t.process.entry+RUNTIME_XSTATE_EXIT_GATE {return false;}
                done[i]=true;
            },
            _=>return false,
        }
    }
    if !done.iter().all(|&v|v) || table.auto_slice() || table.reap(frames)!=2
        || table.list().count()!=0 || frames.remaining()!=before
        || frames.audit_allocated()!=Some(allocated) {return false;}
    serial::line("ZEROOS_P2_XSTATE_RUNTIME_ELF_OK");
    if !crate::runtime_context::xstate_audit() {return false;}
    serial::line("ZEROOS_P2_XSTATE_AUDIT_OK");
    true
}

// The same TaskTable used by the terminal: exercise yield, fairness, exit and
// cancellation after suspension, with distinct actual TSS entry stack addresses.
pub fn task_resume_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let mut table = TaskTable::new();
    if table.spawn_resume(frames) != Some(1000) || table.spawn_resume(frames) != Some(1001)
        || frames.remaining() != before - 12 { return false; }
    let (a,b) = (cpu::task_entry_stack_top(0),cpu::task_entry_stack_top(1));
    if a == b || a.abs_diff(b) < 32*1024 || a % 16 != 0 || b % 16 != 0 { return false; }
    if table.dispatch() != Some((1000,"YIELDED")) || !cpu::default_entry_stack_selected()
        || table.dispatch() != Some((1001,"YIELDED")) || !cpu::default_entry_stack_selected()
        || table.reap(frames) != 0 || frames.remaining() != before - 12
        || table.dispatch() != Some((1000,"EXITED")) || table.dispatch() != Some((1001,"EXITED"))
        || table.dispatch().is_some() { return false; }
    serial::line("TASK_RESUME_ROUND_ROBIN_OK");
    // dispatch validates the actual hardware entry frame against the selected slot.
    if !cpu::default_entry_stack_selected() { return false; }
    serial::line("TASK_RESUME_STACKS_OK");
    if table.reap(frames) != 2 || frames.remaining() != before
        || table.spawn_resume(frames) != Some(1002)
        || table.dispatch() != Some((1002,"YIELDED")) || !table.cancel(1002)
        || table.dispatch().is_some() || table.reap(frames) != 1 || table.reap(frames) != 0
        || table.list().count() != 0 || frames.remaining() != before
        || !cpu::default_entry_stack_selected() { return false; }
    serial::line("TASK_RESUME_RECLAIM_OK");
    true
}

// CPU-bound Ring-3 worker: no syscall, no voluntary yield, only timer IRQ
// can return execution to the scheduler. Payload continuously verifies its
// PID-derived GPR/SIMD/x87 values and increments its own private stack word.
const TIMER_PAYLOAD: &[u8] = include_bytes!("timer_payload.bin");
pub fn task_timer_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let mut table = TaskTable::new();
    if table.spawn_timed(frames) != Some(1000) || table.spawn_timed(frames) != Some(1001)
        || frames.remaining() != before - 12 { return false; }
    let (a,b) = (table.slots[0].as_ref().unwrap(), table.slots[1].as_ref().unwrap());
    if a.process.space.root == b.process.space.root
        || a.process.space.pages.iter().any(|p| b.process.space.pages.contains(p)) { return false; }
    for i in 0..8 {
        if table.dispatch_inner(true) != Some((1000 + i % 2, "PREEMPTED"))
            || !cpu::default_entry_stack_selected() { return false; }
    }
    serial::line("TASK_TIMER_PREEMPT_OK");
    if table.slots.iter().flatten().any(|t| t.progress_slices < 2 || unsafe { t.process.data() } == 0) { return false; }
    serial::line("TASK_TIMER_PROGRESS_OK");
    if !table.cancel(1000) || !table.cancel(1001) || table.auto_slice()
        || table.reap(frames) != 2 || frames.remaining() != before
        || table.list().count() != 0 || unsafe { paging::current_cr3() } != table.kernel_root
        || !cpu::default_entry_stack_selected() { return false; }
    serial::line("TASK_TIMER_RECLAIM_OK");
    true
}

// Real user traps and TSC deadlines; idle timer, not a spin loop, when no task is ready.
pub fn task_block_self_test(frames: &mut crate::allocator::Frames) -> bool {
    let before = frames.remaining();
    let mut table = TaskTable::new();
    if table.spawn_blocking(frames, 0) != Some(1000) { return false; }
    // A very early timer IRQ may occur before the syscall. Bound retries.
    for _ in 0..8 { if table.dispatch() == Some((1000,"BLOCKED")) { break; } }
    let Some(Block::Until(deadline)) = table.slots[0].as_ref().unwrap().blocked else { return false; };
    if frames.remaining() != before - 6 || table.reap(frames) != 0 { return false; }
    // No dispatch while the only task is sleeping, unless its deadline has elapsed.
    if unsafe { crate::timer::tsc() } < deadline && table.auto_slice()
        && unsafe { crate::timer::tsc() } < deadline { return false; }
    if table.spawn_timed(frames) != Some(1001)
        || table.spawn_blocking(frames, 1001) != Some(1002) { return false; }
    for _ in 0..12 {
        table.auto_slice();
        if table.slots[2].as_ref().unwrap().process.state == ProcessState::Blocked { break; }
    }
    let a = table.slots[0].as_ref().unwrap();
    let b = table.slots[1].as_ref().unwrap();
    let w = table.slots[2].as_ref().unwrap();
    if unsafe { crate::timer::tsc() } < deadline && a.process.state != ProcessState::Blocked { return false; }
    if w.blocked != Some(Block::WaitPid(1001)) || unsafe { b.process.data() } == 0 { return false; }
    serial::line("TASK_BLOCK_PROGRESS_OK");
    if !table.cancel(1001) || table.reap(frames) != 1 { return false; }
    let mut idle = crate::timer::Idle::new();
    let end = unsafe { crate::timer::tsc().saturating_add(crate::timer::calibrated_tsc_rate() * 2) };
    while table.slots.iter().flatten().any(|t| !finished(t.process.state)) {
        if unsafe { crate::timer::tsc() } >= end { return false; }
        if !table.auto_slice() { idle.wait(); }
    }
    if unsafe { crate::timer::tsc() } < deadline || table.slots.iter().flatten().any(|t| t.process.state != ProcessState::Exited || unsafe { t.process.data() } != 0) { return false; }
    serial::line("TASK_BLOCK_WAKE_OK");
    if table.reap(frames) != 2 || frames.remaining() != before || table.spawn_blocking(frames, 0) != Some(1003) { return false; }
    for _ in 0..8 { if table.dispatch() == Some((1003,"BLOCKED")) { break; } }
    if table.slots[0].as_ref().unwrap().process.state != ProcessState::Blocked || !table.cancel(1003)
        || table.reap(frames) != 1 || table.auto_slice() || frames.remaining() != before { return false; }
    // A missing older PID is rejected instead of leaving an un-wakeable task.
    if table.spawn_blocking(frames, 999) != Some(1004) { return false; }
    for _ in 0..8 { if table.dispatch() == Some((1004,"EXITED")) { break; } }
    let t = table.slots[0].as_ref().unwrap();
    if t.process.state != ProcessState::Exited || unsafe { t.process.data() } != -3i64 as u64
        || table.reap(frames) != 1 || frames.remaining() != before { return false; }
    serial::line("TASK_BLOCK_RECLAIM_OK");
    true
}

// Actual separately linked ELF files, read through the VFS into the runtime table.
pub fn task_elf_self_test(frames: &mut crate::allocator::Frames, disk: &[u8]) -> bool {
    let before = frames.remaining();
    let mut table = TaskTable::new();
    let mut raw = [0u8; 8192];
    if table.spawn_elf(frames, b"not ELF").is_some() || frames.remaining() != before { return false; }
    let Ok(n) = crate::vfs::read_boot_app("/apps/a.elf", &mut raw) else { return false; };
    if table.spawn_elf(frames, &raw[..n]) != Some(1000) { return false; }
    let Ok(n) = crate::vfs::read_boot_app("/apps/b.elf", &mut raw) else { return false; };
    if table.spawn_elf(frames, &raw[..n]) != Some(1001) || frames.remaining() != before - 12 { return false; }
    let a = &table.slots[0].as_ref().unwrap().process;
    let b = &table.slots[1].as_ref().unwrap().process;
    if a.space.root == b.space.root || a.space.pages.iter().any(|p| b.space.pages.contains(p))
        || unsafe { a.data() } != 0 || unsafe { b.data() } != 0 { return false; }
    for _ in 0..8 {
        table.auto_slice();
        if table.slots[1].as_ref().unwrap().process.state == ProcessState::Blocked { break; }
    }
    let Some(Block::Until(deadline)) = table.slots[1].as_ref().unwrap().blocked else { return false; };
    let initial = unsafe { table.slots[0].as_ref().unwrap().process.data() };
    let mut progressed_while_blocked = false;
    let mut b_after_first = None;
    let mut b_resumed = false;
    let end = unsafe { crate::timer::tsc().saturating_add(crate::timer::calibrated_tsc_rate() * 3) };
    loop {
        if unsafe { crate::timer::tsc() } >= end { return false; }
        table.auto_slice();
        let a = table.slots[0].as_ref().unwrap(); let b = table.slots[1].as_ref().unwrap();
        if b.process.state == ProcessState::Blocked && unsafe { crate::timer::tsc() } < deadline
            && unsafe { a.process.data() } > initial { progressed_while_blocked = true; }
        if b.progress_slices >= 1 {
            let counter = unsafe { b.process.data() };
            if let Some(first) = b_after_first {
                if b.progress_slices >= 2 && counter > first { b_resumed = true; }
            } else { b_after_first = Some(counter); }
        }
        if a.progress_slices >= 2 && b.progress_slices >= 2 && b_resumed { break; }
        if finished(a.process.state) || finished(b.process.state) { return false; }
    }
    let a = table.slots[0].as_ref().unwrap(); let b = table.slots[1].as_ref().unwrap();
    if !progressed_while_blocked || unsafe { a.process.data() } == 0 || unsafe { b.process.data() } == 0
        || unsafe { crate::timer::tsc() } < deadline { return false; }
    serial::line("TASK_ELF_VFS_PREEMPT_OK");
    serial::line("TASK_ELF_VFS_BLOCK_OK");
    if !table.cancel(1000) || !table.cancel(1001) || table.reap(frames) != 2 || frames.remaining() != before { return false; }
    // The old disk fixture intentionally requires PID 47 and exits 1 with any other PID.
    if table.spawn_elf(frames, disk) != Some(1002) { return false; }
    for _ in 0..8 { if table.dispatch() == Some((1002, "EXITED")) { break; } }
    if table.slots[0].as_ref().unwrap().exit_status != Some(1) || table.reap(frames) != 1 || frames.remaining() != before { return false; }
    // Valid ELF with its entry redirected to the existing UD2 prefix.
    if disk.len() > raw.len() { return false; }
    raw[..disk.len()].copy_from_slice(disk);
    raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
    if table.spawn_elf(frames, &raw[..disk.len()]) != Some(1003) { return false; }
    for _ in 0..8 { if table.dispatch() == Some((1003, "FAULTED")) { break; } }
    if table.slots[0].as_ref().unwrap().process.state != ProcessState::Faulted || table.reap(frames) != 1
        || frames.remaining() != before || table.list().count() != 0 { return false; }
    // Three-segment ELF follows the same scheduler path and must free extra pages.
    if table.spawn_elf(frames, crate::elf::MULTI) != Some(1004) || frames.remaining() != before - 10 { return false; }
    for _ in 0..8 { if table.dispatch() == Some((1004, "EXITED")) { break; } }
    if table.slots[0].as_ref().unwrap().exit_status != Some(1) || table.reap(frames) != 1 || frames.remaining() != before { return false; }
    serial::line("TASK_ELF_VFS_RECLAIM_OK"); true
}

// P1 gate: real scheduled ELF fault containment, syscall validation, and
// recovery by running a subsequent independent ELF. No normal-boot workload.
pub fn task_qualification_self_test(frames: &mut crate::allocator::Frames, disk: &[u8]) -> bool {
    let before = frames.remaining();
    let Some(allocated) = frames.audit_allocated() else { return false; };
    if !unsafe { cpu::user_abi_bounded() } { return false; }
    let mut table = TaskTable::new();
    table.next_pid = 20000;
    // Reuse a single bounded buffer for the old fault fixtures and the
    // independently built multi-segment SDK application from boot VFS.
    let mut raw = [0u8; 24576];
    if disk.len() > 8192 || disk.len() < 4096 + 16 { return false; }
    // Existing fixture layout is verified by the narrow ELF parser. Replace
    // only its first instructions and entry; keep the RX segment metadata.
    let probes: [(u64, &[u8]); 8] = [
        (0, DE_PAYLOAD), (6, UD_PAYLOAD), (13, GP_PAYLOAD), (14, PF_PAYLOAD),
        (3, &[0xcc, 0x0f, 0x0b]), // INT3 trap
        (1, &[0x9c, 0x48, 0x81, 0x0c, 0x24, 0x00, 0x01, 0x00, 0x00, 0x9d, 0x90, 0xcc]), // TF, NOP
        (6, &[0xc5, 0xf8, 0x77, 0xcc]), // AVX disabled: VZEROUPPER
        (6, &[0x0f, 0x05, 0xcc]), // SYSCALL disabled
    ];
    for (vector, payload) in probes {
        raw[..disk.len()].copy_from_slice(disk);
        raw[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
        raw[4096..4096 + payload.len()].copy_from_slice(payload);
        let Some(pid) = table.spawn_elf(frames, &raw[..disk.len()]) else { return false; };
        let mut faulted = false;
        for _ in 0..8 {
            if table.dispatch() == Some((pid, "FAULTED")) { faulted = true; break; }
        }
        if !faulted || unsafe { read_volatile(addr_of!(PROCESS_FAULT))[0] } != vector
            || table.reap(frames) != 1 || frames.remaining() != before || table.list().count() != 0
            || !cpu::default_entry_stack_selected() || unsafe { paging::current_cr3() } != table.kernel_root { return false; }
    }
    serial::line("TASK_QUAL_FAULT_CONTAINMENT_OK");
    // This independently linked program verifies negative syscall return values
    // and exits 77 only if all checks pass. No serial output from the payload.
    let Some(pid) = table.spawn_elf(frames, include_bytes!("../apps/abi_probe.elf")) else { return false; };
    for _ in 0..8 { if table.dispatch() == Some((pid, "EXITED")) { break; } }
    if table.slots[0].as_ref().unwrap().exit_status != Some(77) { return false; }
    serial::line("TASK_QUAL_SYSCALL_BOUNDS_OK");
    if table.reap(frames) != 1 || frames.remaining() != before || table.list().count() != 0
        || frames.audit_allocated() != Some(allocated) || !cpu::default_entry_stack_selected()
        || unsafe { paging::current_cr3() } != table.kernel_root { return false; }
    // Same VFS and ELF admission as the interactive EXEC command. Exercise
    // the SDK through a real scheduled task, not only the direct boot probe.
    let Ok(n)=crate::vfs::read_boot_app("/apps/native.elf",&mut raw) else {return false;};
    if &raw[..n]!=crate::elf::NATIVE {return false;}
    let Some(pid)=table.spawn_elf(frames,&raw[..n]) else {return false;};
    if pid!=20009 || frames.remaining()!=before-9 {return false;}
    for _ in 0..8 { if table.dispatch()==Some((pid,"EXITED")) {break;} }
    let Some(task)=table.slots[0].as_ref() else {return false;};
    if task.process.state!=ProcessState::Exited || task.exit_status!=Some(pid)
        || task.process.space.extra[..3].contains(&0) {return false;}
    if unsafe {read_volatile(task.process.space.extra[1] as *const u64)}!=0x1234+1496
        || unsafe {read_volatile(task.process.space.extra[2] as *const u64)}!=1496 {return false;}
    if table.reap(frames)!=1 || frames.remaining()!=before || table.list().count()!=0
        || frames.audit_allocated()!=Some(allocated) || !cpu::default_entry_stack_selected()
        || unsafe {paging::current_cr3()}!=table.kernel_root {return false;}
    serial::line("ZEROOS_P4_SDK_VFS_EXEC_OK");
    // Run three independently assembled CPL3 tasks. The same admission
    // path is exposed by EXECI; the third task has ordinary EXEC rights.
    table.next_pid=21000;
    let Ok(n)=crate::vfs::read_boot_app("/apps/ipc-sender.elf",&mut raw) else{return false;};
    if table.spawn_ipc_elf(frames,&raw[..n])!=Some(21000){return false;}
    let Ok(n)=crate::vfs::read_boot_app("/apps/ipc-receiver.elf",&mut raw) else{return false;};
    if table.spawn_ipc_elf(frames,&raw[..n])!=Some(21001)
        || table.spawn_runtime_elf(frames,&raw[..n])!=Some(21002)
        || frames.remaining()!=before-18{return false;}
    for _ in 0..512{
        if table.slots.iter().flatten().all(|t|finished(t.process.state)){break;}
        if table.dispatch().is_none(){return false;}
    }
    if table.slots.iter().flatten().count()!=3 || table.slots.iter().flatten().any(|t|
        t.process.state!=ProcessState::Exited || t.exit_status!=Some(77) || t.owner.is_some()){return false;}
    if !table.slots[0].as_ref().unwrap().mailbox.as_ref().is_some_and(|q|q.slots.iter().all(Option::is_none))
        || !table.slots[1].as_ref().unwrap().mailbox.as_ref().is_some_and(|q|
            q.slots[0].is_some_and(|m|m.sender==21001 && m.value==0x1234) && q.slots[1].is_none())
        || table.slots[2].as_ref().unwrap().mailbox.is_some(){return false;}
    if table.reap(frames)!=3 || frames.remaining()!=before || table.list().count()!=0
        || frames.audit_allocated()!=Some(allocated){return false;}
    // Fresh lifetime, monotonic PID, empty queue. Cancellation discards
    // queued messages without touching any other task's mailbox.
    if table.spawn_ipc_elf(frames,&raw[..n])!=Some(21003){return false;}
    let Some(t)=table.slots[0].as_mut() else{return false;};
    if !t.mailbox.as_mut().is_some_and(|q|q.slots.iter().all(Option::is_none) &&
        q.push(Message{sender:21003,value:1})){return false;}
    if !table.cancel(21003) || table.slots[0].as_ref().unwrap().mailbox.is_some()
        || table.reap(frames)!=1 || frames.remaining()!=before || table.list().count()!=0
        || frames.audit_allocated()!=Some(allocated) || !cpu::default_entry_stack_selected()
        || unsafe{paging::current_cr3()}!=table.kernel_root{return false;}
    serial::line("ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK");
    if !table.stdio_self_test(frames,&mut raw){return false;}
    if !table.principal_self_test(frames){return false;}
    if !table.gui_self_test(frames){return false;}
    serial::line("TASK_QUAL_RECLAIM_OK"); true
}

// Diagnostic-only stress: 250 batches of four live ELF processes. Exercise real
// runtime dispatch, normal exit, #UD containment, timed execution and cancellation.
// High PIDs keep the boot stress trace distinct from terminal runtime probes.
pub fn task_lifecycle_self_test(frames: &mut crate::allocator::Frames, disk: &[u8]) -> bool {
    let before = frames.remaining();
    let Some(allocated) = frames.audit_allocated() else { return false; };
    let mut table = TaskTable::new();
    table.next_pid = 10000;
    let mut fault = [0u8; 8192];
    let mut worker = [0u8; 8192];
    if disk.len() < 32 || disk.len() > fault.len() { return false; }
    fault[..disk.len()].copy_from_slice(disk);
    fault[24..32].copy_from_slice(&crate::elf::BASE.to_le_bytes());
    let Ok(n) = crate::vfs::read_boot_app("/apps/a.elf", &mut worker) else { return false; };
    let mut cycles = 0u64;
    let mut exits = 0u64;
    let mut faults = 0u64;
    let mut cancels = 0u64;
    for batch in 0..250u64 {
        let first = 10000 + batch * 4;
        if table.spawn_elf(frames, disk) != Some(first)
            || table.spawn_elf(frames, crate::elf::MULTI) != Some(first + 1)
            || table.spawn_elf(frames, &fault[..disk.len()]) != Some(first + 2)
            || table.spawn_elf(frames, &worker[..n]) != Some(first + 3)
            || frames.remaining() != before - 28 || table.list().count() != 4
            || table.spawn_elf(frames, disk).is_some() || table.reap(frames) != 0 { return false; }
        // Every private page must be disjoint from all other resident processes.
        for i in 0..4 {
            let a = &table.slots[i].as_ref().unwrap().process.space;
            for j in i+1..4 {
                let b = &table.slots[j].as_ref().unwrap().process.space;
                if a.root == b.root || a.pages.iter().chain(a.extra.iter()).filter(|&&p| p != 0)
                    .any(|p| b.pages.contains(p) || b.extra.contains(p)) { return false; }
            }
        }
        // Bound retries even if an early interrupt precedes a short ELF's exit.
        for _ in 0..32 {
            let Some((pid, state)) = table.dispatch() else { break; };
            match (pid - first, state) {
                (0 | 1, "EXITED") => {
                    if table.slots[(pid-first) as usize].as_ref().unwrap().exit_status != Some(1) { return false; }
                    exits += 1;
                },
                (2, "FAULTED") => {
                    if unsafe { read_volatile(addr_of!(PROCESS_FAULT))[0] } != 6 { return false; }
                    faults += 1;
                },
                (3, "PREEMPTED") => {
                    if unsafe { table.slots[3].as_ref().unwrap().process.data() } != 0 {
                        if !table.cancel(pid) { return false; }
                        cancels += 1;
                    }
                },
                (0..=2, "PREEMPTED") => {},
                _ => return false,
            }
            if table.slots.iter().flatten().all(|t| finished(t.process.state)) { break; }
        }
        for (i, state) in [ProcessState::Exited, ProcessState::Exited, ProcessState::Faulted, ProcessState::Cancelled].into_iter().enumerate() {
            if table.slots[i].as_ref().unwrap().process.state != state { return false; }
        }
        if table.reap(frames) != 4 || frames.remaining() != before || table.list().count() != 0
            || table.dispatch().is_some() || table.next_pid != first + 4
            || unsafe { paging::current_cr3() } != table.kernel_root || !cpu::default_entry_stack_selected() { return false; }
        cycles += 4;
    }
    if (cycles, exits, faults, cancels) != (1000, 500, 250, 250)
        || frames.audit_allocated() != Some(allocated) { return false; }
    serial::write("TASK LIFECYCLE CYCLES: "); serial::number(cycles); serial::line("");
    serial::write("TASK LIFECYCLE RESULTS: EXIT "); serial::number(exits);
    serial::write(" FAULT "); serial::number(faults); serial::write(" CANCEL "); serial::number(cancels); serial::line("");
    serial::line("TASK_LIFECYCLE_RECLAIM_OK");
    true
}

// First independently linked static ELF, still a trusted BSP-only application.
pub unsafe fn elf_self_test(frames: &mut crate::allocator::Frames) -> bool {
    use crate::elf;
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    if !elf::rejection_self_test() || frames.remaining() != before { return false; }
    serial::line("ELF_REJECTION_SELF_TEST_OK");
    let Some(image) = elf::parse(elf::HELLO) else { return false; };
    if image.entry != elf::BASE + 16 || image.mem_size <= image.bytes.len() { return false; }
    serial::line("ELF_HEADER_SELF_TEST_OK");
    let Some(space) = paging::process_space_at(frames, image.bytes, Some((elf::BASE >> 39) as usize)) else { return false; };
    let mut process = Process::guest(42, image.entry, space);
    if frames.remaining() != before - 6 || process.space.code != elf::BASE { return false; }
    for (i, &b) in image.bytes.iter().enumerate() {
        if read_volatile((process.space.code_phys + i as u64) as *const u8) != b { return false; }
    }
    for i in image.bytes.len()..image.mem_size {
        if read_volatile((process.space.code_phys + i as u64) as *const u8) != 0 { return false; }
    }
    serial::line("ELF_SEGMENT_SELF_TEST_OK");
    if !process.execute() || process.state != ProcessState::Exited { return false; }
    let frame = read_volatile(addr_of!(RETURN_FRAME));
    if frame[0] != 42 || frame[1] != elf::EXIT_RETURN || frame[2] != 0x33
        || frame[3] != process.space.stack_top || frame[4] != 0x2b
        || !cpu::on_ring0_entry_stack(frame[5]) || process.data() != 42
        || read_volatile(addr_of!(CALLS)) != [1, 0, 1, 0, 0] { return false; }
    serial::line("ELF_ENTRY_SELF_TEST_OK");
    serial::line("ELF_EXECUTION_SELF_TEST_OK");
    if !process.destroy(frames) || frames.remaining() != before || paging::current_cr3() != kernel { return false; }
    serial::line("ELF_RECLAIM_SELF_TEST_OK");
    true
}

// Run three independent instances of the same linked ELF. Verify file bytes,
// zero-filled pages, writes from Ring 3, hardware permissions and reclamation.
pub unsafe fn elf_multi_self_test(frames: &mut crate::allocator::Frames) -> bool {
    use crate::elf;
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    if !elf::multi_rejection_self_test() || frames.remaining() != before { return false; }
    serial::line("ELF_MULTI_REJECTION_SELF_TEST_OK");
    let Some(image) = elf::parse_multi(elf::MULTI) else { return false; };
    if image.entry != elf::BASE+16 || image.segments[2].mem_size != 0x2008 { return false; }
    for pid in [43u64,44,45] {
        let Some(space) = paging::multi_space(frames,&image) else { return false; };
        let mut p = Process::guest(pid, image.entry, space);
        if frames.remaining() != before-10 || p.space.extra[..4].contains(&0)
            || p.space.extra[4..].iter().any(|&v|v!=0) { return false; }
        // Validate every byte, including page padding in the memory-only portion.
        for (i,&pa) in p.space.extra[..4].iter().enumerate() {
            let (seg,off) = if i==0 { (&image.segments[1],0) } else { (&image.segments[2],(i-1)*4096) };
            for j in 0..4096 {
                let expected = seg.bytes.get(off+j).copied().unwrap_or(0);
                if read_volatile((pa+j as u64) as *const u8) != expected { return false; }
            }
        }
        if pid==43 { serial::line("ELF_MULTI_MAP_SELF_TEST_OK"); serial::line("ELF_MULTI_BSS_SELF_TEST_OK"); }
        if pid==45 && !p.space.nx {
            // No executable-data test can pass without hardware NX. Keep this release strict.
            return false;
        }
        if !p.execute() { return false; }
        if pid==43 {
            let f=read_volatile(addr_of!(RETURN_FRAME));
            if p.state!=ProcessState::Exited || f[0]!=43 || f[1]!=elf::MULTI_EXIT
                || f[2]!=0x33 || f[3]!=p.space.stack_top || f[4]!=0x2b || !cpu::on_ring0_entry_stack(f[5])
                || read_volatile(addr_of!(CALLS)) != [1,0,1,0,0] { return false; }
            for (i,v) in [0x11223344u64,0x55667788,0x13572468].into_iter().enumerate() {
                if read_volatile(p.space.extra[i+1] as *const u64)!=v { return false; }
            }
            serial::line("ELF_MULTI_DATA_SELF_TEST_OK");
        } else {
            let f=read_volatile(addr_of!(PROCESS_FAULT));
            let (error,rip,cr2)=if pid==44 {(7,elf::MULTI_RO_FAULT,elf::BASE+0x10000)} else {(21,elf::MULTI_NX_TARGET,elf::MULTI_NX_TARGET)};
            if p.state!=ProcessState::Faulted || f[0]!=14 || f[1]!=error || f[2]!=rip || f[3]!=0x33
                || f[4]!=p.space.stack_top || f[5]!=0x2b || !cpu::on_ring0_entry_stack(f[6].wrapping_add(16))
                || f[7]!=cr2 || read_volatile(addr_of!(CALLS)) != [1,0,0,0,0] { return false; }
            serial::line(if pid==44 {"ELF_MULTI_RO_SELF_TEST_OK"} else {"ELF_MULTI_NX_SELF_TEST_OK"});
        }
        if !p.destroy(frames) || frames.remaining()!=before || paging::current_cr3()!=kernel { return false; }
    }
    serial::line("ELF_MULTI_RECLAIM_SELF_TEST_OK");
    true
}

// Independently compiled native Rust ELF, using the existing bounded loader/ABI.
pub unsafe fn elf_native_self_test(frames: &mut crate::allocator::Frames) -> bool {
    use crate::elf;
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    let Some(image) = elf::parse_multi(elf::NATIVE) else {
        serial::line("NATIVE DETAIL: ELF parser rejected image");
        serial::write("NATIVE OSABI: "); serial::number(elf::NATIVE.get(7).copied().unwrap_or(255) as u64); serial::line("");
        return false;
    };
    serial::write("NATIVE ENTRY: "); serial::number(image.entry); serial::line("");
    for seg in &image.segments {
        serial::write("NATIVE SEGMENT VA: "); serial::number(seg.va);
        serial::write(" FILE: "); serial::number(seg.bytes.len() as u64);
        serial::write(" MEM: "); serial::number(seg.mem_size as u64); serial::line("");
    }
    if image.entry != elf::BASE || image.segments[1].va != elf::BASE + 0x10000
        || image.segments[2].va != elf::BASE + 0x11000
        || image.segments[2].mem_size < 0x1008 || image.segments[2].mem_size > 0x2000 { serial::line("NATIVE DETAIL: unexpected segment layout"); return false; }
    let Some(space) = paging::multi_space(frames, &image) else { serial::line("NATIVE DETAIL: mapping failed"); return false; };
    let mut p = Process::guest(46, image.entry, space);
    if frames.remaining() != before - 9 || p.space.extra[..3].contains(&0)
        || p.space.extra[3..].iter().any(|&v| v != 0) || !p.space.nx { serial::line("NATIVE DETAIL: page count or NX mismatch"); return false; }
    if read_volatile(p.space.extra[1] as *const u64) != 0x1234
        || read_volatile(p.space.extra[2] as *const u64) != 0 { serial::line("NATIVE DETAIL: initial DATA/BSS mismatch"); return false; }
    serial::line("ELF_NATIVE_MAP_SELF_TEST_OK");
    if !p.execute() || p.state != ProcessState::Exited {
        serial::line("NATIVE DETAIL: process did not exit normally");
        let fault = read_volatile(addr_of!(PROCESS_FAULT));
        serial::write("NATIVE FAULT VECTOR: "); serial::number(fault[0]); serial::line("");
        serial::write("NATIVE FAULT RIP: "); serial::number(fault[2]); serial::line("");
        return false;
    }
    let f = read_volatile(addr_of!(RETURN_FRAME));
    if f[0] != 46 || f[1] < elf::BASE || f[1] >= elf::BASE + image.segments[0].bytes.len() as u64
        || f[2] != 0x33 || f[3] != p.space.stack_top || f[4] != 0x2b
        || !cpu::on_ring0_entry_stack(f[5]) || read_volatile(addr_of!(CALLS)) != [1,1,1,0,0] { serial::write("NATIVE DETAIL: exit/context mismatch, status: "); serial::number(f[0]); serial::line(""); return false; }
    serial::line("ELF_NATIVE_EXECUTION_SELF_TEST_OK");
    if read_volatile(p.space.extra[1] as *const u64) != 0x1234 + 1496
        || read_volatile(p.space.extra[2] as *const u64) != 1496 { serial::line("NATIVE DETAIL: final DATA/BSS mismatch"); return false; }
    serial::line("ELF_NATIVE_DATA_SELF_TEST_OK");
    if !p.destroy(frames) || frames.remaining() != before || paging::current_cr3() != kernel { serial::line("NATIVE DETAIL: reclamation mismatch"); return false; }
    serial::line("ELF_NATIVE_RECLAIM_SELF_TEST_OK");
    true
}

// Execute bytes read from the separate FAT volume, after NVMe is stopped.
pub unsafe fn disk_app_self_test(frames: &mut crate::allocator::Frames, raw: &[u8]) -> bool {
    use crate::elf;
    let before = frames.remaining();
    let kernel = paging::current_cr3();
    let Some(image) = elf::parse(raw) else { return false; };
    if image.entry != elf::BASE + 16 || image.mem_size <= image.bytes.len() { return false; }
    serial::line("DISK_APP_ELF_SELF_TEST_OK");
    let Some(space) = paging::process_space_at(frames, image.bytes, Some((elf::BASE >> 39) as usize)) else { return false; };
    let mut p = Process::guest(47, image.entry, space);
    if frames.remaining() != before - 6 || p.space.code != elf::BASE { return false; }
    for (i,&b) in image.bytes.iter().enumerate() {
        if read_volatile((p.space.code_phys+i as u64) as *const u8) != b { return false; }
    }
    if !p.execute() || p.state != ProcessState::Exited { return false; }
    let f = read_volatile(addr_of!(RETURN_FRAME));
    if f[0] != 73 || f[1] < elf::BASE || f[1] >= elf::BASE + image.bytes.len() as u64
        || f[2] != 0x33 || f[3] != p.space.stack_top || f[4] != 0x2b
        || !cpu::on_ring0_entry_stack(f[5]) || read_volatile(addr_of!(CALLS)) != [1,0,1,0,0] { return false; }
    serial::line("DISK_APP_EXECUTION_SELF_TEST_OK");
    if !p.destroy(frames) || frames.remaining() != before || paging::current_cr3() != kernel { return false; }
    serial::line("DISK_APP_RECLAIM_SELF_TEST_OK");
    true
}

// Only the separately linked trusted demo can receive the drawing capability.
pub unsafe fn graphics_demo(frames:&mut crate::allocator::Frames)->Option<crate::graphics::Batch> {
    let before=frames.remaining();let kernel=paging::current_cr3();
    let image=crate::elf::parse(include_bytes!("../apps/graphics.elf"))?;
    let space=paging::process_space_at(frames,image.bytes,Some((crate::elf::BASE>>39) as usize))?;
    let mut p=Process::guest(48, image.entry, space);
    write_volatile(addr_of_mut!(GFX_BATCH),Some(crate::graphics::Batch::new()));
    let executed=p.execute();
    let batch=read_volatile(addr_of!(GFX_BATCH));
    write_volatile(addr_of_mut!(GFX_BATCH),None);
    let f=read_volatile(addr_of!(RETURN_FRAME));
    let valid=executed&&p.state==ProcessState::Exited&&f[0]==74&&f[1]>=crate::elf::BASE
        &&f[1]<crate::elf::BASE+image.bytes.len() as u64&&f[2]==0x33&&f[3]==p.space.stack_top&&f[4]==0x2b
        &&cpu::on_ring0_entry_stack(f[5])&&read_volatile(addr_of!(CALLS))==[1,0,0,0,0];
    if !p.destroy(frames)||frames.remaining()!=before||paging::current_cr3()!=kernel{return None;}
    if !valid{return None;}
    let batch=batch?;if !batch.demo_verified(){return None;}
    serial::line("GFX_RING3_EXECUTION_OK");serial::line("GFX_REQUEST_REJECTION_OK");serial::line("GFX_PROCESS_RECLAIM_OK");
    Some(batch)
}

// B uses the actual TaskTable entry and its existing ownership/reap contract.
// Diagnostic PID 42 is reserved for the immutable HELLO fixture, whose ABI
// explicitly checks that PID. The normal terminal's PID sequence is restored.
pub(crate) struct ApElfProbe { lease: ExecutionLease, since: u64, rate: u64 }
impl TaskTable {
    pub(crate) fn start_ap_elf(&mut self, frames:&mut crate::allocator::Frames) -> Option<ApElfProbe> {
        self.guard();
        if self.slots.iter().any(Option::is_some) || self.next_pid!=1000 { return None; }
        let apic=crate::smp::elf_target()?;
        let rate=unsafe { crate::timer::calibrated_tsc_rate() };
        if rate==0 { return None; }
        let generation=self.next_execution;
        let next=generation.checked_add(1)?;
        let before=frames.remaining();
        let saved_pid=self.next_pid;
        self.next_pid=42;
        let spawned=self.spawn_elf(frames,crate::elf::HELLO);
        self.next_pid=saved_pid;
        let pid=spawned?;
        if pid!=42 || before.checked_sub(6)!=Some(frames.remaining()) { crate::halt(); }
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
        if t.owner.is_some() || !t.elf_task || t.process.state!=ProcessState::Ready
            || t.process.space.extra.iter().any(|&p|p!=0) || !t.process.space.nx
            || t.process.space.code!=crate::elf::BASE || generation==0 { crate::halt(); }
        if !t.pin_to(apic) || !t.permits_cpu(apic) { crate::halt(); }
        let lease=ExecutionLease { apic_id:apic, generation, pid, root:t.process.space.root };
        // BSP owns the lease, but must never read another CPU's live context slot.
        t.owner=Some(lease);
        t.process.state=ProcessState::Running;
        self.next_execution=next;
        let job=crate::ap_ring3::ElfJob { key:crate::ap_ring3::ElfKey { apic, pid, generation, root:lease.root },
            entry:t.process.entry, stack:t.process.space.stack_top, code_phys:t.process.space.code_phys, stack_phys:t.process.space.stack_phys, pair:false, runtime:false, resume:None, extended:None };
        serial::line("");
        serial::line("TASKTABLE_B_BEGIN");
        if !crate::smp::post_elf(job) {
            // False is strictly pre-publication. Published IPI failure halts in post_elf.
            t.owner=None;
            t.process.state=ProcessState::Cancelled;
            if self.reap(frames)!=1 || frames.remaining()!=before { crate::halt(); }
            return None;
        }
        Some(ApElfProbe { lease, since:unsafe { crate::timer::tsc() }, rate })
    }
    pub(crate) fn poll_ap_elf(&mut self, frames:&mut crate::allocator::Frames, probe:&ApElfProbe) -> Result<bool,()> {
        self.guard();
        if (unsafe { crate::timer::tsc() }).wrapping_sub(probe.since)>=probe.rate.saturating_mul(2) { return Err(()); }
        let Some(ack)=crate::ap_ring3::elf_ack()? else { return Ok(false); };
        let lease=probe.lease;
        let key=crate::ap_ring3::ElfKey { apic:lease.apic_id, pid:lease.pid, generation:lease.generation, root:lease.root };
        if ack.pair || ack.key!=key || ack.resumed || ack.status!=lease.pid || ack.progress!=lease.pid || ack.index!=1 || lease.apic_id==self.controller_apic { return Err(()); }
        // One diagnostic task before terminal input. Match the exact retained owner.
        if self.slots.iter().flatten().count()!=1 { return Err(()); }
        let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==lease.pid).ok_or(())?;
        if t.owner!=Some(lease) || t.process.space.root!=lease.root || t.process.state!=ProcessState::Running
            || !t.elf_task || !t.permits_cpu(lease.apic_id) || !crate::ap_ring3::consume_elf_ack(key) { return Err(()); }
        t.exit_status=Some(ack.status);
        t.process.state=ProcessState::Exited;
        t.owner=None;
        serial::line("");
        for byte in ack.output { serial::write_byte(byte); }
        serial::write("TASKTABLE_B_APIC: "); serial::number(ack.key.apic as u64); serial::line("");
        serial::write("TASKTABLE_B_BSP_APIC: "); serial::number(self.controller_apic as u64); serial::line("");
        serial::write("TASKTABLE_B_PID: "); serial::number(ack.key.pid); serial::line("");
        serial::write("TASKTABLE_B_GENERATION: "); serial::number(ack.key.generation); serial::line("");
        serial::write("TASKTABLE_B_ROOT: "); serial::number(ack.key.root); serial::line("");
        serial::write("TASKTABLE_B_PROGRESS: "); serial::number(ack.progress); serial::line("");
        serial::write("TASKTABLE_B_EXIT: "); serial::number(ack.status); serial::line("");
        serial::line("TASKTABLE_B_ACK_OK");
        let before=frames.remaining();
        if self.reap(frames)!=1 || before.checked_add(6)!=Some(frames.remaining()) { return Err(()); }
        serial::line("TASKTABLE_B_RECLAIM_OK");
        serial::line("TASKTABLE_B_END");
        Ok(true)
    }
}


// P2-RUNTIME-7b-2: least-loaded AP admission, independent round-robin
// leases and idle-lane stealing of acknowledged contexts. BSP owns pages.
impl TaskTable {
    // Serial-only report; quantiles are nearest-rank over the last 64
    // successful timed dispatches on each CPU, not hardware-entry latency.
    pub(crate) fn report_stress(&self,free:u64,keys:u64,mouse:u64) {
        self.guard();
        serial::line("");
        serial::write("ZEROOS_P2_STRESS TSC=");serial::number(unsafe {crate::timer::tsc()});
        serial::write(" RATE=");serial::number(unsafe {crate::timer::calibrated_tsc_rate()});
        serial::write(" FREE=");serial::number(free);
        serial::write(" KEYS=");serial::number(keys);
        serial::write(" MOUSE=");serial::number(mouse);
        serial::write(" TASKS=");serial::number(self.slots.iter().flatten().count() as u64);serial::line("");
        for t in self.slots.iter().flatten() {
            serial::write("ZEROOS_P2_STRESS_TASK PID=");serial::number(t.process.pid);
            serial::write(" STATE=");serial::write(t.process.state.name());
            serial::write(" APIC=");serial::number(t.affinity_apic as u64);
            serial::write(" SLICES=");serial::number(t.progress_slices);
            serial::write(" DATA=");serial::number(t.stress_progress);serial::line("");
        }
        serial::line("ZEROOS_P2_STRESS_END");
    }
    // Read only controller-owned progress counters; never inspect a live
    // AP stack. No markers during ordinary GUI runs without live tasks.
    pub(crate) fn report_io_workers(&self,phase:&str) {
        self.guard();
        serial::line("");
        for t in self.slots.iter().flatten().filter(|t|!finished(t.process.state)) {
            serial::write("ZEROOS_P3_ASYNC_WORKER PHASE=");serial::write(phase);
            serial::write(" PID=");serial::number(t.process.pid);
            serial::write(" SLICES=");serial::number(t.progress_slices);
            serial::write(" DATA=");serial::number(t.stress_progress);serial::line("");
        }
        serial::write("ZEROOS_P3_ASYNC_WORKERS_");serial::line(phase);
    }
    pub(crate) fn report_gui_workers(&self,phase:&str) {
        self.guard();
        if !self.slots.iter().flatten().any(|t|!finished(t.process.state)) {return;}
        serial::line("");
        for t in self.slots.iter().flatten().filter(|t|!finished(t.process.state)) {
            serial::write("ZEROOS_P2_GUI_WORKER PHASE=");serial::write(phase);
            serial::write(" PID=");serial::number(t.process.pid);
            serial::write(" SLICES=");serial::number(t.progress_slices);
            serial::write(" DATA=");serial::number(t.stress_progress);serial::line("");
        }
        serial::write("ZEROOS_P2_GUI_LOAD_");serial::line(phase);
    }
    pub(crate) fn report_perf(&self,bsp_idle:u64) {
        self.guard();
        let rate=unsafe {crate::timer::calibrated_tsc_rate()};
        if rate==0 {serial::line("PERF CLOCK UNAVAILABLE");return;}
        serial::line("");
        serial::write("ZEROOS_P2_PERF TSC_HZ=");serial::number(rate);serial::line("");
        for index in 0..crate::smp::MAX_CPUS {
            let (id,packed)=if index==0 {(self.controller_apic,bsp_idle)}
                else {
                    let Some(id)=crate::smp::runtime_ap_id(index) else {continue;};
                    (id,crate::smp::runtime_idle_snapshot(index))
                };
            let (n,p50,p95,p99)=self.perf[index].percentiles(rate);
            serial::write("ZEROOS_P2_PERF_CPU CPU=");serial::number(index as u64);
            serial::write(" APIC=");serial::number(id as u64);
            serial::write(" N=");serial::number(n as u64);
            serial::write(" TOTAL=");serial::number(self.perf[index].total);
            serial::write(" P50_US=");serial::number(p50);
            serial::write(" P95_US=");serial::number(p95);
            serial::write(" P99_US=");serial::number(p99);
            serial::write(" ELAPSED_US=");serial::number(packed>>10);
            serial::write(" IDLE_PERMILLE=");serial::number(packed&1023);serial::line("");
        }
        serial::line("ZEROOS_P2_PERF_END");
    }
    pub(crate) fn ap_runtime_busy(&self)->bool {
        self.ap_flight.iter().any(Option::is_some) || self.slots.iter().flatten().any(|t|t.ap_runtime && !finished(t.process.state))
    }
    // EXEC and EXECAP share the same admission policy. Only the supported
    // single-RX-segment profile may use AP execution; other ELF stays on BSP.
    // Count unfinished tasks, including in-flight and sleeping tasks.
    fn spawn_placed_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8],
        allow_ap:bool,ap_only:bool)->Option<u64> {
        self.guard();
        let mode=unsafe {crate::runtime_context::user_probe_mode()}?;
        if mode!=1 && mode!=2 {return None;}
        let single=crate::elf::parse(raw).is_some();
        if ap_only && !single {
            serial::line("AP ELF REJECT: unsupported ELF image");return None;
        }
        let load=|id:u8|self.slots.iter().flatten()
            .filter(|t|!finished(t.process.state) && t.permits_cpu(id)).count();
        let mut target=if ap_only {None} else {Some((load(self.controller_apic),0usize,self.controller_apic))};
        if allow_ap && single {
            for index in 1..crate::smp::MAX_CPUS {
                let Some(id)=crate::smp::acknowledged_ap(index) else {continue;};
                if crate::runtime_context::xstate_mode(index)!=mode {continue;}
                let candidate=(load(id),index,id);
                if target.is_none_or(|old|candidate<old) {target=Some(candidate);}
            }
        }
        let Some((_,index,apic))=target else {
            serial::line("AP ELF REJECT: no acknowledged compatible runtime AP");return None;
        };
        let pid=self.spawn_elf_mode(frames,raw,mode==2)?;
        if index!=0 {
            let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==pid)?;
            if !t.pin_to(apic) {crate::halt();}
            t.ap_runtime=true;
        }
        if !ap_only {
            serial::line("");serial::write("ZEROOS_P2_EXEC_ADMIT PID=");serial::number(pid);
            serial::write(" APIC=");serial::number(apic as u64);
            serial::write(" MODE=");serial::number(mode as u64);serial::line("");
        }
        Some(pid)
    }
    pub(crate) fn spawn_scheduled_elf(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8],allow_ap:bool)->Option<u64> {
        self.spawn_placed_elf(frames,raw,allow_ap,false)
    }
    pub(crate) fn spawn_ap_runtime(&mut self,frames:&mut crate::allocator::Frames,raw:&[u8])->Option<u64> {
        self.spawn_placed_elf(frames,raw,true,true)
    }
    pub(crate) fn request_ap_cancel(&mut self,pid:u64)->bool {
        self.guard();
        if let Some(f)=self.ap_flight.iter_mut().flatten().find(|f|f.lease.pid==pid) {f.cancel=true;true} else {false}
    }
    // Only steal from a lane with at least two live tasks into an empty,
    // acknowledged lane. Never read or move an AP-owned context. The source
    // has already restored its kernel root and consumed the exact ACK.
    // BSP-only reporting; never inspect an AP-owned context.
    fn ap_runtime_failure(code:u64,index:usize,pid:u64,generation:u64) {
        let (state,ap_code)=crate::ap_ring3::elf_diagnostics(index);
        serial::line("");
        serial::write("AP_RUNTIME_ERROR CODE=");serial::number(code);
        serial::write(" LANE=");serial::number(index as u64);
        serial::write(" PID=");serial::number(pid);
        serial::write(" GEN=");serial::number(generation);
        serial::write(" STATE=");serial::number(state as u64);
        serial::write(" AP_CODE=");serial::number(ap_code as u64);serial::line("");
        let (phase,timer_hits)=crate::ap_ring3::elf_progress(index);
        serial::write("AP_RUNTIME_PROGRESS PHASE=");serial::number(phase as u64);
        serial::write(" TIMER_HITS=");serial::number(timer_hits);serial::line("");
    }
    fn rebalance_ap_runtime(&mut self)->Result<bool,()> {
        let mut loads=[0usize;crate::smp::MAX_CPUS];
        for t in self.slots.iter().flatten().filter(|t|t.ap_runtime && !finished(t.process.state)) {
            let i=crate::smp::runtime_ap_index(t.affinity_apic).ok_or_else(|| Self::ap_runtime_failure(10,0,t.process.pid,0))?;
            loads[i]+=1;
        }
        let mut worked=false;
        for dst in 1..crate::smp::MAX_CPUS {
            if loads[dst]!=0 || self.ap_flight[dst].is_some() {continue;}
            let Some(target)=crate::smp::runtime_elf_target(dst) else {continue;};
            let mode=crate::runtime_context::xstate_mode(dst);
            let candidate=self.slots.iter().enumerate().filter_map(|(slot,t)| {
                let t=t.as_ref()?;
                if !t.ap_runtime || t.owner.is_some() || t.process.state!=ProcessState::Ready || t.ap_move.is_some() {return None;}
                let old=t.last_ap_ack?;
                let src=crate::smp::runtime_ap_index(t.affinity_apic)?;
                let c=t.context.as_ref()?;
                if loads[src]<2 || src==dst || old.apic_id!=t.affinity_apic || old.pid!=t.process.pid
                    || old.root!=t.process.space.root || !c.timed || !c.valid(&t.process)
                    || mode!=(if c.use_xsave {2} else {1}) {return None;}
                Some((slot,src,old))
            }).min_by_key(|(_,src,old)|(core::cmp::Reverse(loads[*src]),old.pid));
            let Some((slot,src,old))=candidate else {continue;};
            let t=self.slots[slot].as_mut().ok_or_else(|| Self::ap_runtime_failure(11,dst,old.pid,old.generation))?;
            if !t.pin_to(target) {return Err(Self::ap_runtime_failure(12,dst,old.pid,old.generation));}
            t.ap_move=Some(old);
            loads[src]-=1;
            loads[dst]+=1;
            worked=true;
        }
        Ok(worked)
    }
    pub(crate) fn service_ap_runtime(&mut self)->Result<bool,()> {
        self.guard();
        let mut worked=false;
        for index in 1..crate::smp::MAX_CPUS {
            let Some(f)=self.ap_flight[index] else {continue;};
            // An AP may complete on time while the BSP is servicing another
            // task or input. Preserve the operation deadline, not a deadline
            // on when the BSP happens to observe the already-completed ACK.
            let observed=unsafe {crate::timer::tsc()};
            let limit=f.rate.saturating_mul(2);
            let Some(ack)=crate::ap_ring3::elf_ack_for(index).map_err(|()| Self::ap_runtime_failure(21,index,f.lease.pid,f.lease.generation))? else {
                if observed.wrapping_sub(f.since)>=limit {
                    serial::line("");serial::write("AP_RUNTIME_PENDING START=");serial::number(f.since);
                    serial::write(" OBSERVED=");serial::number(observed);
                    serial::write(" LIMIT=");serial::number(limit);serial::line("");
                    return Err(Self::ap_runtime_failure(20,index,f.lease.pid,f.lease.generation));
                }
                continue;
            };
            let completed=crate::ap_ring3::elf_completion_tsc(index);
            let now=unsafe {crate::timer::tsc()};
            if completed==0 || completed.checked_sub(f.since).is_none_or(|elapsed|elapsed>=limit)
                || now.checked_sub(completed).is_none() {
                serial::line("");serial::write("AP_RUNTIME_DEADLINE START=");serial::number(f.since);
                serial::write(" COMPLETE=");serial::number(completed);
                serial::write(" NOW=");serial::number(now);
                serial::write(" LIMIT=");serial::number(limit);serial::line("");
                return Err(Self::ap_runtime_failure(35,index,f.lease.pid,f.lease.generation));
            }
            let key=crate::ap_ring3::ElfKey{apic:f.lease.apic_id,pid:f.lease.pid,generation:f.lease.generation,root:f.lease.root};
            let reply=ack.runtime.ok_or_else(|| Self::ap_runtime_failure(22,index,key.pid,key.generation))?;
            let states:[Option<(u64,ProcessState)>;TASK_CAPACITY]=core::array::from_fn(|i|self.slots[i].as_ref().map(|t|
                (t.process.pid,if t.owner.is_some() {ProcessState::Running} else {t.process.state})));
            let t=self.slots.iter_mut().flatten().find(|t|t.process.pid==key.pid).ok_or_else(|| Self::ap_runtime_failure(23,index,key.pid,key.generation))?;
            // Validate the entire task and lease before borrowing its context.
            if !t.ap_runtime || t.owner!=Some(f.lease) || t.process.state!=ProcessState::Running
                || t.process.space.root!=key.root || !t.permits_cpu(key.apic) || ack.key!=key || ack.index!=index
                || reply.len>reply.bytes.len() {return Err(Self::ap_runtime_failure(24,index,key.pid,key.generation));}
            let c=t.context.as_mut().ok_or_else(|| Self::ap_runtime_failure(25,index,key.pid,key.generation))?;
            if ack.extended!=c.use_xsave || (reply.reason!=4 && reply.fault_rip.is_some()) {return Err(Self::ap_runtime_failure(26,index,key.pid,key.generation));}
            match reply.reason {
                1|2|5|6|7=>{
                    reply.frame.ok_or_else(|| Self::ap_runtime_failure(27,index,key.pid,key.generation))?.copy_to(&mut c.frame,&mut c.fx);
                    if c.use_xsave {c.extended.0=reply.extended.ok_or_else(|| Self::ap_runtime_failure(28,index,key.pid,key.generation))?.0;}
                    else if reply.extended.is_some() {return Err(Self::ap_runtime_failure(29,index,key.pid,key.generation));}
                    if !c.valid(&t.process) {return Err(Self::ap_runtime_failure(30,index,key.pid,key.generation));}
                },
                3|4 if reply.frame.is_none() && reply.extended.is_none()=>{},
                _=>return Err(Self::ap_runtime_failure(31,index,key.pid,key.generation)),
            }
            if !crate::ap_ring3::consume_elf_ack(key) {return Err(Self::ap_runtime_failure(32,index,key.pid,key.generation));}
            self.ap_flight[index]=None;
            if now.wrapping_sub(f.since)>=limit {
                serial::line("");serial::write("AP_RUNTIME_ON_TIME_LATE_POLL PID=");serial::number(key.pid);
                serial::write(" GEN=");serial::number(key.generation);serial::line("");
            }
            t.owner=None;
            t.last_ap_ack=Some(f.lease);
            // AP has restored its kernel root and released this exact lease.
            // Never inspect the private stack while the AP owns it.
            t.stress_progress=unsafe {t.process.data()};
            for &byte in &reply.bytes[..reply.len] {serial::write_byte(byte);}
            t.process.state=match reply.reason {
                1|2|5|6|7 if f.cancel=>ProcessState::Cancelled,
                1|2=>ProcessState::Ready,
                5|6=>{
                    t.blocked=resolve_block(t.process.pid,c.frame[12],if reply.reason==5 {3} else {4},&states,&mut c.frame[14]);
                    if t.blocked.is_some() {
                        serial::line("");serial::write("TASK BLOCK: ");serial::number(t.process.pid);serial::line("");
                        if let Some(Block::WaitPid(target))=t.blocked {
                            serial::write("ZEROOS_P2_AP_WAIT PID=");serial::number(key.pid);
                            serial::write(" TARGET=");serial::number(target);
                            serial::write(" APIC=");serial::number(key.apic as u64);serial::line("");
                        }
                        ProcessState::Blocked
                    } else {ProcessState::Ready}
                },
                7=>{
                    if t.io_probe && c.frame[12]==0 {
                        t.blocked=Some(Block::IoRead(f.lease.generation));
                        serial::line("");serial::write("ZEROOS_P3_IO_BLOCK PID=");serial::number(key.pid);
                        serial::write(" TOKEN=");serial::number(f.lease.generation);
                        serial::write(" SLICES=");serial::number(t.progress_slices);serial::line("");
                        serial::write("ZEROOS_P3_IO_AP_BLOCK PID=");serial::number(key.pid);
                        serial::write(" TOKEN=");serial::number(f.lease.generation);
                        serial::write(" APIC=");serial::number(key.apic as u64);
                        serial::write(" MODE=");serial::number(if c.use_xsave {2} else {1});serial::line("");
                        ProcessState::Blocked
                    } else {c.frame[14]=-38i64 as u64;ProcessState::Ready}
                },
                3=>{t.exit_status=Some(ack.status);ProcessState::Exited},
                4=>ProcessState::Faulted,
                _=>return Err(Self::ap_runtime_failure(33,index,key.pid,key.generation)),
            };
            if t.process.state==ProcessState::Ready {t.ready_since=unsafe {crate::timer::tsc()};}
            let pid=key.pid;
            if finished(t.process.state) {t.ap_move=None;}
            if t.process.state==ProcessState::Ready && reply.reason==1 && unsafe {t.process.data()}>f.before {
                if let Some(old)=t.ap_move.take() {
                    if old.pid!=pid || old.root!=key.root || old.apic_id==key.apic
                        || old.generation>=key.generation {return Err(Self::ap_runtime_failure(34,index,key.pid,key.generation));}
                    serial::line("");serial::write("ZEROOS_P2_AP_REBALANCE PID=");serial::number(pid);
                    serial::write(" FROM=");serial::number(old.apic_id as u64);
                    serial::write(" TO=");serial::number(key.apic as u64);
                    serial::write(" ROOT=");serial::number(key.root);
                    serial::write(" OLD=");serial::number(old.generation);
                    serial::write(" NEW=");serial::number(key.generation);
                    serial::write(" MODE=");serial::number(if c.use_xsave {2} else {1});serial::line("");
                }
                t.progress_slices=t.progress_slices.saturating_add(1);
                if reply.overlap && !self.ap_overlap_reported {
                    self.ap_overlap_reported=true;
                    serial::line("");serial::line("ZEROOS_P2_AP_PARALLEL_OK");
                }
                if t.progress_slices==2 {
                    serial::line("");serial::write("TASK AP PREEMPT: ");serial::number(pid);serial::line("");
                    serial::write("ZEROOS_P2_AP_ELF APIC=");serial::number(key.apic as u64);
                    serial::write(" PID=");serial::number(pid);
                    serial::write(" MODE=");serial::number(if c.use_xsave {2} else {1});serial::line("");
                }
            }
            match t.process.state {
                ProcessState::Exited=>{
                    serial::line("");serial::write("TASK AP EXIT: ");serial::number(pid);
                    serial::write(" STATUS: ");serial::number(ack.status);serial::line("");
                    if t.io_probe {
                        serial::write("ZEROOS_P3_IO_AP_EXIT PID=");serial::number(pid);
                        serial::write(" APIC=");serial::number(key.apic as u64);
                        serial::write(" MODE=");serial::number(if c.use_xsave {2} else {1});serial::line("");
                    }
                },
                ProcessState::Faulted=>{
                    serial::line("");serial::write("TASK AP FAULT: ");serial::number(pid);
                    serial::write(" VECTOR: ");serial::number(ack.status);serial::line("");
                    if let Some(rip)=reply.fault_rip {
                        serial::write("ZEROOS_P2_AP_FAULT PID=");serial::number(pid);
                        serial::write(" APIC=");serial::number(key.apic as u64);
                        serial::write(" VECTOR=");serial::number(ack.status);
                        serial::write(" RIP=");serial::number(rip);
                        serial::write(" MODE=");serial::number(if c.use_xsave {2} else {1});serial::line("");
                    }
                },
                ProcessState::Cancelled=>{
                    serial::line("");serial::write("TASK ");serial::number(pid);serial::line(" CANCELLED");
                },
                _=>{},
            }
            worked=true;
        }
        // Resolve waits after consuming AP completions, before selecting a
        // new quantum; the same wake path also runs from BSP auto_slice/reap.
        self.wake_blocked();
        worked |= self.rebalance_ap_runtime()?;
        for index in 1..crate::smp::MAX_CPUS {
        if self.ap_flight[index].is_some() {continue;}
        let Some(apic)=crate::smp::runtime_elf_target(index) else {continue;};
        let last=self.ap_last_pid[index];
        let Some(t)=self.slots.iter_mut().flatten().filter(|t|t.ap_runtime && t.owner.is_none()
            && t.process.state==ProcessState::Ready && t.permits_cpu(apic))
            .min_by_key(|t|(t.process.pid<=last,t.process.pid)) else {continue;};
        let c=t.context.as_ref().ok_or_else(|| Self::ap_runtime_failure(40,index,t.process.pid,0))?;
        if !c.timed || !c.valid(&t.process) || t.process.space.extra.iter().any(|&p|p!=0) {return Err(Self::ap_runtime_failure(41,index,t.process.pid,0));}
        let generation=self.next_execution;
        let next=generation.checked_add(1).ok_or_else(|| Self::ap_runtime_failure(42,index,t.process.pid,generation))?;
        let lease=ExecutionLease{apic_id:apic,generation,pid:t.process.pid,root:t.process.space.root};
        let rate=unsafe {crate::timer::calibrated_tsc_rate()};
        if generation==0 || rate==0 {return Err(Self::ap_runtime_failure(43,index,t.process.pid,generation));}
        let job=crate::ap_ring3::ElfJob{key:crate::ap_ring3::ElfKey{apic,pid:lease.pid,generation,root:lease.root},
            entry:t.process.entry,stack:t.process.space.stack_top,code_phys:t.process.space.code_phys,
            stack_phys:t.process.space.stack_phys,pair:false,runtime:true,
            resume:Some(crate::ap_ring3::MigrationFrame::from_task_context(&c.frame,&c.fx)),
            extended:if c.use_xsave {Some(crate::ap_ring3::ExtendedMigration(c.extended.0))} else {None}};
        let before=unsafe {t.process.data()};
        t.owner=Some(lease);
        t.process.state=ProcessState::Running;
        let dispatch_tsc=unsafe {crate::timer::tsc()};
        if !crate::smp::post_elf(job) {
            // post_elf false is strictly before publication.
            t.owner=None;t.process.state=ProcessState::Ready;continue;
        }
        self.perf[index].add(t.ready_since,dispatch_tsc);
        self.next_execution=next;
        self.ap_last_pid[index]=lease.pid;
        self.ap_flight[index]=Some(RuntimeFlight{lease,since:dispatch_tsc,rate,before,cancel:false});
        worked=true;
        }
        Ok(worked)
    }
}
