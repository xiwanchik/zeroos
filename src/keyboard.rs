//! QEMU Q35 PS/2 keyboard via BSP IRQ1. Mouse still polled until 5b.
use core::{arch::{asm,naked_asm,x86_64::__cpuid},ptr::{addr_of,read_volatile,write_volatile},sync::atomic::{AtomicU64,Ordering}};
const IRQ_VECTOR:u8=0x55;
const IOAPIC:u64=0xfec0_0000;
const CAPACITY:u64=128;
// Single producer (BSP IRQ1) and single consumer (BSP with IF=0).
static HEAD:AtomicU64=AtomicU64::new(0);
static TAIL:AtomicU64=AtomicU64::new(0);
static DROPS:AtomicU64=AtomicU64::new(0);
static USER_HITS:AtomicU64=AtomicU64::new(0);
static mut RAW:[u16;128]=[0;128];
static mut LIVE_REPORTED:bool=false;
static mut USER_REPORTED:bool=false;

// No Rust call, no SIMD, no user memory access, preserve every changed GPR.
// Read only keyboard OBF; never steal the auxiliary channel's byte.
// DPL=0 hardware gate, no error code, CS at original RSP+8.
#[unsafe(naked)]
unsafe extern "efiapi" fn keyboard_irq() {
    naked_asm!(
        "push rax","push rcx","push rdx","push r8","push r9","push r10",
        "mov dx,0x64","in al,dx","test al,1","jz 4f",
        "test al,0x20","jnz 4f","mov r8b,al",
        "mov dx,0x60","in al,dx","movzx ecx,al",
        "test r8b,0xc0","jz 1f","or ecx,0x100","1:",
        "mov rax,[rip + {head}]","mov r9,rax","sub r9,[rip + {tail}]",
        "cmp r9,128","jae 3f","and eax,127",
        "lea r10,[rip + {raw}]","mov [r10 + rax*2],cx",
        "inc qword ptr [rip + {head}]",
        "test byte ptr [rsp + 56],3","jz 4f",
        "inc qword ptr [rip + {user}]","jmp 4f",
        "3:","inc qword ptr [rip + {drops}]",
        "4:","mov rax,[rip + {base}]","test rax,rax","jz 5f",
        "mov dword ptr [rax + 0xb0],0","jmp 6f",
        "5:","mov ecx,0x80b","xor eax,eax","xor edx,edx","wrmsr",
        "6:","pop r10","pop r9","pop r8","pop rdx","pop rcx","pop rax","iretq",
        head=sym HEAD,tail=sym TAIL,raw=sym RAW,drops=sym DROPS,user=sym USER_HITS,
        base=sym crate::timer::MMIO_BASE,
    );
}

// Fixed Q35 GSI1, active-high edge-triggered, physical BSP destination.
// Only the verified firmware identity mapping is used. No new MMIO alias,
// no changes to other redirection entries, and IRQ12 remains masked at i8042.
unsafe fn io_read(reg:u32)->u32 {
    write_volatile(IOAPIC as *mut u32,reg);
    read_volatile((IOAPIC+0x10) as *const u32)
}
unsafe fn io_write(reg:u32,value:u32) {
    write_volatile(IOAPIC as *mut u32,reg);
    write_volatile((IOAPIC+0x10) as *mut u32,value);
}
pub fn enable_irq()->bool {
    unsafe {
        if !crate::cpu::owns_runtime_idt(0) || !crate::paging::identity_writable(IOAPIC)
            || !crate::paging::identity_writable(IOAPIC+0x10) {
            crate::serial::line("KEYBOARD IRQ: IOAPIC mapping unavailable");return false;
        }
        let version=io_read(1);
        if version==0 || version==u32::MAX || (version>>16)&0xff<1 {
            crate::serial::line("KEYBOARD IRQ: invalid IOAPIC version");return false;
        }
        // Mask first; destination and vector are installed before unmask.
        io_write(0x12,io_read(0x12)|(1<<16));
        crate::cpu::install_irq(IRQ_VECTOR,keyboard_irq);
        let destination=__cpuid(1).ebx & 0xff00_0000;
        io_write(0x13,destination);
        io_write(0x12,(1<<16)|IRQ_VECTOR as u32);
        if io_read(0x13)&0xff00_0000!=destination || io_read(0x12)&0x1afff!=((1<<16)|IRQ_VECTOR as u32) {
            crate::serial::line("KEYBOARD IRQ: route readback failed");return false;
        }
        // Initialization commands still run with interrupts off. After this
        // configuration write, only the IRQ consumes live keyboard bytes.
        if !send(0x64,0x20) {return false;}
        let Some(config)=response_from(false) else {return false;};
        if !send(0x64,0x60) || !send(0x60,(config|1)&!2) {return false;}
        io_write(0x12,IRQ_VECTOR as u32);
        if io_read(0x12)&0x1afff!=IRQ_VECTOR as u32 {
            io_write(0x12,(1<<16)|IRQ_VECTOR as u32);return false;
        }
        crate::serial::line("ZEROOS_P2_KEYBOARD_IRQ_READY");
        true
    }
}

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
// BSP with IF=0. Keyboard is dequeued, never polled from the data port.
// The auxiliary channel stays on the existing polling path until 5b.
pub fn poll_byte() -> Option<(bool,u8,bool)> {
    unsafe {
        if DROPS.swap(0,Ordering::Relaxed)!=0 {
            TAIL.store(HEAD.load(Ordering::Acquire),Ordering::Release);
            crate::serial::line("ZEROOS_P2_KEYBOARD_IRQ_OVERFLOW");
            return Some((false,0,false));
        }
        let tail=TAIL.load(Ordering::Relaxed);
        if tail!=HEAD.load(Ordering::Acquire) {
            let item=read_volatile(addr_of!(RAW).cast::<u16>().add((tail%CAPACITY) as usize));
            TAIL.store(tail.wrapping_add(1),Ordering::Release);
            if item&0x100==0 {
                if !LIVE_REPORTED {
                    LIVE_REPORTED=true;
                    crate::serial::line("ZEROOS_P2_KEYBOARD_IRQ_LIVE_OK");
                }
                if !USER_REPORTED && USER_HITS.load(Ordering::Relaxed)!=0 {
                    USER_REPORTED=true;
                    crate::serial::line("ZEROOS_P2_KEYBOARD_IRQ_USER_OK");
                }
            }
            return Some((false,item as u8,item&0x100==0));
        }
        let status=input(0x64);
        if status&0x21!=0x21 {return None;}
        Some((true,input(0x60),status&0xc0==0))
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
