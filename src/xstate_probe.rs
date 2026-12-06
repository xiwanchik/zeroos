//! Bounded CPL0 XSAVE/AVX capability and isolation probe. Ring 3 stays legacy.
use core::arch::{asm, naked_asm, x86_64::{__cpuid, __cpuid_count}};

// Standard (non-compacted) x87/SSE/YMM state: 512 legacy + 64 header + 256 YMMH.
// This candidate does not enable MPX, AVX-512, AMX or any supervisor component.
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
const _: () = {
    assert!(core::mem::size_of::<Area>() == 832);
    assert!(core::mem::align_of::<Area>() == 64);
    assert!(core::mem::offset_of!(Probe,a) == 832);
    assert!(core::mem::offset_of!(Probe,b) == 1664);
    assert!(core::mem::offset_of!(Probe,legacy) == 2496);
    assert!(core::mem::offset_of!(Probe,input) == 3008);
    assert!(core::mem::offset_of!(Probe,output) == 3136);
};

// No calls, no Rust code, no interrupts while temporary OSXSAVE/XCR0 is live.
// The only modified SIMD registers (YMM0/YMM15) are restored with the original
// state. Restore CR4 even on unsupported prior XCR0 or unexpected CPUID size.
#[unsafe(naked)]
unsafe extern "efiapi" fn exercise(_p: *mut Probe) -> u32 {
    naked_asm!(
        "push rbx", "mov r10, rcx", "mov r9, cr4",
        "mov rax, r9", "or rax, 0x40000", "mov cr4, rax",
        "xor ecx, ecx", "xgetbv", "test edx, edx", "jnz 4f",
        "test eax, 0xfffffff8", "jnz 4f", "test eax, 1", "jz 4f",
        "mov r8d, eax", "fxsave64 [r10 + 2496]", "xsave64 [r10]",
        "mov eax, 7", "xor edx, edx", "xor ecx, ecx", "xsetbv",
        "mov eax, 13", "xor ecx, ecx", "cpuid",
        "xor r11d, r11d", "cmp ebx, 832", "jne 3f",
        "xor ecx, ecx", "xgetbv", "cmp eax, 7", "jne 3f", "test edx, edx", "jnz 3f",
        "vmovdqu ymm0, [r10 + 3008]", "vmovdqu ymm15, [r10 + 3040]",
        "mov eax, 7", "xor edx, edx", "xsave64 [r10 + 832]",
        "vmovdqu ymm0, [r10 + 3072]", "vmovdqu ymm15, [r10 + 3104]",
        "mov eax, 7", "xor edx, edx", "xsave64 [r10 + 1664]",
        "xrstor64 [r10 + 832]",
        "vmovdqu [r10 + 3136], ymm0", "vmovdqu [r10 + 3168], ymm15",
        "xrstor64 [r10 + 1664]",
        "vmovdqu [r10 + 3200], ymm0", "vmovdqu [r10 + 3232], ymm15",
        "mov r11d, 1",
        "3:", "test r8d, 4", "jnz 5f", "vzeroupper", "5:", "mov eax, r8d", "xor edx, edx", "xor ecx, ecx", "xsetbv",
        "mov eax, r8d", "xrstor64 [r10]", "fxrstor64 [r10 + 2496]",
        "mov cr4, r9", "mov eax, r11d", "pop rbx", "ret",
        "4:", "mov cr4, r9", "xor eax, eax", "pop rbx", "ret",
    );
}

/// 1: genuine legacy fallback (XSAVE or AVX absent); 2: AVX isolation proven.
/// None: unsafe/inconsistent capability, layout, state or restore; fail closed.
pub(super) unsafe fn run(index: usize, epoch: u64) -> Option<usize> {
    let (flags, cr0, cr4): (u64,u64,u64);
    asm!("pushfq", "pop {}", out(reg) flags, options(preserves_flags));
    asm!("mov {}, cr0", out(reg) cr0, options(nostack,preserves_flags));
    asm!("mov {}, cr4", out(reg) cr4, options(nostack,preserves_flags));
    if flags & (1<<9)!=0 || cr0 & 12!=0 || cr4 & (1<<9)==0
        || !crate::cpu::user_abi_bounded() { return None; }
    let leaf=__cpuid(1);
    if leaf.ecx & ((1<<26)|(1<<28)) != ((1<<26)|(1<<28)) { return Some(1); }
    if __cpuid(0).eax<13 { return None; }
    let state=__cpuid_count(13,0);
    let ymm=__cpuid_count(13,2);
    if state.eax & 7!=7 || ymm.eax!=256 || ymm.ebx!=576 || ymm.ecx & 1!=0
        || state.ecx<BYTES as u32 { return None; }
    let mut p=Probe { original:Area([0;BYTES]), a:Area([0;BYTES]), b:Area([0;BYTES]),
        legacy:[0;512], input:[0;128], output:[0;128] };
    for (i,b) in p.input.iter_mut().enumerate() {
        *b=(i as u8).wrapping_add((index as u8).wrapping_mul(17)).wrapping_add(epoch as u8);
    }
    if (&p as *const Probe as usize)&63!=0 || exercise(&mut p)!=1 { return None; }
    let after:u64;
    asm!("mov {}, cr4", out(reg) after, options(nostack,preserves_flags));
    if after!=cr4 || !crate::cpu::user_abi_bounded() || p.input!=p.output
        || p.a.0[512]&4==0 || p.b.0[512]&4==0 { return None; }
    Some(2)
}
