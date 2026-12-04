//! BSP-only reclaimable physical frames. Bitmap is stored in reserved RAM.
//! No firmware/loader reclamation, SMP, physical mapping or contiguous runs.
use core::ptr::{read_volatile, write_volatile};
use crate::{memory::EarlyAllocator, paging, serial};

const PAGE: u64 = 4096;
const MAX_REGIONS: usize = 256;

#[derive(Clone, Copy)]
struct Range { base: u64, pages: u64, first: u64 }
const EMPTY: Range = Range { base: 0, pages: 0, first: 0 };

pub struct Frames {
    ranges: [Range; MAX_REGIONS],
    count: usize,
    bitmap: *mut u64,
    total: u64,
    free: u64,
    hint: u64,
}
impl Frames {
    /// Caller must be the boot CPU, with interrupts off and inherited identity
    /// mappings active. Reserved bitmap frames must never be returned to pool.
    pub unsafe fn new(early: &mut EarlyAllocator<'_>) -> Option<Self> {
        let capacity = early.remaining();
        let bytes = capacity.checked_add(63)?.checked_div(64)?.checked_mul(8)?;
        let pages = bytes.checked_add(PAGE - 1)? / PAGE;
        let base = early.reserve(pages)?;
        for i in 0..pages {
            if !paging::identity_writable(base + i * PAGE) { return None; }
        }
        let bitmap = base as *mut u64;
        for i in 0..(pages * PAGE / 8) { write_volatile(bitmap.add(i as usize), 0); }
        let expected = early.remaining();
        let mut result = Self { ranges: [EMPTY; MAX_REGIONS], count: 0, bitmap, total: 0, free: 0, hint: 0 };
        while let Some((base, pages)) = early.take_region() {
            if result.count == MAX_REGIONS { return None; }
            result.ranges[result.count] = Range { base, pages, first: result.total };
            result.count += 1;
            result.total = result.total.checked_add(pages)?;
        }
        if result.total != expected || early.remaining() != 0 || result.total == 0 { return None; }
        result.free = result.total;
        Some(result)
    }
    pub fn remaining(&self) -> u64 { self.free }
    // Diagnostic: independently count occupied bits, including the final partial word.
    pub(crate) fn audit_allocated(&self) -> Option<u64> {
        let mut used = 0u64;
        for w in 0..(self.total + 63) / 64 {
            let bits = self.word(w);
            let valid = self.total - w * 64;
            if valid < 64 && bits >> valid != 0 { return None; }
            used += bits.count_ones() as u64;
        }
        if used.checked_add(self.free) == Some(self.total) { Some(used) } else { None }
    }
    fn index(&self, address: u64) -> Option<u64> {
        if address % PAGE != 0 { return None; }
        for r in &self.ranges[..self.count] {
            if let Some(delta) = address.checked_sub(r.base) {
                if delta / PAGE < r.pages { return Some(r.first + delta / PAGE); }
            }
        }
        None
    }
    fn address(&self, index: u64) -> Option<u64> {
        for r in &self.ranges[..self.count] {
            if let Some(delta) = index.checked_sub(r.first) {
                if delta < r.pages { return Some(r.base + delta * PAGE); }
            }
        }
        None
    }
    fn word(&self, index: u64) -> u64 { unsafe { read_volatile(self.bitmap.add(index as usize)) } }
    fn put_word(&mut self, index: u64, value: u64) { unsafe { write_volatile(self.bitmap.add(index as usize), value); } }
    pub fn allocate(&mut self) -> Option<u64> {
        if self.free == 0 { return None; }
        // Scan words from the hint, skipping 64 occupied frames per iteration.
        let words = (self.total + 63) / 64;
        for delta in 0..words {
            let w = (self.hint + delta) % words;
            let old = self.word(w);
            let mut available = !old;
            let valid = self.total - w * 64;
            if valid < 64 { available &= (1u64 << valid) - 1; }
            if available == 0 { continue; }
            let bit = available.trailing_zeros() as u64;
            let address = self.address(w * 64 + bit)?;
            self.put_word(w, old | (1 << bit));
            self.free -= 1;
            self.hint = w;
            return Some(address);
        }
        None
    }
    /// Caller must own the frame and remove all live references/mappings first.
    /// Rejects unaligned, reserved, never-allocated and already-freed addresses.
    pub unsafe fn release(&mut self, address: u64) -> bool {
        let Some(index) = self.index(address) else { return false; };
        let w = index / 64;
        let bit = 1u64 << (index % 64);
        let old = self.word(w);
        if old & bit == 0 { return false; }
        self.put_word(w, old & !bit);
        self.free += 1;
        self.hint = w;
        true
    }
}

pub unsafe fn self_test(a: &mut Frames, reserved: u64) -> bool {
    let before = a.remaining();
    if a.release(0) || a.release(reserved) { return false; }
    let mut frames = [0u64; 70]; // crosses at least one bitmap-word boundary
    for i in 0..frames.len() {
        let Some(p) = a.allocate() else { return false; };
        if frames[..i].contains(&p) || p % PAGE != 0 || !paging::identity_writable(p) { return false; }
        frames[i] = p;
        write_volatile(p as *mut u64, i as u64 ^ 0x5a45_524f_4f53_3036);
    }
    if a.remaining() != before - 70 { return false; }
    for (i, &p) in frames.iter().enumerate() {
        if read_volatile(p as *const u64) != (i as u64 ^ 0x5a45_524f_4f53_3036) { return false; }
    }
    if a.release(frames[0] + 1) || !a.release(frames[0]) || a.release(frames[0]) { return false; }
    if a.allocate() != Some(frames[0]) { return false; }
    serial::line("FRAME_REUSE_SELF_TEST_OK");
    for p in frames { if !a.release(p) { return false; } }
    if a.remaining() != before { return false; }
    serial::line("FRAME_ACCOUNTING_SELF_TEST_OK");
    true
}
