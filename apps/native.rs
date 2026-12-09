#![no_std]
#![no_main]

use core::{arch::{asm, naked_asm}, panic::PanicInfo, ptr::{addr_of_mut, read_volatile, write_volatile}};

// Standalone application: no kernel symbols, only the published SDK.
#[path = "sdk.rs"]
pub mod sdk;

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
    naked_asm!("call {main}", "mov rdx, rax", "mov eax, {exit_number}", "int 0x80", "ud2",
               main = sym app_main, exit_number = const sdk::abi::EXIT);
}

#[inline(never)]
extern "C" fn app_main() -> u64 {
    let Ok(info) = sdk::discover() else { return 6; };
    if info.version != sdk::abi::VERSION || info.features != sdk::abi::BASE_FEATURES
        || info.max_write != 128 { return 7; }
    // Test malformed requests independently of the safe wrappers.
    if unsafe { sdk::raw_syscall(sdk::abi::QUERY, 3, 0) } != -22
        || unsafe { sdk::raw_syscall(sdk::abi::QUERY, 0, 1) } != -22 { return 8; }
    let Ok(pid) = sdk::pid() else { return 1; };
    if unsafe { sdk::raw_syscall(0xffff, 0, 0) } != -38 { return 2; }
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
    if sdk::console_write(&MESSAGE) != Ok(MESSAGE.len()) { return 5; }
    // The existing direct probe expects PID 46; normal EXEC may assign any PID.
    pid
}

#[panic_handler]
fn panic(_: &PanicInfo<'_>) -> ! {
    unsafe { asm!("ud2", options(noreturn, nostack)); }
}
