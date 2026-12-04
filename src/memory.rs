//! Early physical frame reservation. No dereferencing physical addresses,
//! no reclamation, no heap, no virtual mapping, and only the boot CPU.
use crate::uefi::{MemoryMap, Region};
const PAGE: u64 = 4096;
const LOW_LIMIT: u64 = 0x10_0000;
const RUNTIME: u64 = 1 << 63;

fn bounds(r: Region) -> Option<(u64, u64)> {
    if r.kind != 7 || r.attributes & RUNTIME != 0 || r.pages == 0 { return None; }
    let end = r.start.checked_add(r.pages.checked_mul(PAGE)?)?;
    let start = r.start.max(LOW_LIMIT);
    if start >= end { return None; }
    Some((start, end))
}

pub struct EarlyAllocator<'a> {
    map: &'a MemoryMap,
    index: usize,
    cursor: u64,
    remaining: u64,
}
impl<'a> EarlyAllocator<'a> {
    pub fn new(map: &'a MemoryMap) -> Option<Self> {
        let mut remaining = 0u64;
        // Reject malformed or overlapping descriptors rather than risk reserving
        // firmware or device memory. This validation runs only once at boot.
        for i in 0..map.len() {
            let r = map.region(i)?;
            if r.pages == 0 { continue; }
            if r.start % PAGE != 0 { return None; }
            let end = r.start.checked_add(r.pages.checked_mul(PAGE)?)?;
            if let Some((lo, hi)) = bounds(r) {
                remaining = remaining.checked_add((hi - lo) / PAGE)?;
            }
            for j in 0..i {
                let other = map.region(j)?;
                if other.pages == 0 { continue; }
                let other_end = other.start.checked_add(other.pages.checked_mul(PAGE)?)?;
                if r.start < other_end && other.start < end { return None; }
            }
        }
        Some(Self { map, index: 0, cursor: 0, remaining })
    }
    pub fn remaining(&self) -> u64 { self.remaining }
    pub fn reserve(&mut self, pages: u64) -> Option<u64> {
        if pages == 0 { return None; }
        let bytes = pages.checked_mul(PAGE)?;
        // Search from the current cursor; do not mutate on failure. When
        // skipping a too-small region, retire its remainder conservatively.
        let mut discarded = 0u64;
        for i in self.index..self.map.len() {
            let Some((start, end)) = bounds(self.map.region(i)?) else { continue; };
            let lo = if i == self.index { start.max(self.cursor) } else { start };
            let available = (end - lo) / PAGE;
            if bytes <= end - lo {
                self.remaining = self.remaining.checked_sub(discarded.checked_add(pages)?)?;
                self.index = i;
                self.cursor = lo + bytes;
                return Some(lo);
            }
            discarded = discarded.checked_add(available)?;
        }
        None
    }
    /// Drain the unreserved suffix of this allocator, never exposing retired
    /// regions or earlier reservations (page tables, test pages, metadata).
    pub fn take_region(&mut self) -> Option<(u64, u64)> {
        while self.index < self.map.len() {
            let index = self.index;
            let cursor = self.cursor;
            self.index += 1;
            self.cursor = 0;
            let Some((start, end)) = bounds(self.map.region(index)?) else { continue; };
            let lo = start.max(cursor);
            if lo >= end { continue; }
            let pages = (end - lo) / PAGE;
            self.remaining = self.remaining.checked_sub(pages)?;
            return Some((lo, pages));
        }
        None
    }

}

pub fn self_test(a: &mut EarlyAllocator<'_>) -> bool {
    // These pages stay reserved; they are not yet mapped or touched.
    let initial = a.remaining();
    if a.reserve(0).is_some() || a.reserve(u64::MAX).is_some() || a.remaining() != initial { return false; }
    let Some(first) = a.reserve(1) else { return false; };
    let Some(second) = a.reserve(2) else { return false; };
    first >= LOW_LIMIT && second >= LOW_LIMIT && first % PAGE == 0 && second % PAGE == 0
        && (first + PAGE <= second || second + 2 * PAGE <= first)
        && initial.checked_sub(3).is_some_and(|n| a.remaining() <= n)
}
