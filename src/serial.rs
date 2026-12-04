use core::arch::asm;
const COM1: u16 = 0x3f8;

unsafe fn out(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}
unsafe fn input(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack, preserves_flags));
    value
}
pub fn init() {
    unsafe {
        out(COM1 + 1, 0); out(COM1 + 3, 0x80); out(COM1, 1);
        out(COM1 + 1, 0); out(COM1 + 3, 3); out(COM1 + 2, 0xc7); out(COM1 + 4, 3);
    }
}
fn byte(value: u8) {
    for _ in 0..100_000 {
        unsafe { if input(COM1 + 5) & 0x20 != 0 { out(COM1, value); return; } }
        core::hint::spin_loop();
    }
}
pub fn write_byte(value: u8) { byte(value); }
pub fn write(value: &str) { for b in value.bytes() { byte(b); } }
pub fn line(value: &str) { write(value); write("\r\n"); }
pub fn number(mut value: u64) {
    let mut digits = [0u8; 20]; let mut i = digits.len();
    loop { i -= 1; digits[i] = b'0' + (value % 10) as u8; value /= 10; if value == 0 { break; } }
    for &b in &digits[i..] { byte(b); }
}

// Nonblocking COM1 receive. Ignore bytes with UART framing/parity/overrun errors.
pub fn try_read() -> Option<u8> {
    unsafe {
        let status = input(COM1 + 5);
        if status & 1 == 0 { return None; }
        let value = input(COM1);
        if status & 0x1e != 0 { None } else { Some(value) }
    }
}
