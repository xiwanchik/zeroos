//! QEMU Q35 ATA IDENTIFY and read-only DMA fixture, BSP before SMP.
//! No writes to disk, no reset, no NCQ, no ATAPI, no IOMMU support.
//! One dedicated reserved WB page remains reserved even if DMA times out.
use core::{arch::asm, ptr::{read_volatile, write_volatile}};
use crate::{block::{Backend, Device, Error, Geometry}, memory::EarlyAllocator, paging::{self, MmioPage}, pci, serial, timer, uefi::MemoryMap};

const PORT: usize = 0x100; // SATA port 0, private virtual boot disk
const CMD: usize = 0x18;
const ST: u32 = 1;
const FRE: u32 = 1 << 4;
const FR: u32 = 1 << 14;
const CR: u32 = 1 << 15;
const FB: u64 = 1024;
const TABLE: u64 = 1280;
const DATA: u64 = 2048;
const DATA_END: u64 = DATA + 512;
const GUARD: u8 = 0xa5;

struct Port<'a>(&'a MmioPage, usize);
impl Port<'_> {
    fn read(&self, offset: usize) -> u32 { self.0.read32(self.1 + offset).unwrap_or(u32::MAX) }
    unsafe fn write(&self, offset: usize, value: u32) { assert!(self.0.write32(self.1 + offset, value)); }
    unsafe fn wait_clear(&self, offset: usize, mask: u32) -> bool {
        let start = timer::tsc();
        let rate = timer::calibrated_tsc_rate();
        if rate == 0 { return false; }
        while timer::tsc().wrapping_sub(start) < rate.saturating_mul(2) {
            if self.read(offset) & mask == 0 { return true; }
            core::hint::spin_loop();
        }
        false
    }
    unsafe fn stop(&self) -> bool {
        self.write(CMD, self.read(CMD) & !ST);
        if !self.wait_clear(CMD, CR) { return false; }
        self.write(CMD, self.read(CMD) & !FRE);
        self.wait_clear(CMD, FR)
    }
}

unsafe fn store(base: u64, offset: u64, value: u32) {
    write_volatile((base + offset) as *mut u32, value);
}
unsafe fn load(base: u64, offset: u64) -> u32 {
    read_volatile((base + offset) as *const u32)
}
unsafe fn word(base: u64, index: u64) -> u16 {
    read_volatile((base + DATA + index * 2) as *const u16)
}

// The device reads command descriptors and writes only the received FIS,
// PRDBC and 512-byte data buffer. Slot zero, one PRD, H2D register FIS.
unsafe fn prepare(base: u64) {
    for i in 0..4096u64 { write_volatile((base + i) as *mut u8, 0); }
    for i in DATA..4096 { write_volatile((base + i) as *mut u8, GUARD); }
    store(base, 0, 5 | (1 << 16)); // CFL=5 dwords, W=0, PRDTL=1
    store(base, 8, (base + TABLE) as u32);
    store(base, 12, 0);
    store(base, TABLE, 0x00ec_8027); // FIS type 27h, C=1, IDENTIFY EC
    store(base, TABLE + 128, (base + DATA) as u32);
    store(base, TABLE + 132, 0);
    store(base, TABLE + 140, 511); // DBC is length minus one, IOC=0
    asm!("mfence", options(nostack, preserves_flags));
}

unsafe fn transfer(port: &Port<'_>, base: u64, bytes: u32) -> bool {
    if !port.wait_clear(0x20, 0x88) || port.read(0x34) != 0 || port.read(0x38) != 0 { return false; }
    port.write(0x10, u32::MAX); // PxIS W1C, this port only
    port.write(0x30, u32::MAX); // PxSERR W1C
    // Command list/FIS receive are active. Descriptor stores precede PxCI.
    asm!("mfence", options(nostack, preserves_flags));
    port.write(0x38, 1);
    let start = timer::tsc();
    let rate = timer::calibrated_tsc_rate();
    while timer::tsc().wrapping_sub(start) < rate.saturating_mul(3) {
        let irq = port.read(0x10);
        if irq & 0x7d00_0000 != 0 { return false; } // fatal interface/task-file/host errors
        if port.read(0x38) & 1 == 0 {
            asm!("mfence", options(nostack, preserves_flags));
            return port.read(0x20) & 0xa9 == 0 && port.read(0x34) == 0
                && load(base, 4) == bytes;
        }
        core::hint::spin_loop();
    }
    false
}

unsafe fn identify(page: &MmioPage, base: u64) -> bool {
    let Some(ghc) = page.read32(4) else { return false; };
    let Some(pi) = page.read32(12) else { return false; };
    // AHCI enabled, global interrupt delivery disabled, no reset in progress.
    if ghc & 0x8000_0003 != 0x8000_0000 || pi & 1 == 0 { return false; }
    // BOH is a later AHCI feature. Refuse ownership when BIOS still owns it.
    if page.read32(0x24).unwrap_or(1) & 1 != 0
        && page.read32(0x28).unwrap_or(u32::MAX) & 0x11 != 0 { return false; }
    let p = Port(page, PORT);
    for (name, value) in [("CMD",p.read(CMD)),("TFD",p.read(0x20)),("SIG",p.read(0x24)),("SSTS",p.read(0x28)),("SACT",p.read(0x34)),("CI",p.read(0x38))] {
        serial::write("AHCI IDENTIFY INITIAL "); serial::write(name); serial::write(": "); serial::number(value as u64); serial::line("");
    }
    if p.read(0x24) != 0x0000_0101 || p.read(0x28) & 0xf0f != 0x103
        || p.read(0x34) != 0 || p.read(0x38) != 0 || !p.wait_clear(0x20, 0x88) { return false; }
    serial::line("AHCI_IDENTIFY_TARGET_SELF_TEST_OK");
    // Never rebase a running command or FIS engine.
    let original = [p.read(0), p.read(4), p.read(8), p.read(12)];
    p.write(0x14, 0); // PxIE: polling only
    if !p.stop() { serial::line("AHCI IDENTIFY: initial stop timeout"); return false; }
    serial::line("AHCI_IDENTIFY_STOP_SELF_TEST_OK");
    prepare(base);
    p.write(0, base as u32); p.write(4, 0);
    p.write(8, (base + FB) as u32); p.write(12, 0);
    let configured = p.read(0) == base as u32 && p.read(4) == 0
        && p.read(8) == (base + FB) as u32 && p.read(12) == 0;
    let mut transferred = false;
    if configured {
        serial::line("AHCI_IDENTIFY_DMA_SETUP_SELF_TEST_OK");
        p.write(CMD, p.read(CMD) | FRE);
        p.write(CMD, p.read(CMD) | ST);
        transferred = transfer(&p, base, 512);
    }
    // Stop both engines before inspecting/reusing memory or restoring bases.
    // On failure keep the reserved DMA page forever and halt the kernel.
    serial::write("AHCI IDENTIFY IS: "); serial::number(p.read(0x10) as u64); serial::line("");
    let stopped = p.stop();
    let idle = stopped && p.read(0x34) == 0 && p.read(0x38) == 0;
    if idle {
        p.write(0, original[0]); p.write(4, original[1]);
        p.write(8, original[2]); p.write(12, original[3]);
        p.write(0x10, u32::MAX);
        p.write(0x30, u32::MAX);
        // Leave engines and PxIE disabled; do not restart retired firmware DMA.
        if !page.write32(8, 1) { return false; } // HBA IS, W1C port 0
    }
    serial::write("AHCI IDENTIFY PRDBC: "); serial::number(load(base,4) as u64); serial::line("");
    serial::write("AHCI IDENTIFY TFD: "); serial::number(p.read(0x20) as u64); serial::line("");
    if !idle || !configured || !transferred { serial::line("AHCI IDENTIFY: transfer/cleanup failed"); return false; }
    serial::line("AHCI_IDENTIFY_DMA_STOP_SELF_TEST_OK");
    if (DATA_END..4096).any(|i| read_volatile((base + i) as *const u8) != GUARD) { return false; }
    serial::line("AHCI_IDENTIFY_BUFFER_SELF_TEST_OK");
    let features = word(base, 83);
    let lba48 = features & 0xc400 == 0x4400;
    let sectors = if lba48 {
        (0..4).fold(0u64, |v, i| v | (u64::from(word(base, 100+i)) << (16*i)))
    } else { u64::from(word(base, 60)) | (u64::from(word(base,61)) << 16) };
    let mut model = [0u8;40];
    for i in 0..20usize {
        let w = word(base,27+i as u64).to_be_bytes();
        model[2*i..2*i+2].copy_from_slice(&w);
    }
    let end = model.iter().rposition(|&b| b != b' ').map_or(0, |i| i+1);
    if end == 0 || !model[..end].iter().all(|b| (0x20..=0x7e).contains(b))
        || sectors == 0 || word(base, 49) & (1<<9) == 0 || word(base,0) & 0x8000 != 0 { return false; }
    let size_word = word(base,106);
    let sector_bytes = if size_word & 0xd000 == 0x5000 {
        (u64::from(word(base,117)) | (u64::from(word(base,118)) << 16)) * 2
    } else { 512 };
    let Some(capacity) = sectors.checked_mul(sector_bytes) else { return false; };
    if sector_bytes < 512 || !sector_bytes.is_power_of_two() { return false; }
    serial::write("AHCI IDENTIFY MODEL: "); for &b in &model[..end] { serial::write_byte(b); } serial::line("");
    serial::write("AHCI IDENTIFY SECTORS: "); serial::number(sectors); serial::line("");
    serial::write("AHCI IDENTIFY SECTOR BYTES: "); serial::number(sector_bytes); serial::line("");
    serial::write("AHCI IDENTIFY CAPACITY BYTES: "); serial::number(capacity); serial::line("");
    serial::write("AHCI IDENTIFY LBA48: "); serial::number(lba48 as u64); serial::line("");
    serial::line("AHCI_IDENTIFY_DATA_SELF_TEST_OK");
    true
}

pub unsafe fn self_test(map: &MemoryMap, allocator: &mut EarlyAllocator<'_>) -> bool {
    let Some(bar) = pci::ahci_dma_bar(map) else { return false; };
    let Some(base) = allocator.reserve(1) else { return false; };
    if !paging::dma_identity_page(base) { return false; }
    serial::line("AHCI_IDENTIFY_DMA_FRAME_SELF_TEST_OK");
    paging::with_mmio_write_page(bar, |page| identify(page,base))
}

// Dedicated 4 MiB raw fixture on Q35 SATA port 1; never target a host disk.
const FIXTURE_SECTORS: u64 = 8192;
const FIXTURE_PORT: usize = PORT + 0x80;

fn fixture_byte(lba: u64, offset: u64) -> u8 {
    (lba * 31 + offset * 17 + (offset >> 8) * 13) as u8
}

// Called only with both engines stopped and CI/SACT empty.
unsafe fn prepare_read(base: u64, lba: u64, count: u32) -> bool {
    if count == 0 || count > 2 || lba >= FIXTURE_SECTORS
        || u64::from(count) > FIXTURE_SECTORS - lba { return false; }
    prepare(base);
    store(base, TABLE, 0x0025_8027); // READ DMA EXT, H2D command FIS
    store(base, TABLE + 4, (lba as u32 & 0x00ff_ffff) | 0x4000_0000);
    store(base, TABLE + 8, (lba >> 24) as u32 & 0x00ff_ffff);
    store(base, TABLE + 12, count); // 16-bit count, ICC/control zero
    store(base, TABLE + 140, count * 512 - 1);
    asm!("mfence", options(nostack, preserves_flags));
    true
}

unsafe fn fixture_command(p: &Port<'_>, base: u64, bytes: u32) -> bool {
    // Descriptors already prepared; keep PxIE zero and poll CI.
    p.write(CMD, p.read(CMD) | FRE);
    p.write(CMD, p.read(CMD) | ST);
    let transferred = transfer(p, base, bytes);
    let stopped = p.stop();
    if !stopped || p.read(0x34) != 0 || p.read(0x38) != 0 {
        serial::line("AHCI READ: DMA did not stop");
        return false;
    }
    if !transferred { serial::line("AHCI READ: command failed"); return false; }
    // After both engines stopped, inspect the buffer and the unused tail.
    (DATA + u64::from(bytes)..4096).all(|i| read_volatile((base+i) as *const u8) == GUARD)
}

unsafe fn fixture_sequence(p: &Port<'_>, base: u64) -> bool {
    prepare(base);
    if !fixture_command(p, base, 512) { return false; }
    let sectors = (0..4).fold(0u64, |v,i| v | (u64::from(word(base,100+i)) << (16*i)));
    // Confirm capacity, LBA48, DMA and a 512-byte logical sector before reads.
    let size_word = word(base,106);
    let sector_bytes = if size_word & 0xd000 == 0x5000 {
        (u64::from(word(base,117)) | (u64::from(word(base,118)) << 16)) * 2
    } else { 512 };
    if word(base,83) & 0xc400 != 0x4400 || word(base,49) & 0x300 != 0x300
        || sectors != FIXTURE_SECTORS || sector_bytes != 512 { return false; }
    serial::line("AHCI_READ_FIXTURE_SELF_TEST_OK");
    let mut total = 0u64;
    for (lba,count) in [(7u64,1u32),(23,2),(7,1)] {
        if !prepare_read(base,lba,count) || !fixture_command(p,base,count*512) { return false; }
        let mut hash = 2166136261u32;
        for i in 0..u64::from(count)*512 {
            let b = read_volatile((base + DATA + i) as *const u8);
            if b != fixture_byte(lba+i/512,i%512) { return false; }
            hash = (hash ^ u32::from(b)).wrapping_mul(16777619);
        }
        serial::write("AHCI READ LBA: "); serial::number(lba);
        serial::write(" COUNT: "); serial::number(u64::from(count));
        serial::write(" PRDBC: "); serial::number(u64::from(load(base,4)));
        serial::write(" FNV32: "); serial::number(u64::from(hash)); serial::line("");
        total += u64::from(count)*512;
    }
    serial::write("AHCI READ TOTAL BYTES: "); serial::number(total); serial::line("");
    serial::line("AHCI_READ_CONTENT_SELF_TEST_OK");
    serial::line("AHCI_READ_REUSE_SELF_TEST_OK");
    serial::line("AHCI_READ_GUARD_SELF_TEST_OK");
    block_self_test(p, base, sectors)
}

unsafe fn read_fixture(page: &MmioPage, base: u64) -> bool {
    if page.read32(4).unwrap_or(u32::MAX) & 0x8000_0003 != 0x8000_0000
        || page.read32(12).unwrap_or(0) & 2 == 0 { return false; }
    if page.read32(0x24).unwrap_or(1) & 1 != 0
        && page.read32(0x28).unwrap_or(u32::MAX) & 0x11 != 0 { return false; }
    let p = Port(page,FIXTURE_PORT);
    if p.read(0x24) != 0x101 || p.read(0x28) & 0xf0f != 0x103
        || p.read(0x34) != 0 || p.read(0x38) != 0 || !p.wait_clear(0x20,0x88) { return false; }
    let original = [p.read(0),p.read(4),p.read(8),p.read(12)];
    p.write(0x14,0);
    if !p.stop() { return false; }
    p.write(0,base as u32); p.write(4,0);
    p.write(8,(base+FB) as u32); p.write(12,0);
    let configured = p.read(0) == base as u32 && p.read(4) == 0
        && p.read(8) == (base+FB) as u32 && p.read(12) == 0;
    let passed = configured && fixture_sequence(&p,base);
    // Never reclaim reserved DMA memory, even on failure. Do not restart firmware engines.
    if !p.stop() || p.read(0x34) != 0 || p.read(0x38) != 0 { return false; }
    p.write(0,original[0]); p.write(4,original[1]);
    p.write(8,original[2]); p.write(12,original[3]);
    p.write(0x10,u32::MAX); p.write(0x30,u32::MAX);
    if !page.write32(8,2) || !passed { return false; }
    serial::line("AHCI_READ_DMA_STOP_SELF_TEST_OK");
    true
}

pub unsafe fn read_self_test(map: &MemoryMap, allocator: &mut EarlyAllocator<'_>) -> bool {
    let Some(bar) = pci::ahci_dma_bar(map) else { return false; };
    let Some(base) = allocator.reserve(1) else { return false; };
    if !paging::dma_identity_page(base) { return false; }
    serial::line("AHCI_READ_DMA_FRAME_SELF_TEST_OK");
    paging::with_mmio_write_page(bar, |page| read_fixture(page,base))
}

// Adapter borrows the configured port and reserved DMA page exclusively in the
// bounded BSP test. No raw device addresses or DMA buffers escape to callers.
struct AhciBlock<'a, 'b> {
    port: &'a Port<'b>, base: u64, sectors: u64, commands: u64, failed: bool,
}
impl Backend for AhciBlock<'_, '_> {
    fn geometry(&self) -> Geometry { Geometry { blocks: self.sectors, block_bytes: 512, max_transfer: 2 } }
    fn read_raw(&mut self, lba: u64, count: u32, dst: &mut [u8]) -> Result<(), Error> {
        if self.failed { return Err(Error::Io); }
        if count == 0 || count > 2 || lba >= self.sectors || u64::from(count) > self.sectors-lba { return Err(Error::Range); }
        if dst.len() != count as usize * 512 { return Err(Error::Buffer); }
        unsafe {
            if !prepare_read(self.base, lba, count) { return Err(Error::Range); }
            self.commands += 1;
            if !fixture_command(self.port, self.base, count*512) {
                self.failed = true;
                return Err(Error::Io);
            }
            for (i,b) in dst.iter_mut().enumerate() {
                *b = read_volatile((self.base + DATA + i as u64) as *const u8);
            }
        }
        Ok(())
    }
}

fn block_self_test(port: &Port<'_>, base: u64, sectors: u64) -> bool {
    let Ok(mut disk) = Device::new(AhciBlock {port, base, sectors, commands:0, failed:false}) else { return false; };
    let g = disk.geometry();
    let Ok(cap) = disk.capacity() else { return false; };
    if g.blocks != 8192 || g.block_bytes != 512 || g.max_transfer != 2 || cap != 4194304 { return false; }
    serial::line("BLOCK_GEOMETRY_SELF_TEST_OK");
    let mut buffer = [0u8;1024];
    let mut scratch = [0u8;512];
    if disk.read_blocks(23,2,&mut buffer).is_err() || !buffer.iter().enumerate().all(|(i,&b)| b == fixture_byte(23+i as u64/512,i as u64%512)) { return false; }
    serial::line("BLOCK_ALIGNED_SELF_TEST_OK");
    let mut batch = [0xa5u8;1536];
    if disk.read_at(23*512,&mut batch,&mut scratch).is_err()
        || batch[..1024] != buffer[..] || batch[1024..].iter().any(|&b|b!=0) { return false; }
    serial::line("BLOCK_CHUNKING_SELF_TEST_OK");
    let offset = 23*512+500;
    if disk.read_at(offset,&mut buffer[..40],&mut scratch).is_err() || !buffer[..40].iter().enumerate().all(|(i,&b)| { let pos=offset+i as u64; b==fixture_byte(pos/512,pos%512) }) { return false; }
    serial::line("BLOCK_UNALIGNED_SELF_TEST_OK");
    buffer[..16].fill(0xa5);
    if disk.read_at(cap-16,&mut buffer[..16],&mut scratch).is_err() || buffer[..16].iter().any(|&b| b!=0) { return false; }
    serial::line("BLOCK_LAST_SECTOR_SELF_TEST_OK");
    buffer.fill(0x5a);
    let rejected = [
        disk.read_blocks(0,0,&mut [] ) == Err(Error::Range),
        disk.read_blocks(8192,1,&mut buffer[..512]) == Err(Error::Range),
        disk.read_blocks(u64::MAX,1,&mut buffer[..512]) == Err(Error::Range),
        disk.read_blocks(8191,2,&mut buffer) == Err(Error::Range),
        disk.read_blocks(0,3,&mut buffer) == Err(Error::TransferLimit),
        disk.read_blocks(0,1,&mut buffer[..511]) == Err(Error::Buffer),
        disk.read_at(cap-1,&mut buffer[..2],&mut scratch) == Err(Error::Range),
        disk.read_at(u64::MAX,&mut buffer[..1],&mut scratch) == Err(Error::Range),
        disk.read_at(1,&mut buffer[..1],&mut scratch[..511]) == Err(Error::Buffer),
    ];
    if !rejected.iter().all(|&ok|ok) || buffer.iter().any(|&b|b!=0x5a) || disk.read_at(cap,&mut [],&mut scratch).is_err() { return false; }
    let backend = disk.into_inner();
    if backend.commands != 6 || backend.failed { return false; }
    serial::line("BLOCK REJECTED REQUESTS: 9");
    serial::line("BLOCK BACKEND READ COMMANDS: 6");
    serial::line("BLOCK DELIVERED BYTES: 2616");
    serial::line("BLOCK_BOUNDS_SELF_TEST_OK");
    serial::line("BLOCK_SELF_TEST_OK");
    true
}
