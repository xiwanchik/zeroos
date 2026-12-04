#![no_std]
#![no_main]

use core::{arch::{asm, naked_asm}, panic::PanicInfo, ptr::{addr_of, addr_of_mut, read_volatile, write_volatile}};

// Native ZeroOS ABI, not Linux: RAX=number, RDX=pointer/status, R8=length.
#[inline(always)]
fn syscall(number: u64, arg: u64, len: u64) -> u64 {
    let result: u64;
    unsafe { asm!("int 0x80", inlateout("rax") number => result, in("rdx") arg, in("r8") len, options(nostack)); }
    result
}

#[used]
#[link_section = ".rodata.message"]
static MESSAGE: [u8; 25] = *b"Hello from native Rust!\r\n";
#[used]
#[link_section = ".data.probe"]
static mut DATA: u64 = 0x1234;
#[used]
#[link_section = ".bss.probe"]
static mut BSS: u64 = 0;

// The kernel enters with a page-aligned RSP. CALL supplies the SysV return slot.
#[unsafe(naked)]
#[no_mangle]
#[link_section = ".text.entry"]
pub unsafe extern "C" fn _start() -> ! {
    naked_asm!("call {main}", "mov rdx, rax", "mov eax, 60", "int 0x80", "ud2", main = sym app_main);
}

#[inline(never)]
extern "C" fn app_main() -> u64 {
    if syscall(39, 0, 0) != 46 { return 1; }
    if syscall(0xffff, 0, 0) != (-38i64) as u64 { return 2; }
    unsafe {
        let data = addr_of_mut!(DATA);
        let bss = addr_of_mut!(BSS);
        if read_volatile(data) != 0x1234 || read_volatile(bss) != 0 { return 3; }
        for n in 1u64..=16 {
            write_volatile(bss, read_volatile(bss) + n * n);
        }
        let sum = read_volatile(bss);
        if sum != 1496 { return 4; }
        write_volatile(data, read_volatile(data) + sum);
    }
    if syscall(1, addr_of!(MESSAGE) as u64, MESSAGE.len() as u64) != MESSAGE.len() as u64 { return 5; }
    46
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    unsafe { asm!("ud2", options(noreturn, nostack)); }
}
