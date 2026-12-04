//! Small explicit boot-CPU heap, backed by 16 reserved identity-mapped pages.
//! 64-byte units, first-fit, alignments up to 4096 bytes; no global allocator.
use core::ptr::{read_volatile, write_volatile};
use crate::{memory::EarlyAllocator, paging, serial};
const PAGE: u64 = 4096;
const PAGES: u64 = 16;
const UNIT: usize = 64;
const UNITS: usize = (PAGES * PAGE) as usize / UNIT;
pub struct Heap { base: usize, bits: [u64; UNITS / 64], used: usize }
// Private non-Copy ownership token. Caller must not retain pointers after free.
pub struct Block { start: usize, units: usize, base: usize }
impl Block { fn address(&self) -> usize { self.base + self.start * UNIT } }
impl Heap {
    pub unsafe fn new(a: &mut EarlyAllocator<'_>) -> Option<Self> {
        let base = a.reserve(PAGES)?;
        for i in 0..PAGES { if !paging::identity_writable(base + i * PAGE) { return None; } }
        Some(Self { base: base as usize, bits: [0; UNITS / 64], used: 0 })
    }
    pub fn base(&self) -> u64 { self.base as u64 }
    fn occupied(&self, i: usize) -> bool { self.bits[i / 64] & (1u64 << (i % 64)) != 0 }
    fn set(&mut self, i: usize, used: bool) {
        let bit = 1u64 << (i % 64);
        if used { self.bits[i / 64] |= bit; } else { self.bits[i / 64] &= !bit; }
    }
    fn allocate(&mut self, bytes: usize, alignment: usize) -> Option<Block> {
        if bytes == 0 || !alignment.is_power_of_two() || alignment > PAGE as usize { return None; }
        let units = bytes.checked_add(UNIT - 1)? / UNIT;
        if units > UNITS - self.used { return None; }
        let mut i = 0;
        while i <= UNITS - units {
            let address = self.base + i * UNIT;
            if address % alignment != 0 { i += 1; continue; }
            if let Some(busy) = (i..i + units).find(|&j| self.occupied(j)) { i = busy + 1; continue; }
            for j in i..i + units { self.set(j, true); }
            self.used += units;
            return Some(Block { start: i, units, base: self.base });
        }
        None
    }
    fn release(&mut self, block: Block) -> bool {
        if block.base != self.base || block.units == 0 || block.start >= UNITS || block.units > UNITS - block.start { return false; }
        let range = block.start..block.start + block.units;
        if !range.clone().all(|i| self.occupied(i)) { return false; }
        for i in range { self.set(i, false); }
        self.used -= block.units;
        true
    }
}
pub unsafe fn self_test(h: &mut Heap) -> bool {
    if h.allocate(0, 8).is_some() || h.allocate(1, 3).is_some() || h.allocate(usize::MAX, 8).is_some() { return false; }
    let Some(a) = h.allocate(17, 8) else { return false; };
    let Some(b) = h.allocate(513, 256) else { return false; };
    let Some(c) = h.allocate(4096, 4096) else { return false; };
    if a.address() % 8 != 0 || b.address() % 256 != 0 || c.address() % 4096 != 0 { return false; }
    if a.address() + 64 > b.address() || b.address() + 576 > c.address() { return false; }
    for (block, len, pattern) in [(&a, 17usize, 0x12u8), (&b, 513, 0x34), (&c, 4096, 0x56)] {
        for i in 0..len { write_volatile((block.address() + i) as *mut u8, pattern); }
    }
    for (block, len, pattern) in [(&a, 17usize, 0x12u8), (&b, 513, 0x34), (&c, 4096, 0x56)] {
        for i in 0..len { if read_volatile((block.address() + i) as *const u8) != pattern { return false; } }
    }
    serial::line("HEAP_ALIGNMENT_SELF_TEST_OK");
    let addr = a.address();
    if !h.release(a) { return false; }
    let Some(d) = h.allocate(17, 8) else { return false; };
    if d.address() != addr || !h.release(d) || !h.release(b) || !h.release(c) || h.used != 0 { return false; }
    serial::line("HEAP_REUSE_SELF_TEST_OK");
    let Some(full) = h.allocate(UNITS * UNIT, 4096) else { return false; };
    if h.allocate(1, 1).is_some() || !h.release(full) || h.used != 0 { return false; }
    let Some(again) = h.allocate(UNITS * UNIT, 4096) else { return false; };
    if !h.release(again) || h.used != 0 || h.bits.iter().any(|&v| v != 0) { return false; }
    serial::line("HEAP_EXHAUSTION_SELF_TEST_OK");
    true
}
