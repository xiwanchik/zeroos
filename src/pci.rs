//! Early, read-only PCI configuration discovery in segment 0.
//! CF8/CFC is a shared latch: call only from the BSP before AP startup,
//! with interrupts disabled. No configuration data or device MMIO writes.
use core::arch::asm;
use crate::serial;

#[derive(Clone, Copy)]
struct Address { bus: u8, slot: u8, function: u8 }
impl Address {
    fn config(self, offset: u8) -> u32 {
        0x8000_0000 | (u32::from(self.bus) << 16)
            | (u32::from(self.slot) << 11) | (u32::from(self.function) << 8)
            | u32::from(offset & 0xfc)
    }
}
unsafe fn out32(port: u16, value: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") value, options(nomem, nostack, preserves_flags));
}
unsafe fn in32(port: u16) -> u32 {
    let value: u32;
    asm!("in eax, dx", in("dx") port, out("eax") value, options(nomem, nostack, preserves_flags));
    value
}
unsafe fn read(addr: Address, offset: u8) -> u32 {
    out32(0xcf8, addr.config(offset));
    in32(0xcfc)
}
fn hex(value: u64, digits: usize) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for i in (0..digits).rev() {
        serial::write_byte(HEX[((value >> (i * 4)) & 15) as usize]);
    }
}
fn print_address(addr: Address) {
    hex(addr.bus as u64, 2); serial::write(":");
    hex(addr.slot as u64, 2); serial::write("."); hex(addr.function as u64, 1);
}

// Read assigned BAR values only. Zero means unassigned or unimplemented;
// do not write all-ones to discover size and do not dereference addresses.
unsafe fn bars(addr: Address, header: u8) {
    let limit: u8 = match header & 0x7f { 0 => 6, 1 => 2, _ => return };
    let mut i: u8 = 0;
    while i < limit {
        let raw = read(addr, 0x10 + i * 4);
        let mut step = 1;
        let (kind, base) = if raw & 1 != 0 {
            ("IO", u64::from(raw & !3))
        } else {
            match (raw >> 1) & 3 {
                0 => ("MEM32", u64::from(raw & !15)),
                1 => ("MEM20", u64::from(raw & !15)),
                2 if i + 1 < limit => {
                    step = 2;
                    ("MEM64", (u64::from(read(addr, 0x10 + (i + 1) * 4)) << 32) | u64::from(raw & !15))
                }
                _ => { i += 1; continue; }
            }
        };
        if base != 0 {
            serial::write("PCI BAR "); print_address(addr);
            serial::write(" INDEX="); serial::number(i as u64);
            serial::write(" TYPE="); serial::write(kind);
            serial::write(" BASE="); hex(base, 16); serial::line("");
        }
        i += step;
    }
}

/// Q35 boot test. Covers all bus numbers in the legacy segment, including
/// already configured downstream bridges; does not assign new bus numbers.
/// Safety: exclusive access to CF8/CFC, BSP only, no IRQ PCI access.
pub unsafe fn self_test() -> bool {
    let root = Address { bus: 0, slot: 0, function: 0 };
    let last = Address { bus: 255, slot: 31, function: 7 };
    if root.config(0) != 0x8000_0000 || last.config(0xff) != 0x80ff_fffc {
        return false;
    }
    let saved = in32(0xcf8);
    let mut total = 0u64;
    let mut host = false;
    let mut ahci = false;
    let mut display = 0u64;
    let mut secondary_functions = 0u64;
    let mut bus_count = 0u64;
    for bus in 0u8..=255 {
        let before = total;
        for slot in 0u8..32 {
            let first = Address { bus, slot, function: 0 };
            if read(first, 0) as u16 == 0xffff { continue; }
            let multi = (read(first, 0x0c) >> 16) as u8 & 0x80 != 0;
            let functions = if multi { 8 } else { 1 };
            for function in 0u8..functions {
                let addr = Address { bus, slot, function };
                let id = read(addr, 0);
                let vendor = id as u16;
                if vendor == 0xffff { continue; }
                let class_reg = read(addr, 8);
                let class = (class_reg >> 24) as u8;
                let subclass = (class_reg >> 16) as u8;
                let interface = (class_reg >> 8) as u8;
                let header = (read(addr, 0x0c) >> 16) as u8;
                total += 1;
                if function != 0 { secondary_functions += 1; }
                if class == 3 { display += 1; }
                if bus == 0 && slot == 0 && function == 0 && class == 6 && subclass == 0 {
                    host = true;
                }
                if bus == 0 && slot == 31 && function == 2 && class == 1 && subclass == 6 && interface == 1 {
                    ahci = true;
                }
                serial::write("PCI DEVICE "); print_address(addr);
                serial::write(" ID="); hex(vendor as u64, 4); serial::write(":"); hex((id >> 16) as u64, 4);
                serial::write(" CLASS="); hex((class_reg >> 8) as u64, 6);
                serial::write(" HDR="); hex(header as u64, 2);
                serial::write(" CMD="); hex((read(addr, 4) & 0xffff) as u64, 4);
                serial::line("");
                bars(addr, header);
            }
        }
        if total > before { bus_count += 1; }
    }
    out32(0xcf8, saved);
    serial::write("PCI DEVICES: "); serial::number(total); serial::line("");
    serial::write("PCI BUSES: "); serial::number(bus_count); serial::line("");
    serial::write("PCI DISPLAY DEVICES: "); serial::number(display); serial::line("");
    serial::write("PCI SECONDARY FUNCTIONS: "); serial::number(secondary_functions); serial::line("");
    if !host || !ahci || total < 3 || bus_count == 0 || secondary_functions == 0 { return false; }
    serial::line("PCI_CONFIG_SELF_TEST_OK");
    serial::line("PCI_MULTIFUNCTION_SELF_TEST_OK");
    serial::line("PCI_Q35_AHCI_SELF_TEST_OK");
    true
}

/// Single ACPI MCFG allocation for segment 0. No hotplug or additional
/// segments in the Q35 boot test. Copied before ExitBootServices.
#[derive(Clone, Copy)]
pub struct Mcfg { base: u64, first: u8, last: u8 }
impl Mcfg {
    pub fn parse(table: &[u8]) -> Option<Self> {
        if table.len() != 60 || &table[..4] != b"MCFG"
            || u32::from_le_bytes(table[4..8].try_into().ok()?) != 60
            || table.iter().fold(0u8, |a, b| a.wrapping_add(*b)) != 0
            || table[36..44].iter().any(|&b| b != 0)
            || table[52..54] != [0, 0] || table[56..60].iter().any(|&b| b != 0) { return None; }
        let base = u64::from_le_bytes(table[44..52].try_into().ok()?);
        let result = Self { base, first: table[54], last: table[55] };
        if base == 0 || base & 0xfffff != 0 || result.first > result.last { return None; }
        result.range()?;
        Some(result)
    }
    fn range(self) -> Option<(u64, u64)> {
        let start = self.base.checked_add(u64::from(self.first) << 20)?;
        let end = self.base.checked_add((u64::from(self.last) + 1) << 20)?;
        (end <= 1u64 << 47 && start < end).then_some((start, end))
    }
    fn address(self, a: Address, offset: u16) -> Option<u64> {
        if a.bus < self.first || a.bus > self.last || a.slot >= 32 || a.function >= 8
            || offset > 4092 || offset & 3 != 0 { return None; }
        self.base.checked_add((u64::from(a.bus) << 20) | (u64::from(a.slot) << 15)
            | (u64::from(a.function) << 12) | u64::from(offset))
    }
    unsafe fn read(self, a: Address, offset: u16) -> Option<u32> {
        crate::paging::ecam_read32(self.address(a, offset)?)
    }
}

// Exercise the actual parser and address arithmetic, including nonzero
// start bus. The fixture is never dereferenced or used for MMIO.
fn mcfg_parser_test() -> bool {
    fn fix_checksum(t: &mut [u8]) {
        t[9] = 0;
        t[9] = 0u8.wrapping_sub(t.iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    }
    let mut t = [0u8; 60];
    t[..4].copy_from_slice(b"MCFG");
    t[4..8].copy_from_slice(&60u32.to_le_bytes());
    t[44..52].copy_from_slice(&0xb000_0000u64.to_le_bytes());
    t[54] = 2; t[55] = 3;
    fix_checksum(&mut t);
    let Some(m) = Mcfg::parse(&t) else { return false; };
    let a = Address { bus: 3, slot: 31, function: 7 };
    if m.range() != Some((0xb020_0000, 0xb040_0000))
        || m.address(a, 4092) != Some(0xb03f_fffc)
        || m.address(a, 4096).is_some() || m.address(a, 1).is_some()
        || m.address(Address { bus: 1, slot: 0, function: 0 }, 0).is_some()
        || Mcfg::parse(&t[..59]).is_some() { return false; }
    t[9] ^= 1;
    if Mcfg::parse(&t).is_some() { return false; }
    t[54] = 4; fix_checksum(&mut t);
    if Mcfg::parse(&t).is_some() { return false; }
    t[54] = 2; t[52] = 1; fix_checksum(&mut t);
    Mcfg::parse(&t).is_none()
}

/// Compare actual bus-0 config data read through both independent mechanisms.
/// No device writes, no capability activation, no DMA, no AP access.
pub unsafe fn ecam_self_test(mcfg: Option<Mcfg>, map: &crate::uefi::MemoryMap) -> bool {
    if !mcfg_parser_test() { serial::line("PCI ECAM: parser fixture failed"); return false; }
    let Some(m) = mcfg else { serial::line("PCI ECAM: MCFG missing"); return false; };
    let Some((start, end)) = m.range() else { return false; };
    if m.first != 0 { return false; }
    for i in 0..map.len() {
        let Some(r) = map.region(i) else { return false; };
        let Some(bytes) = r.pages.checked_mul(4096) else { return false; };
        let Some(r_end) = r.start.checked_add(bytes) else { return false; };
        // Never treat allocatable RAM as configuration space. Firmware is trusted.
        if r.kind == 7 && r.pages != 0 && start < r_end && r.start < end { return false; }
    }
    serial::write("PCI ECAM BASE: "); hex(m.base, 16); serial::line("");
    serial::write("PCI ECAM BUSES: "); serial::number(u64::from(m.first)); serial::write("-"); serial::number(u64::from(m.last)); serial::line("");
    serial::line("PCI_MCFG_SELF_TEST_OK");
    let saved = in32(0xcf8);
    let result = ecam_compare(m);
    out32(0xcf8, saved);
    result
}
unsafe fn ecam_compare(m: Mcfg) -> bool {
    let mut count = 0u64;
    let mut absent = 0u64;
    for slot in 0u8..32 {
        let first = Address { bus: 0, slot, function: 0 };
        let id = read(first, 0);
        if m.read(first, 0) != Some(id) { serial::write("PCI ECAM ID MISMATCH "); print_address(first); serial::line(""); return false; }
        if id as u16 == 0xffff { absent += 1; continue; }
        let functions = if (read(first, 0x0c) >> 16) & 0x80 != 0 { 8 } else { 1 };
        for function in 0u8..functions {
            let addr = Address { bus: 0, slot, function };
            let id = read(addr, 0);
            if m.read(addr, 0) != Some(id) { return false; }
            if id as u16 == 0xffff { continue; }
            if m.read(addr, 8) != Some(read(addr, 8)) || m.read(addr, 0x0c) != Some(read(addr, 0x0c)) { return false; }
            count += 1;
            serial::write("PCI ECAM MATCH "); print_address(addr); serial::line("");
        }
    }
    if count < 3 || absent == 0 { return false; }
    serial::write("PCI ECAM MATCHED DEVICES: "); serial::number(count); serial::line("");
    serial::write("PCI ECAM EMPTY SLOTS: "); serial::number(absent); serial::line("");
    serial::line("PCI_ECAM_COMPARE_SELF_TEST_OK");
    let ahci = Address { bus: 0, slot: 31, function: 2 };
    if m.read(ahci, 8).map(|v| v >> 8) != Some(0x010601)
        || m.read(ahci, 0x24) != Some(read(ahci, 0x24)) { return false; }
    let Some(ext) = m.read(ahci, 0x100) else { return false; };
    let Some(last) = m.read(ahci, 0xffc) else { return false; };
    serial::write("PCI ECAM AHCI EXT 100: "); hex(u64::from(ext), 8); serial::line("");
    serial::write("PCI ECAM AHCI EXT FFC: "); hex(u64::from(last), 8); serial::line("");
    // Values may be zero or all ones for a function without extended caps.
    serial::line("PCI_ECAM_EXTENDED_READ_SELF_TEST_OK");
    true
}


/// Q35 ICH9 AHCI BAR5 is a known 4 KiB MMIO region on this virtual target.
/// No BAR sizing writes, device enable, controller reset, DMA or disk commands.
pub unsafe fn ahci_mmio_self_test(map: &crate::uefi::MemoryMap) -> bool {
    let addr = Address { bus: 0, slot: 31, function: 2 };
    let saved = in32(0xcf8);
    let id = read(addr, 0);
    let class = read(addr, 8) >> 8;
    let cmd = read(addr, 4) as u16;
    let raw = read(addr, 0x24);
    out32(0xcf8, saved);
    if id != 0x2922_8086 || class != 0x010601 || cmd & 2 == 0
        || raw & 15 != 0 || raw == 0 || raw & 4095 != 0 { return false; }
    let base = u64::from(raw);
    let end = base + 4096;
    // Only reserved/MMIO firmware descriptors may overlap this BAR; an
    // unlisted aperture is permitted on the Q35 firmware target.
    for i in 0..map.len() {
        let Some(r) = map.region(i) else { return false; };
        let Some(r_end) = r.pages.checked_mul(4096).and_then(|n| r.start.checked_add(n)) else { return false; };
        if r.pages != 0 && base < r_end && r.start < end && !matches!(r.kind, 0 | 11) { return false; }
    }
    serial::write("AHCI MMIO BASE: "); hex(base,16); serial::line("");
    serial::line("MMIO_BAR_SELF_TEST_OK");
    let mut snapshot = None;
    if !crate::paging::with_mmio_page(base, |page| {
        if page.read32(1).is_some() || page.read32(4096).is_some() || page.read32(usize::MAX).is_some() { return false; }
        serial::line("MMIO_BOUNDS_SELF_TEST_OK");
        let (Some(cap), Some(ghc), Some(pi), Some(vs)) = (page.read32(0),page.read32(4),page.read32(12),page.read32(16)) else { return false; };
        let max_ports = (cap & 31) + 1;
        let mask = if max_ports == 32 { u32::MAX } else { (1u32 << max_ports)-1 };
        // Q35 exposes at most six ports, all inside this one-page window.
        if cap == u32::MAX || vs >> 16 != 1 || pi == 0 || pi & !mask != 0 || pi & !0x3f != 0 { return false; }
        for (name, value) in [("CAP",cap),("GHC",ghc),("PI",pi),("VS",vs)] {
            serial::write("AHCI "); serial::write(name); serial::write(": "); hex(u64::from(value),8); serial::line("");
        }
        serial::line("AHCI_REGISTERS_SELF_TEST_OK");
        let mut linked = 0u64;
        for port in 0usize..6 {
            if pi & (1u32 << port) == 0 { continue; }
            let off = 0x100 + port*0x80;
            let (Some(sig),Some(ssts)) = (page.read32(off+0x24),page.read32(off+0x28)) else { return false; };
            if ssts == u32::MAX { return false; }
            if ssts & 15 == 3 { linked += 1; }
            serial::write("AHCI PORT "); serial::number(port as u64);
            serial::write(" SIG="); hex(u64::from(sig),8);
            serial::write(" SSTS="); hex(u64::from(ssts),8); serial::line("");
        }
        serial::write("AHCI PORTS IMPLEMENTED: "); serial::number(u64::from(pi.count_ones())); serial::line("");
        serial::write("AHCI PORTS LINKED: "); serial::number(linked); serial::line("");
        serial::line("AHCI_PORTS_SELF_TEST_OK");
        snapshot = Some((cap,pi,vs));
        true
    }) { return false; }
    // A second mapping must work and return the same stable register values.
    let Some((cap,pi,vs)) = snapshot else { return false; };
    if !crate::paging::with_mmio_page(base, |page| {
        page.read32(0) == Some(cap) && page.read32(12) == Some(pi) && page.read32(16) == Some(vs)
    }) { return false; }
    serial::line("MMIO_REUSE_SELF_TEST_OK");
    true
}

/// Only the previously verified Q35 ICH9 AHCI function, with memory and
/// bus-master decode already enabled by firmware. No PCI config writes.
/// Call immediately after ahci_mmio_self_test, before AP startup.
pub unsafe fn ahci_dma_bar(map: &crate::uefi::MemoryMap) -> Option<u64> {
    let addr = Address { bus: 0, slot: 31, function: 2 };
    let saved = in32(0xcf8);
    let id = read(addr, 0);
    let class = read(addr, 8) >> 8;
    let cmd = read(addr, 4) as u16;
    let raw = read(addr, 0x24);
    out32(0xcf8, saved);
    if id != 0x2922_8086 || class != 0x010601 || cmd & 6 != 6
        || raw == 0 || raw & 4095 != 0 { return None; }
    let base = u64::from(raw);
    for i in 0..map.len() {
        let r = map.region(i)?;
        let end = r.pages.checked_mul(4096)?.checked_add(r.start)?;
        if r.pages != 0 && base < end && r.start < base + 4096
            && !matches!(r.kind, 0 | 11) { return None; }
    }
    Some(base)
}

// Dedicated QEMU NVMe fixture, explicitly attached at 00:05.0.
const NVME_ADDR: Address = Address { bus: 0, slot: 5, function: 0 };
pub unsafe fn nvme_bar(map: &crate::uefi::MemoryMap) -> Option<u64> {
    let saved = in32(0xcf8);
    let id = read(NVME_ADDR, 0);
    let class = read(NVME_ADDR, 8) >> 8;
    let low = read(NVME_ADDR, 0x10);
    let high = read(NVME_ADDR, 0x14);
    out32(0xcf8, saved);
    if id != 0x0010_1b36 || class != 0x010802 || low & 7 != 4 { return None; }
    let base = (u64::from(high) << 32) | u64::from(low & !15);
    let end = base.checked_add(8192)?;
    if base == 0 || base & 4095 != 0 || end >= 1u64 << 47 { return None; }
    for i in 0..map.len() {
        let r = map.region(i)?;
        let r_end = r.pages.checked_mul(4096)?.checked_add(r.start)?;
        if r.pages != 0 && base < r_end && r.start < end && !matches!(r.kind, 0 | 11) { return None; }
    }
    Some(base)
}
unsafe fn nvme_config16(offset: u8, value: u16) {
    out32(0xcf8, NVME_ADDR.config(offset));
    let port = 0xcfc + u16::from(offset & 2);
    asm!("out dx, ax", in("dx") port, in("ax") value, options(nomem, nostack, preserves_flags));
}
// Disable MSI/MSI-X left by UEFI; INTx is disabled in PCI COMMAND.
unsafe fn nvme_disable_message_irqs() -> bool {
    if read(NVME_ADDR, 4) & (1 << 20) == 0 { return true; }
    let mut next = read(NVME_ADDR, 0x34) as u8 & !3;
    for _ in 0..48 {
        if next == 0 { return true; }
        if next < 0x40 || next > 0xfc { return false; }
        let cap = read(NVME_ADDR, next);
        let mask: u16 = match cap as u8 { 0x05 => 1, 0x11 => 1<<15, _ => 0 };
        if mask != 0 {
            nvme_config16(next+2, (cap >> 16) as u16 & !mask);
            if ((read(NVME_ADDR, next)>>16) as u16 & mask) != 0 { return false; }
        }
        next = (cap >> 8) as u8 & !3;
    }
    false
}
pub unsafe fn nvme_enable_dma(enable: bool) -> bool {
    let saved = in32(0xcf8);
    let command = read(NVME_ADDR, 4) as u16;
    let new = if enable { command | 0x406 } else { (command | 0x402) & !4 };
    // Command only, not the adjacent W1C status word.
    let irq_ok = !enable || nvme_disable_message_irqs();
    if irq_ok { nvme_config16(4, new); }
    let ok = irq_ok && read(NVME_ADDR, 4) as u16 & 0x406 == new & 0x406;
    out32(0xcf8, saved);
    ok
}

// Dedicated modern, non-VGA QEMU VirtIO GPU at 00:06.0.
const GPU_ADDR: Address = Address { bus: 0, slot: 6, function: 0 };
pub unsafe fn virtio_gpu_config() -> Option<[u8;256]> {
    let saved = in32(0xcf8);
    let mut bytes=[0u8;256];
    for i in 0..64 { bytes[i*4..i*4+4].copy_from_slice(&read(GPU_ADDR,(i*4) as u8).to_le_bytes()); }
    out32(0xcf8,saved);
    (bytes[0..4] == [0xf4,0x1a,0x50,0x10] && bytes[11] == 3 && bytes[14]&0x7f == 0).then_some(bytes)
}
unsafe fn gpu_config16(offset:u8,value:u16) {
    out32(0xcf8,GPU_ADDR.config(offset));
    asm!("out dx, ax",in("dx") 0xcfcu16+u16::from(offset&2),in("ax") value,options(nomem,nostack,preserves_flags));
}
/// Use only capability offsets validated by the VirtIO parser. Disable message
/// IRQs, keep INTx masked, and explicitly control bus mastering.
pub unsafe fn virtio_gpu_dma(enable:bool, msi:u8, msix:u8)->bool {
    let saved=in32(0xcf8);
    let mut ok=read(GPU_ADDR,0)==0x1050_1af4;
    if ok {
        for (off,mask) in [(msi,1u16),(msix,1u16<<15)] {
            if off!=0 {
                let c=(read(GPU_ADDR,off)>>16) as u16 & !mask;
                gpu_config16(off+2,c);
                ok &= (read(GPU_ADDR,off)>>16) as u16 & mask == 0;
            }
        }
        let old=read(GPU_ADDR,4) as u16;
        let new=(old|0x402)&!4 | if enable && ok {4} else {0};
        gpu_config16(4,new);
        ok &= read(GPU_ADDR,4) as u16 & 0x406 == new & 0x406;
    }
    out32(0xcf8,saved);ok
}
