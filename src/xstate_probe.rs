//! Bounded CPL0 XSAVE/AVX capability and isolation probe. Ring 3 stays legacy.
use core::{arch::{asm, naked_asm, x86_64::{__cpuid, __cpuid_count}}, cell::UnsafeCell};

const BYTES: usize = 832;
#[repr(C, align(64))]
struct Area([u8; BYTES]);
#[repr(C, align(64))]
struct Probe {
    original: Area,
    a: Area,
    b: Area,
    legacy: [u8;512],
    input: [u8;128],
    output: [u8;128],
}
impl Probe {
    const ZERO: Self = Self { original:Area([0;BYTES]), a:Area([0;BYTES]),
        b:Area([0;BYTES]), legacy:[0;512], input:[0;128], output:[0;128] };
}
// The enclosing runtime lane is exclusively claimed by its own CPU with IF=0.
// No other CPU accesses a live buffer. Avoid a large aligned stack temporary.
struct Workspace(UnsafeCell<Probe>);
unsafe impl Sync for Workspace {}
static WORK: [Workspace; crate::smp::MAX_CPUS] =
    [const { Workspace(UnsafeCell::new(Probe::ZERO)) }; crate::smp::MAX_CPUS];
const _: () = {
    assert!(core::mem::size_of::<Area>() == 832);
    assert!(core::mem::align_of::<Area>() == 64);
    assert!(core::mem::offset_of!(Probe,a) == 832);
    assert!(core::mem::offset_of!(Probe,b) == 1664);
    assert!(core::mem::offset_of!(Probe,legacy) == 2496);
    assert!(core::mem::offset_of!(Probe,input) == 3008);
    assert!(core::mem::offset_of!(Probe,output) == 3136);
};

// Dedicated QEMU debugcon port. Only BSP emits bytes; AP ownership and
// COM1 transcript unchanged. Trace breadcrumbs are never success evidence.
#[inline(always)]
unsafe fn trace(index: usize, stage: u8) {
    if index == 0 { asm!("out dx, al", in("dx") 0xe9u16, in("al") stage,
        options(nomem, nostack, preserves_flags)); }
}
macro_rules! step {
    ($byte:literal) => { concat!(
        "test r12d, r12d\njnz 90f\npush rax\npush rdx\nmov dx, 0xe9\nmov al, ",
        $byte, "\nout dx, al\npop rdx\npop rax\n90:"
    ) };
}

// No calls or Rust code while temporary OSXSAVE/XCR0 is live. Save legacy
// before changing XCR0; save/restore the complete enabled image with mask 7
// while XCR0 is still 7, then restore prior XCR0 and CR4.
#[unsafe(naked)]
unsafe extern "efiapi" fn exercise(_p: *mut Probe, _index: usize) -> u32 {
    naked_asm!(
        "push rbx", "push r12", "mov r12, rdx", "mov r10, rcx", "mov r9, cr4",
        step!("0x41"),
        "mov rax, r9", "or rax, 0x40000", "mov cr4, rax",
        step!("0x42"),
        "xor ecx, ecx", "xgetbv", "test edx, edx", "jnz 4f",
        "test eax, 0xfffffff8", "jnz 4f", "test eax, 1", "jz 4f",
        "mov r8d, eax", step!("0x43"),
        "fxsave64 [r10 + 2496]", step!("0x44"),
        "mov eax, 7", "xor edx, edx", "xor ecx, ecx", "xsetbv",
        step!("0x45"),
        "mov eax, 13", "xor ecx, ecx", "cpuid",
        "xor r11d, r11d", "cmp ebx, 832", "jne 3f",
        "xor ecx, ecx", "xgetbv", "cmp eax, 7", "jne 3f", "test edx, edx", "jnz 3f",
        step!("0x46"),
        "mov eax, 7", "xor edx, edx", "xsave64 [r10]",
        step!("0x47"),
        "vmovdqu ymm0, [r10 + 3008]", "vmovdqu ymm15, [r10 + 3040]",
        "mov eax, 7", "xor edx, edx", "xsave64 [r10 + 832]",
        step!("0x48"),
        "vmovdqu ymm0, [r10 + 3072]", "vmovdqu ymm15, [r10 + 3104]",
        "mov eax, 7", "xor edx, edx", "xsave64 [r10 + 1664]",
        step!("0x49"),
        "xrstor64 [r10 + 832]",
        "vmovdqu [r10 + 3136], ymm0", "vmovdqu [r10 + 3168], ymm15",
        step!("0x4a"),
        "xrstor64 [r10 + 1664]",
        "vmovdqu [r10 + 3200], ymm0", "vmovdqu [r10 + 3232], ymm15",
        step!("0x4b"),
        "mov eax, 7", "xor edx, edx", "xrstor64 [r10]",
        step!("0x4c"), "mov r11d, 1",
        "3:", "fxrstor64 [r10 + 2496]",
        step!("0x4d"),
        "mov eax, r8d", "xor edx, edx", "xor ecx, ecx", "xsetbv",
        step!("0x4e"),
        "mov cr4, r9", step!("0x4f"),
        "mov eax, r11d", "pop r12", "pop rbx", "ret",
        "4:", "mov cr4, r9", step!("0x58"),
        "xor eax, eax", "pop r12", "pop rbx", "ret",
    );
}

/// 1: genuine legacy fallback (XSAVE or AVX absent); 2: AVX isolation proven.
/// None: unsafe/inconsistent capability, layout, state or restore; fail closed.
/// Safety: calling runtime lane must own index with interrupts disabled.
pub(super) unsafe fn run(index: usize, epoch: u64) -> Option<usize> {
    let (flags, cr0, cr4): (u64,u64,u64);
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    asm!("mov {}, cr0", out(reg) cr0, options(nostack,preserves_flags));
    asm!("mov {}, cr4", out(reg) cr4, options(nostack,preserves_flags));
    if flags & (1<<9)!=0 || cr0 & 12!=0 || cr4 & (1<<9)==0
        || !crate::cpu::user_abi_bounded() { return None; }
    let leaf=__cpuid(1);
    if leaf.ecx & ((1<<26)|(1<<28)) != ((1<<26)|(1<<28)) { return Some(1); }
    trace(index,b'a');
    if __cpuid(0).eax<13 { return None; }
    let state=__cpuid_count(13,0);
    let ymm=__cpuid_count(13,2);
    if state.eax & 7!=7 || ymm.eax!=256 || ymm.ebx!=576 || ymm.ecx & 1!=0
        || state.ecx<BYTES as u32 { trace(index,b'x'); return None; }
    trace(index,b'b');
    let ptr=WORK.get(index)?.0.get();
    if ptr as usize & 63 != 0 { return None; }
    core::ptr::write_bytes(ptr,0,1);
    trace(index,b'c');
    for (i,b) in (&mut (*ptr).input).iter_mut().enumerate() {
        *b=(i as u8).wrapping_add((index as u8).wrapping_mul(17)).wrapping_add(epoch as u8);
    }
    trace(index,b'd');
    let ok=exercise(ptr,index);
    trace(index,b'e');
    if ok!=1 { return None; }
    let p=&*ptr;
    let after:u64;
    asm!("mov {}, cr4", out(reg) after, options(nostack,preserves_flags));
    if after!=cr4 || !crate::cpu::user_abi_bounded() || p.input!=p.output
        || p.a.0[512]&4==0 || p.b.0[512]&4==0 { trace(index,b'y'); return None; }
    trace(index,b'f');
    trace(index,b'\n');
    Some(2)
}

// Run the real cooperative switches with OSXSAVE enabled only on this CPU.
// Standalone run() must have already validated the standard layout and mask.
// No user code, interrupt enable, migration or allocator in the callback.
pub(super) unsafe fn with_extended(index:usize, work:impl FnOnce()->bool)->bool {
    let Some(workspace)=WORK.get(index) else { return false; };
    let area=core::ptr::addr_of_mut!((*workspace.0.get()).original);
    core::ptr::write_bytes(area,0,1);
    let cr4:u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack,preserves_flags));
    if cr4 & (1<<18)!=0 { return false; }
    asm!("mov cr4, {}", in(reg) cr4 | (1<<18), options(nostack,preserves_flags));
    let lo:u32; let hi:u32;
    asm!("xgetbv", in("ecx") 0u32, out("eax") lo, out("edx") hi, options(nostack,preserves_flags));
    if hi!=0 || !matches!(lo,1|3|7) {
        asm!("mov cr4, {}", in(reg) cr4, options(nostack,preserves_flags));
        return false;
    }
    asm!("xsetbv", in("ecx") 0u32, in("eax") 7u32, in("edx") 0u32, options(nostack,preserves_flags));
    asm!("xsave64 [{}]", in(reg) area, in("eax") 7u32, in("edx") 0u32, options(nostack,preserves_flags));
    let ok=work();
    // Restore all enabled components while XCR0=7. Declare every SIMD
    // register clobber so LLVM cannot keep Rust locals across the restore.
    asm!("mov eax, 7", "xor edx, edx", "xrstor64 [r10]",
        "mov eax, r8d", "xor ecx, ecx", "xsetbv", "mov cr4, r9",
        in("r10") area, in("r8") lo, in("r9") cr4,
        out("eax") _, out("ecx") _, out("edx") _,
        out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
        out("xmm4") _, out("xmm5") _, out("xmm6") _, out("xmm7") _,
        out("xmm8") _, out("xmm9") _, out("xmm10") _, out("xmm11") _,
        out("xmm12") _, out("xmm13") _, out("xmm14") _, out("xmm15") _,
        options(nostack));
    ok && crate::cpu::user_abi_bounded()
}
