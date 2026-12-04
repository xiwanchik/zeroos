//! Deliberately narrow static ELF64 loader profile for the first native app.
//! One page-aligned RX PT_LOAD, one stack, no dynamic linker or relocations.
pub const BASE: u64 = 0x4000_0000_0000;
pub struct Image<'a> {
    pub bytes: &'a [u8],
    pub entry: u64,
    pub mem_size: usize,
}
fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off.checked_add(2)?)?.try_into().ok()?))
}
fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off.checked_add(4)?)?.try_into().ok()?))
}
fn u64_at(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(off..off.checked_add(8)?)?.try_into().ok()?))
}
pub fn parse(b: &[u8]) -> Option<Image<'_>> {
    if b.get(..9)? != b"\x7fELF\x02\x01\x01\x00\x00" || u16_at(b, 16)? != 2
        || u16_at(b, 18)? != 62 || u32_at(b, 20)? != 1 || u32_at(b, 48)? != 0
        || u16_at(b, 52)? != 64 || u16_at(b, 54)? != 56 || u16_at(b, 56)? != 1 { return None; }
    let ph = usize::try_from(u64_at(b, 32)?).ok()?;
    if ph < 64 { return None; }
    let p = b.get(ph..ph.checked_add(56)?)?;
    if u32_at(p, 0)? != 1 || u32_at(p, 4)? != 5 || u64_at(p, 16)? != BASE
        || u64_at(p, 48)? != 4096 { return None; }
    let offset = usize::try_from(u64_at(p, 8)?).ok()?;
    let size = usize::try_from(u64_at(p, 32)?).ok()?;
    let mem_size = usize::try_from(u64_at(p, 40)?).ok()?;
    if offset % 4096 != 0 || size == 0 || size > mem_size || mem_size > 4096 { return None; }
    let entry = u64_at(b, 24)?;
    if entry < BASE || entry >= BASE.checked_add(size as u64)? { return None; }
    let bytes = b.get(offset..offset.checked_add(size)?)?;
    Some(Image { bytes, entry, mem_size })
}

pub const HELLO: &[u8] = include_bytes!("../apps/hello.elf");
pub const EXIT_RETURN: u64 = BASE + 86;

// Negative tests execute the actual parser in the kernel, before frame allocation.
pub fn rejection_self_test() -> bool {
    if parse(&HELLO[..63]).is_some() || parse(&HELLO[..119]).is_some()
        || parse(&HELLO[..4096]).is_some() { return false; }
    let mut bad = [0u8; HELLO.len()];
    for (offset, value) in [(0usize, 0u64), (4, 1), (16, 3), (18, 3),
        (24, BASE + 4096), (32, u64::MAX), (56, 2), (64, 3),
        (68, 7), (72, u64::MAX), (80, BASE + 4096), (96, 4097), (104, 0), (112, 3)] {
        bad.copy_from_slice(HELLO);
        // Mutate only the intended field width, leaving other fields intact.
        let width = match offset { 0 | 4 => 1, 16 | 18 | 56 => 2, 64 | 68 => 4, _ => 8 };
        bad[offset..offset+width].copy_from_slice(&value.to_le_bytes()[..width]);
        if parse(&bad).is_some() { return false; }
    }
    true
}

// Bounded static three-segment profile: RX at BASE, R and RW in pages 16..32.
// A maximum of four pages per non-code segment; no overlap, W+X or dynamic ELF.
#[derive(Clone, Copy)]
pub struct Segment<'a> { pub bytes: &'a [u8], pub va: u64, pub mem_size: usize, pub flags: u32 }
pub struct MultiImage<'a> { pub entry: u64, pub segments: [Segment<'a>; 3] }
pub fn parse_multi(b: &[u8]) -> Option<MultiImage<'_>> {
    if b.get(..7)? != b"\x7fELF\x02\x01\x01" || !matches!(*b.get(7)?, 0 | 3)
        || *b.get(8)? != 0 || u16_at(b,16)? != 2
        || u16_at(b,18)? != 62 || u32_at(b,20)? != 1 || u32_at(b,48)? != 0
        || u16_at(b,52)? != 64 || u16_at(b,54)? != 56 || u16_at(b,56)? != 3 { return None; }
    let ph = usize::try_from(u64_at(b,32)?).ok()?;
    if ph < 64 { return None; }
    let end_headers = ph.checked_add(3 * 56)?;
    b.get(ph..end_headers)?;
    let entry = u64_at(b,24)?;
    let mut segments = [Segment { bytes: &[], va: 0, mem_size: 0, flags: 0 }; 3];
    let mut occupied = 0u32;
    for i in 0..3 {
        let p = &b[ph+i*56..ph+(i+1)*56];
        let flags = u32_at(p,4)?;
        let va = u64_at(p,16)?;
        let offset = usize::try_from(u64_at(p,8)?).ok()?;
        let size = usize::try_from(u64_at(p,32)?).ok()?;
        let mem_size = usize::try_from(u64_at(p,40)?).ok()?;
        if u32_at(p,0)? != 1 || u64_at(p,48)? != 4096 || va % 4096 != 0
            || offset % 4096 != 0 || offset < end_headers || mem_size == 0 || size > mem_size
            || mem_size > 4*4096 { return None; }
        let page = usize::try_from(va.checked_sub(BASE)? / 4096).ok()?;
        let count = (mem_size+4095)/4096;
        match (i,flags) {
            (0,5) if page == 0 && count == 1 && size > 0 && entry >= va && entry < va.checked_add(size as u64)? => (),
            (1,4) | (2,6) if page >= 16 && page < 32 && page+count <= 32 => (),
            _ => return None,
        }
        let mask = ((1u32 << count)-1) << page;
        if occupied & mask != 0 { return None; }
        occupied |= mask;
        let bytes = b.get(offset..offset.checked_add(size)?)?;
        segments[i] = Segment { bytes, va, mem_size, flags };
    }
    Some(MultiImage { entry, segments })
}
pub const MULTI: &[u8] = include_bytes!("../apps/multi.elf");
pub const MULTI_EXIT: u64 = BASE + 0x95;
pub const MULTI_RO_FAULT: u64 = BASE + 0x97;
pub const MULTI_NX_TARGET: u64 = BASE + 0x11008;
pub fn multi_rejection_self_test() -> bool {
    if parse_multi(&MULTI[..231]).is_some() || parse_multi(&MULTI[..12288]).is_some() { return false; }
    let mut bad = [0u8; MULTI.len()];
    bad.copy_from_slice(MULTI);
    bad[7] = 3;
    if parse_multi(&bad).is_none() { return false; }
    bad[7] = 255;
    if parse_multi(&bad).is_some() { return false; }
    bad[7] = 3;
    bad[8] = 1;
    if parse_multi(&bad).is_some() { return false; }
    // phdrs at 64, 120, 176. Mutate type, flags, offsets, VAs, sizes, alignment, entry.
    for (offset, width, value) in [(56usize,2usize,2u64), (24,8,BASE+0x10000),
        (124,4,7), (180,4,5), (176,4,2), (128,8,4097), (184,8,u64::MAX),
        (192,8,BASE+0x10000), (192,8,BASE+4096), (192,8,BASE+0x1f000),
        (208,8,0x5000), (216,8,0), (216,8,0x5000), (224,8,8), (136,8,BASE+0x10001)] {
        bad.copy_from_slice(MULTI);
        bad[offset..offset+width].copy_from_slice(&value.to_le_bytes()[..width]);
        if parse_multi(&bad).is_some() { return false; }
    }
    true
}

// Generated by build.ps1 / build.sh from the independently compiled Rust source.
pub const NATIVE: &[u8] = include_bytes!("../apps/native.elf");
