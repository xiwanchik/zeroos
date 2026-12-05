//! Transitional four-level paging on the boot CPU (interrupts off).
//! Own PML4 and one private subtree; inherited firmware mappings are retained.
//! One controlled SMP remap; no reclamation, user spaces or arbitrary mapping yet.
use core::{arch::asm, ptr::{read_volatile, write_volatile}, sync::atomic::{AtomicU64, Ordering}};

static SHARED_VA: AtomicU64 = AtomicU64::new(0);
static SHARED_PA: AtomicU64 = AtomicU64::new(0);
static REMAP_PTE: AtomicU64 = AtomicU64::new(0);
static REMAP_OLD: AtomicU64 = AtomicU64::new(0);
static REMAP_NEW: AtomicU64 = AtomicU64::new(0);
use crate::{memory::EarlyAllocator, serial};

const ADDR: u64 = 0x000f_ffff_ffff_f000;
const PRESENT: u64 = 1;
const WRITE: u64 = 2;
const HUGE: u64 = 1 << 7;
const NX: u64 = 1 << 63;
const CACHE: u64 = (1 << 3) | (1 << 4);

unsafe fn get(table: u64, index: usize) -> u64 {
    read_volatile((table as *const u64).add(index))
}
unsafe fn put(table: u64, index: usize, entry: u64) {
    write_volatile((table as *mut u64).add(index), entry);
}

/// Walk inherited identity-accessible tables. Return physical address, effective
/// writable flag and leaf PAT/PWT/PCD encoded for a 4 KiB PTE.
unsafe fn translate(root: u64, va: u64) -> Option<(u64, bool, u64)> {
    let mut table = root;
    let mut writable = true;
    for shift in [39u32, 30, 21, 12] {
        let entry = get(table, ((va >> shift) & 511) as usize);
        if entry & PRESENT == 0 { return None; }
        writable &= entry & WRITE != 0;
        if shift == 12 || ((shift == 30 || shift == 21) && entry & HUGE != 0) {
            let offset = (1u64 << shift) - 1;
            let pat = if shift == 12 { entry & HUGE } else { (entry >> 5) & HUGE };
            return Some(((entry & ADDR & !offset) | (va & offset), writable, (entry & CACHE) | pat));
        }
        if shift == 39 && entry & HUGE != 0 { return None; }
        table = entry & ADDR;
        if table == 0 { return None; }
    }
    None
}

unsafe fn flush(va: u64) {
    asm!("invlpg [{}]", in(reg) va, options(nostack, preserves_flags));
}

/// Must run after ExitBootServices and CPU table init, with interrupts disabled.
/// Assumes ordinary x64 UEFI identity-accessible page tables (QEMU/OVMF).
/// Keep firmware tables reserved: the new root shares their lower-level entries.
pub unsafe fn init(a: &mut EarlyAllocator<'_>) -> bool {
    let (cr3, cr4): (u64, u64);
    asm!("mov {}, cr3", "mov {}, cr4", out(reg) cr3, out(reg) cr4,
        options(nostack, preserves_flags));
    // Do not change paging mode or PCID on the fly. Fail on unsupported modes.
    if cr4 & ((1 << 12) | (1 << 17)) != 0 {
        serial::line("VMM: LA57/PCID unsupported in this early stage"); return false;
    }
    let old = cr3 & ADDR;
    if old == 0 { return false; }
    // Choose an absent lower-half PML4 entry. Never overwrite an existing mapping.
    let Some(slot) = (128usize..256).rev().find(|&i| get(old, i) == 0) else {
        serial::line("VMM: no empty PML4 slot"); return false;
    };
    let va = (slot as u64) << 39;
    let mut pages = [0u64; 6];
    let mut cache = [0u64; 6];
    for i in 0..pages.len() {
        let Some(p) = a.reserve(1) else { return false; };
        // Validate firmware mappings before any writes to conventional RAM.
        if p & !ADDR != 0 || p >= (1 << 47) || p == old { return false; }
        let Some((physical, writable, flags)) = translate(old, p) else { return false; };
        if physical != p || !writable { return false; }
        // Keep paging-structure frames in ordinary WB/PAT-index-zero memory.
        if i < 4 && flags != 0 { return false; }
        pages[i] = p;
        cache[i] = flags;
    }
    let [root, pdpt, pd, pt, data1, data2] = pages;
    // Initialize every entry, then copy existing mappings verbatim into our root.
    for i in 0..512 {
        put(root, i, get(old, i));
        put(pdpt, i, 0); put(pd, i, 0); put(pt, i, 0);
        put(data1, i, 0); put(data2, i, 0);
    }
    let (efer_lo, efer_hi): (u32, u32);
    asm!("rdmsr", in("ecx") 0xc0000080u32, out("eax") efer_lo, out("edx") efer_hi,
        options(nostack, preserves_flags));
    let _ = efer_hi;
    let nx = if efer_lo & (1 << 11) != 0 { NX } else { 0 };
    let flags = PRESENT | WRITE;
    put(root, slot, pdpt | flags);
    put(pdpt, 0, pd | flags);
    put(pd, 0, pt | flags);
    put(pt, 0, data1 | flags | cache[4] | nx);
    if translate(root, va).map(|t| t.0) != Some(data1) { return false; }
    // All inherited mappings remain present, including the current code/stack,
    // IDT, memory map and framebuffer. Preserve CR3 PWT/PCD.
    asm!("mov cr3, {}", in(reg) root | (cr3 & CACHE), options(nostack, preserves_flags));
    let actual: u64;
    asm!("mov {}, cr3", out(reg) actual, options(nostack, preserves_flags));
    if actual & ADDR != root { return false; }
    serial::line("VMM_CR3_SELF_TEST_OK");
    let alias = va as *mut u64;
    let p1 = data1 as *mut u64;
    let p2 = data2 as *mut u64;
    const A: u64 = 0x5a45_524f_4f53_3034;
    const B: u64 = 0xabcd_1234_5678_90ef;
    write_volatile(p1, A);
    if read_volatile(alias) != A { return false; }
    write_volatile(alias, B);
    if read_volatile(p1) != B { return false; }
    serial::line("VMM_ALIAS_SELF_TEST_OK");
    write_volatile(p2, A);
    put(pt, 0, data2 | flags | cache[5] | nx);
    flush(va);
    if translate(root, va).map(|t| t.0) != Some(data2) || read_volatile(alias) != A { return false; }
    write_volatile(alias, !A);
    if read_volatile(p2) != !A || read_volatile(p1) != B { return false; }
    serial::line("VMM_REMAP_SELF_TEST_OK");
    put(pt, 0, 0);
    flush(va);
    if translate(root, va).is_some() { return false; }
    // No deliberately faulting access here; page fault recovery is future work.
    serial::line("VMM_UNMAP_WALK_SELF_TEST_OK");
    // Reserve the already-owned second page permanently as the SMP test alias.
    // Publish only after the mapping exists; no page-table changes during AP use.
    for i in 0..512 { put(data2, i, 0); }
    put(pt, 0, data2 | flags | cache[5] | nx);
    flush(va);
    if translate(root, va).map(|t| t.0) != Some(data2) { return false; }
    // A second alias initially maps data1. Both frames remain reserved.
    // The SMP test uses words starting at 128, disjoint from the first alias.
    put(pt, 1, data1 | flags | cache[4] | nx);
    flush(va + 4096);
    REMAP_PTE.store(pt + 8, Ordering::Relaxed);
    REMAP_OLD.store(data1, Ordering::Relaxed);
    REMAP_NEW.store(data2 | flags | cache[5] | nx, Ordering::Relaxed);
    SHARED_PA.store(data2, Ordering::Relaxed);
    SHARED_VA.store(va, Ordering::Release);
    true
}

/// Validate a firmware identity mapping before MMIO access; does not change PAT/MTRR.
pub unsafe fn identity_writable(address: u64) -> bool {
    let cr3: u64;
    asm!("mov {}, cr3", out(reg) cr3, options(nostack, preserves_flags));
    matches!(translate(cr3 & ADDR, address), Some((p, true, _)) if p == address)
}

/// Both addresses refer to the same reserved page; neither will be reclaimed.
pub fn shared_test_page() -> Option<(u64, u64)> {
    let va = SHARED_VA.load(Ordering::Acquire);
    let pa = SHARED_PA.load(Ordering::Relaxed);
    (va != 0 && pa != 0 && va != pa).then_some((va, pa))
}

/// Returns (test alias, original physical frame, replacement physical frame).
pub fn shootdown_page() -> Option<(u64, u64, u64)> {
    let (va, _) = shared_test_page()?;
    let old = REMAP_OLD.load(Ordering::Relaxed);
    let new = REMAP_NEW.load(Ordering::Relaxed) & ADDR;
    (old != 0 && new != 0 && old != new).then_some((va + 4096, old, new))
}

/// BSP-only, one-shot. Caller guarantees all APs have stopped accessing alias
/// and will invalidate locally before accessing it again. Never reclaim frames.
pub unsafe fn remap_shootdown_page() -> bool {
    let Some((va, old, new)) = shootdown_page() else { return false; };
    let pte = REMAP_PTE.load(Ordering::Relaxed);
    if pte == 0 || read_volatile(pte as *const u64) & ADDR != old { return false; }
    write_volatile(pte as *mut u64, REMAP_NEW.load(Ordering::Relaxed));
    flush(va);
    translate(current_cr3() & ADDR, va).map(|t| t.0) == Some(new)
}

/// Invalidate on the calling processor only, before any new alias access.
pub unsafe fn invalidate_local(va: u64) { flush(va); }

pub unsafe fn current_cr3() -> u64 {
    let v: u64;
    asm!("mov {}, cr3", out(reg) v, options(nostack, preserves_flags));
    v
}

pub unsafe fn read_msr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi,
        options(nostack, preserves_flags));
    (hi as u64) << 32 | lo as u64
}

/// Capture the boot CPU's paging settings. APs initially run on their own low root.
pub unsafe fn paging_policy() -> u64 {
    let cr0: u64;
    asm!("mov {}, cr0", out(reg) cr0, options(nostack, preserves_flags));
    (cr0 & (1 << 16)) | (read_msr(0xc0000080) & (1 << 11))
}

/// Adopt the shared root permanently with compatible NX and write-protect policy.
/// QEMU homogeneous CPUs only; refuse differing PAT rather than changing cache types.
/// The AP is already executing kernel code with its own GDT/IDT/TSS and stack.
pub unsafe fn adopt_shared_root(root: u64, pat: u64, policy: u64) -> bool {
    let cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack, preserves_flags));
    if root & ADDR == 0 || cr4 & ((1 << 12) | (1 << 17)) != 0
        || read_msr(0x277) != pat { return false; }
    let mut efer = read_msr(0xc0000080);
    efer = (efer & !(1 << 11)) | (policy & (1 << 11));
    if policy & (1 << 11) != 0 && core::arch::x86_64::__cpuid(0x80000001).edx & (1 << 20) == 0 { return false; }
    asm!("wrmsr", in("ecx") 0xc0000080u32, in("eax") efer as u32, in("edx") (efer >> 32) as u32, options(nostack, preserves_flags));
    let cr0: u64;
    asm!("mov {}, cr0", out(reg) cr0, options(nostack, preserves_flags));
    let new_cr0 = (cr0 & !(1 << 16)) | (policy & (1 << 16));
    asm!("mov cr0, {}", in(reg) new_cr0, options(nostack, preserves_flags));
    asm!("mov cr3, {}", in(reg) root, options(nostack, preserves_flags));
    current_cr3() == root && paging_policy() == policy
}

/// A private BSP test root. All inherited regions are supervisor-only at PML4.
/// The user subtree contains only a read-only executable page and a writable
/// stack (NX when enabled); a guard page separates them. Frames stay reserved.
pub struct UserSpace {
    pub pages: [u64; 6],
    pub extra: [u64; 16], // user pages 16..32; zero means absent
    pub root: u64,
    pub code: u64,
    pub code_phys: u64,
    pub stack_top: u64,
    pub stack_phys: u64,
    pub nx: bool,
}
pub unsafe fn user_space(a: &mut EarlyAllocator<'_>, payload: &[u8]) -> Option<UserSpace> {
    let mut pages = [0u64; 6];
    for p in &mut pages { *p = a.reserve(1)?; }
    build_user_space(pages, payload, None)
}

/// Reclaimable address space; all six frames are owned by this process.
/// BSP only, with the kernel root active and no live user translations.
pub unsafe fn process_space(a: &mut crate::allocator::Frames, payload: &[u8]) -> Option<UserSpace> {
    process_space_at(a, payload, None)
}

pub unsafe fn process_space_at(a: &mut crate::allocator::Frames, payload: &[u8], slot: Option<usize>) -> Option<UserSpace> {
    let mut pages = [0u64; 6];
    for i in 0..pages.len() {
        let Some(p) = a.allocate() else {
            for &p in &pages[..i] { let _ = a.release(p); }
            return None;
        };
        pages[i] = p;
    }
    match build_user_space(pages, payload, slot) {
        Some(space) => Some(space),
        None => { for p in pages { let _ = a.release(p); } None }
    }
}

unsafe fn build_user_space(pages: [u64; 6], payload: &[u8], slot: Option<usize>) -> Option<UserSpace> {
    if payload.is_empty() || payload.len() > 4096 { return None; }
    let old = current_cr3();
    let slot = match slot {
        Some(i) if (128..256).contains(&i) && get(old & ADDR, i) == 0 => i,
        Some(_) => return None,
        None => (128usize..256).rev().find(|&i| get(old & ADDR, i) == 0)?,
    };
    let va = (slot as u64) << 39;
    for &p in &pages {
        if p & !ADDR != 0 || p >= (1 << 47) { return None; }
        if translate(old & ADDR, p) != Some((p, true, 0)) { return None; }
    }
    for &p in &pages { for i in 0..512 { put(p, i, 0); } }
    let [root, pdpt, pd, pt, code, stack] = pages;
    const USER: u64 = 4;
    let flags = PRESENT | WRITE | USER;
    for i in 0..512 { put(root, i, get(old & ADDR, i) & !USER); }
    let nx = read_msr(0xc0000080) & (1 << 11) != 0;
    put(root, slot, pdpt | flags);
    put(pdpt, 0, pd | flags);
    put(pd, 0, pt | flags);
    put(pt, 0, code | PRESENT | USER);
    put(pt, 2, stack | flags | if nx { NX } else { 0 });
    core::ptr::copy_nonoverlapping(payload.as_ptr(), code as *mut u8, payload.len());
    if translate(root, va) != Some((code, false, 0))
        || translate(root, va + 4096).is_some()
        || translate(root, va + 8192) != Some((stack, true, 0)) { return None; }
    Some(UserSpace { pages, extra: [0; 16], root: root | (old & CACHE), code: va, code_phys: code, stack_top: va + 12288, stack_phys: stack, nx })
}

/// BSP with IF=0, PCID disabled. Drop global translations as well: inherited
/// mappings may have different effective U/S permissions in the test root.
pub unsafe fn switch_test_root(root: u64) {
    let cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack, preserves_flags));
    if cr4 & (1 << 7) != 0 {
        asm!("mov cr4, {}", in(reg) cr4 & !(1 << 7), options(nostack, preserves_flags));
    }
    asm!("mov cr3, {}", in(reg) root, options(nostack, preserves_flags));
    if cr4 & (1 << 7) != 0 {
        asm!("mov cr4, {}", in(reg) cr4, options(nostack, preserves_flags));
    }
}

/// Construct a private multi-segment address space without making it active.
/// Roll back every frame on failure; no page tables have become live.
pub unsafe fn multi_space(a: &mut crate::allocator::Frames, image: &crate::elf::MultiImage<'_>) -> Option<UserSpace> {
    let mut space = process_space_at(a, image.segments[0].bytes, Some((crate::elf::BASE >> 39) as usize))?;
    let ok = (|| -> Option<()> {
        let pt = space.pages[3];
        for seg in &image.segments[1..] {
            let start = ((seg.va - space.code) / 4096) as usize;
            let count = (seg.mem_size+4095)/4096;
            for i in 0..count {
                let slot = start+i;
                if !(16..32).contains(&slot) || get(pt,slot) != 0 { return None; }
                let p = a.allocate()?;
                space.extra[slot-16] = p;
                if p & !ADDR != 0 || p >= (1 << 47) || translate(current_cr3() & ADDR,p) != Some((p,true,0)) { return None; }
                core::ptr::write_bytes(p as *mut u8,0,4096);
                let offset = i*4096;
                if offset < seg.bytes.len() {
                    let n = (seg.bytes.len()-offset).min(4096);
                    core::ptr::copy_nonoverlapping(seg.bytes.as_ptr().add(offset),p as *mut u8,n);
                }
                let writable = seg.flags == 6;
                let flags = PRESENT | 4 | (if writable { WRITE } else { 0 }) | (if space.nx { NX } else { 0 });
                put(pt,slot,p|flags);
                if translate(space.root & ADDR,space.code+slot as u64*4096) != Some((p,writable,0)) { return None; }
            }
        }
        Some(())
    })();
    if ok.is_none() {
        for p in space.extra.into_iter().chain(space.pages).filter(|&p|p!=0) { let _ = a.release(p); }
        return None;
    }
    Some(space)
}

/// BSP-only before AP startup. Read one aligned device dword, using the
/// firmware identity mapping when present. If absent, use a temporary private
/// supervisor-only, read-only UC window. Never modify inherited tables or PAT.
/// QEMU only: inherited identity mappings retain firmware cache policy.
pub unsafe fn ecam_read32(physical: u64) -> Option<u32> {
    if physical == 0 || physical >= 1u64 << 47 || physical & 3 != 0 { return None; }
    let root = current_cr3() & ADDR;
    if let Some((pa, _, _)) = translate(root, physical) {
        if pa != physical { return None; }
        return Some(read_volatile(physical as *const u32));
    }
    // The existing private PT has test pages at indices 0 and 1. Index 2
    // is reserved for this temporary ECAM window and is empty on entry.
    let (base, _) = shared_test_page()?;
    let pt = REMAP_PTE.load(Ordering::Relaxed).checked_sub(8)?;
    let va = base.checked_add(8192)?;
    if pt == 0 || get(pt, 2) != 0 || translate(root, va).is_some() { return None; }
    // PCD=1, PWT=1, PAT=0 select PAT entry 3. Require actual UC encoding.
    if core::arch::x86_64::__cpuid(1).edx & (1 << 16) == 0 || (read_msr(0x277) >> 24) & 0xff != 0 { return None; }
    let nx = if paging_policy() & (1 << 11) != 0 { NX } else { 0 };
    put(pt, 2, (physical & ADDR) | PRESENT | CACHE | nx);
    flush(va);
    let target = va + (physical & 4095);
    let value = match translate(root, target) {
        Some((pa, false, flags)) if pa == physical && flags == CACHE => Some(read_volatile(target as *const u32)),
        _ => None,
    };
    put(pt, 2, 0);
    flush(va);
    if translate(root, va).is_some() { return None; }
    value
}


/// One private, temporary, supervisor-only device mapping. Read-only by
/// default; only the exclusive Q35 driver path grants write access.
/// BSP only, IF=0, before AP startup. Not a general-purpose MMIO allocator.
/// The caller must establish the BAR extent and that it is not RAM.
pub struct MmioPage { va: u64, writable: bool }
impl MmioPage {
    pub fn read8(&self, offset: usize) -> Option<u8> {
        if offset >= 4096 { return None; }
        Some(unsafe { read_volatile((self.va + offset as u64) as *const u8) })
    }
    pub fn read16(&self, offset: usize) -> Option<u16> {
        if offset > 4094 || offset & 1 != 0 { return None; }
        Some(unsafe { read_volatile((self.va + offset as u64) as *const u16) })
    }
    pub unsafe fn write8(&self, offset: usize, value: u8) -> bool {
        if !self.writable || offset >= 4096 { return false; }
        write_volatile((self.va + offset as u64) as *mut u8, value); true
    }
    pub unsafe fn write16(&self, offset: usize, value: u16) -> bool {
        if !self.writable || offset > 4094 || offset & 1 != 0 { return false; }
        write_volatile((self.va + offset as u64) as *mut u16, value); true
    }
    /// Only the exclusive Q35 driver mapping grants writes.
    pub unsafe fn write32(&self, offset: usize, value: u32) -> bool {
        if !self.writable || offset > 4092 || offset & 3 != 0 { return false; }
        write_volatile((self.va + offset as u64) as *mut u32, value);
        true
    }
    pub fn read32(&self, offset: usize) -> Option<u32> {
        if offset > 4092 || offset & 3 != 0 { return None; }
        // The private VA is valid only for the duration of with_mmio_page.
        Some(unsafe { read_volatile((self.va + offset as u64) as *const u32) })
    }
}

/// Map one page without changing firmware mappings or PAT/MTRR. If an
/// identity mapping exists, use its exact leaf cache bits to avoid conflicting
/// memory-type aliases. Otherwise require PAT entry 3 to be UC. On this Q35
/// target the firmware/MTRR configuration is trusted, not reprogrammed.
pub unsafe fn with_mmio_page(physical: u64, inspect: impl FnOnce(&MmioPage) -> bool) -> bool {
    with_mmio_page_mode(physical, false, 3, inspect)
}

/// Q35-only exclusive controller ownership, before AP startup. Caller must
/// validate BAR, device identity and quiescence. No generic driver access.
pub unsafe fn with_mmio_write_page(physical: u64, inspect: impl FnOnce(&MmioPage) -> bool) -> bool {
    with_mmio_page_mode(physical, true, 3, inspect)
}

pub unsafe fn dma_identity_page(physical: u64) -> bool {
    physical != 0 && physical & 4095 == 0 && physical < (1u64 << 32)
        && translate(current_cr3() & ADDR, physical) == Some((physical, true, 0))
        && translate(current_cr3() & ADDR, physical + 4095) == Some((physical + 4095, true, 0))
}

unsafe fn with_mmio_page_mode(physical: u64, writable: bool, slot: usize, inspect: impl FnOnce(&MmioPage) -> bool) -> bool {
    if physical == 0 || physical >= 1u64 << 47 || physical & 4095 != 0 { return false; }
    let root = current_cr3() & ADDR;
    let (base, _) = match shared_test_page() { Some(v) => v, None => return false };
    let Some(pt) = REMAP_PTE.load(Ordering::Relaxed).checked_sub(8) else { return false; };
    let va = base + slot as u64*4096;
    if pt == 0 || get(pt, slot) != 0 || translate(root, va).is_some() { return false; }
    // Refuse to claim page write/execute protection without CPU enforcement.
    let policy = paging_policy();
    if policy & ((1<<16)|(1<<11)) != ((1<<16)|(1<<11)) { return false; }
    let cache = match translate(root, physical) {
        Some((pa, _, cache)) if pa == physical => cache,
        Some(_) => return false,
        None => {
            if core::arch::x86_64::__cpuid(1).edx & (1 << 16) == 0
                || (read_msr(0x277) >> 24) & 0xff != 0 { return false; }
            CACHE
        }
    };
    let entry = physical | PRESENT | cache | NX | if writable { WRITE } else { 0 };
    put(pt, slot, entry);
    flush(va);
    // PTE accessed bit may be set by CPU; validate before volatile access.
    let valid = get(pt, slot) == entry && translate(root, va) == Some((physical, writable, cache))
        && translate(root, va+4095) == Some((physical+4095, writable, cache));
    let ok = valid && inspect(&MmioPage { va, writable });
    put(pt, slot, 0);
    flush(va);
    if get(pt, slot) != 0 || translate(root, va).is_some() { return false; }
    if ok { serial::line("MMIO_UNMAP_SELF_TEST_OK"); }
    ok
}

/// Two private controller pages, BSP only; idle/runtime APs never access these slots.
/// Slots 3/4 are never used by APs, and mappings never span a user context.
pub unsafe fn with_nvme_mmio(base: u64, f: impl FnOnce(&MmioPage, &MmioPage) -> bool) -> bool {
    let Some(doorbells) = base.checked_add(4096) else { return false; };
    with_mmio_page_mode(base, true, 3, |regs| {
        with_mmio_page_mode(doorbells, true, 4, |db| f(regs, db))
    })
}

/// Exclusive BSP VirtIO common and notification pages; no AP access.
pub unsafe fn with_virtio_mmio(common: u64, notify: u64, f: impl FnOnce(&MmioPage, &MmioPage) -> bool) -> bool {
    if common == notify { return false; }
    with_mmio_page_mode(common, true, 3, |c| with_mmio_page_mode(notify, true, 4, |n| f(c,n)))
}

// Dedicated supervisor-only runtime RAM alias, disjoint from boot test
// aliases (0/1), ECAM (2), and device windows (3/4). One BSP controller;
// only its explicitly selected AP may access the alias. Caller owns the
// physical frames and must not reclaim them until exact remote ACKs.
const RUNTIME_TLB_SLOT: usize = 5;
pub(crate) fn runtime_tlb_alias() -> Option<u64> {
    let (base, _) = shared_test_page()?;
    base.checked_add(RUNTIME_TLB_SLOT as u64 * 4096)
}

pub(crate) unsafe fn replace_runtime_tlb_alias(old: Option<u64>, new: Option<u64>) -> bool {
    let Some(va) = runtime_tlb_alias() else { return false; };
    let Some(pt) = REMAP_PTE.load(Ordering::Relaxed).checked_sub(8) else { return false; };
    let root = current_cr3() & ADDR;
    if pt == 0 || paging_policy() & (1 << 11) == 0 { return false; }
    match old {
        Some(p) if translate(root, va) == Some((p, true, 0)) => {},
        None if get(pt, RUNTIME_TLB_SLOT) == 0 && translate(root, va).is_none() => {},
        _ => return false,
    }
    let entry = match new {
        Some(p) if p != 0 && p & !ADDR == 0
            && translate(root, p) == Some((p, true, 0))
            && translate(root, p + 4095) == Some((p + 4095, true, 0)) => p | PRESENT | WRITE | NX,
        None => 0,
        _ => return false,
    };
    // Aligned PTE store. AP is quiescent for this alias; publication of
    // the next request and remote invalidation are the controller's job.
    put(pt, RUNTIME_TLB_SLOT, entry);
    flush(va);
    match new {
        Some(p) => translate(root, va) == Some((p, true, 0)),
        None => get(pt, RUNTIME_TLB_SLOT) == 0 && translate(root, va).is_none(),
    }
}
