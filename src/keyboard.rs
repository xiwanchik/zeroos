//! QEMU Q35 PS/2 keyboard, polled with interrupts disabled. No USB support.
use core::arch::asm;
const WAIT: usize = 200_000;
unsafe fn input(port: u16) -> u8 {
    let value: u8;
    asm!("in al, dx", in("dx") port, out("al") value, options(nomem, nostack, preserves_flags));
    value
}
unsafe fn out(port: u16, value: u8) {
    asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}
unsafe fn send(port: u16, value: u8) -> bool {
    for _ in 0..WAIT {
        if input(0x64) & 2 == 0 { out(port, value); return true; }
        core::hint::spin_loop();
    }
    false
}
unsafe fn response_from(aux: bool) -> Option<u8> {
    for _ in 0..WAIT {
        let status = input(0x64);
        if status & 1 != 0 {
            let b = input(0x60);
            if status & 0xc0 == 0 && (status & 0x20 != 0) == aux { return Some(b); }
        }
        core::hint::spin_loop();
    }
    None
}
unsafe fn keyboard_command(value: u8) -> bool {
    for _ in 0..3 {
        if !send(0x60, value) { return false; }
        match response_from(false) { Some(0xfa) => return true, Some(0xfe) => continue, _ => return false }
    }
    false
}
pub fn init() -> bool {
    unsafe {
        if !send(0x64, 0xad) { return false; }
        // Drain firmware bytes with the first port disabled. Keep aux disabled.
        for _ in 0..64 { if input(0x64) & 1 == 0 { break; } let _ = input(0x60); }
        if !send(0x64, 0x20) { return false; }
        let Some(config) = response_from(false) else { return false; };
        // Translate device set 2 to set 1. Disable IRQ1/IRQ12 and second port.
        let config = (config | 0x60) & !0x13;
        if !send(0x64, 0x60) || !send(0x60, config) || !send(0x64, 0xae) { return false; }
        keyboard_command(0xf5) && keyboard_command(0xf0) && keyboard_command(2) && keyboard_command(0xf4)
    }
}

// Only Q35 with a known dual-channel i8042 is supported.
unsafe fn aux_command(value: u8) -> bool {
    for _ in 0..3 {
        if !send(0x64, 0xd4) || !send(0x60, value) { return false; }
        match response_from(true) { Some(0xfa) => return true, Some(0xfe) => continue, _ => return false }
    }
    false
}
pub fn init_mouse() -> bool {
    unsafe {
        let ok = send(0x64, 0xa8) && aux_command(0xff)
            && response_from(true) == Some(0xaa) && response_from(true) == Some(0)
            && aux_command(0xf6) && aux_command(0xf2)
            && response_from(true) == Some(0) && aux_command(0xf4);
        if !ok { let _ = send(0x64, 0xa7); }
        ok
    }
}
// Returns (auxiliary channel, byte, valid). Only this function consumes live input.
pub fn poll_byte() -> Option<(bool, u8, bool)> {
    unsafe {
        let status = input(0x64);
        if status & 1 == 0 { return None; }
        Some((status & 0x20 != 0, input(0x60), status & 0xc0 == 0))
    }
}
pub struct Decoder { shift: u8, caps: bool, extended: bool, pause: u8 }
impl Decoder {
    pub const fn new() -> Self { Self { shift: 0, caps: false, extended: false, pause: 0 } }
    pub fn feed(&mut self, b: u8) -> Option<u8> {
        if self.pause != 0 { self.pause -= 1; return None; }
        if b == 0xe1 { self.pause = 5; self.extended = false; return None; }
        if b == 0xe0 { self.extended = true; return None; }
        if self.extended {
            self.extended = false;
            return if b == 0x1c { Some(b'\r') } else { None };
        }
        let released = b & 0x80 != 0;
        let code = b & 0x7f;
        if code == 0x2a || code == 0x36 {
            let bit = if code == 0x2a { 1 } else { 2 };
            if released { self.shift &= !bit; } else { self.shift |= bit; }
            return None;
        }
        if released { return None; }
        if code == 0x3a { self.caps = !self.caps; return None; }
        let ch = match code {
            0x02..=0x0b => b"1234567890"[(code-2) as usize],
            0x10..=0x19 => b"qwertyuiop"[(code-0x10) as usize],
            0x1e..=0x26 => b"asdfghjkl"[(code-0x1e) as usize],
            0x2c..=0x32 => b"zxcvbnm"[(code-0x2c) as usize],
            0x0c => b'-', 0x34 => b'.', 0x35 => b'/', 0x39 => b' ',
            0x01 => 27, 0x0e => 8, 0x1c => b'\r', _ => return None,
        };
        Some(if ch.is_ascii_alphabetic() && ((self.shift != 0) ^ self.caps) { ch.to_ascii_uppercase() } else { ch })
    }

}
pub fn self_test() -> bool {
    let mut d = Decoder::new();
    d.feed(0x23) == Some(b'h') && d.feed(0xa3).is_none()
        && d.feed(0x2a).is_none() && d.feed(0x12) == Some(b'E')
        && d.feed(0xaa).is_none() && d.feed(0x12) == Some(b'e')
        && d.feed(0x3a).is_none() && d.feed(0x26) == Some(b'L')
        && d.feed(0x3a).is_none() && d.feed(0x19) == Some(b'p')
        && d.feed(0xe0).is_none() && d.feed(0x48).is_none()
        && d.feed(0x01) == Some(27) && d.feed(0x0e) == Some(8) && d.feed(0x1c) == Some(b'\r')
}
