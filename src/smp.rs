//! QEMU xAPIC-only AP bring-up. Firmware ACPI topology is copied before exit.
//! APs adopt the common root, exchange fixed IPIs, run a Rust mailbox worker, then enter a restricted runtime mailbox.
//! AP local IRQs are enabled only after tables and xAPIC are configured.
use core::{arch::{asm, naked_asm, x86_64::__cpuid}, ptr::{addr_of_mut, copy_nonoverlapping, write_bytes, write_volatile, read_volatile}, sync::atomic::{AtomicU64, Ordering, fence}};
use crate::{smp_migration, smp_preempt, smp_scheduler, cpu, memory::EarlyAllocator, paging, serial, timer, uefi};
pub(crate) const MAX_CPUS: usize = 16;
const STACK_SIZE: usize = 16 * 1024;
const WORK: u64 = 4096;
const ROUNDS: u64 = 3;
const IPI_ROUNDS: u64 = 3;
const IPI_VECTOR: u8 = 0x52;
const WAKE_VECTOR: u8 = 0x53;
const PRIME: u64 = 1;
const FLUSH: u64 = 2;
const SCHEDULE: u64 = FLUSH + ROUNDS + 1;
const PREEMPT: u64 = SCHEDULE + 1;
const MIGRATE: u64 = PREEMPT + 1;
const UNIFIED: u64 = MIGRATE + 1;
const TEST_WORD: usize = 128;
const OLD_VALUE: u64 = 0x1234_5678_aabb_ccdd;
const NEW_VALUE: u64 = 0x9876_5432_ddcc_bbaa;
static WAKE_HITS: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];
static IPI_HITS: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];
static BSP_ID: AtomicU64 = AtomicU64::new(0);

// Fixed, edge-triggered IPI. No Rust call or SIMD in interrupt context.
// Read the receiving CPU's xAPIC ID, increment its own counter, and EOI.
#[unsafe(naked)]
unsafe extern "efiapi" fn ipi_irq() {
    naked_asm!(
        "push rax", "push rcx", "push rdx",
        "mov rax, qword ptr [rip + {base}]",
        "mov edx, dword ptr [rax + 0x20]", "shr edx, 24",
        "lea rcx, [rip + {hits}]", "lock inc qword ptr [rcx + rdx*8]",
        "mov dword ptr [rax + 0xb0], 0",
        "pop rdx", "pop rcx", "pop rax", "iretq",
        base = sym timer::MMIO_BASE, hits = sym IPI_HITS,
    );
}
// Separate doorbell: it must not alter request/reply IPI counters.
#[unsafe(naked)]
unsafe extern "efiapi" fn wake_irq() {
    naked_asm!(
        "push rax", "push rcx", "push rdx",
        "mov rax, qword ptr [rip + {base}]",
        "mov edx, dword ptr [rax + 0x20]", "shr edx, 24",
        "lea rcx, [rip + {hits}]", "lock inc qword ptr [rcx + rdx*8]",
        "mov dword ptr [rax + 0xb0], 0",
        "pop rdx", "pop rcx", "pop rax", "iretq",
        base = sym timer::MMIO_BASE, hits = sym WAKE_HITS,
    );
}
#[unsafe(naked)]
unsafe extern "efiapi" fn ipi_spurious() { naked_asm!("iretq"); }

unsafe fn ipi_in_service(base: u64) -> bool {
    let reg = 0x100 + 0x10 * (IPI_VECTOR as u64 / 32);
    read_volatile((base + reg) as *const u32) & (1u32 << (IPI_VECTOR % 32)) != 0
}

// AP-only local APIC setup. The BSP already owns its APIC and timer.
// QEMU q35 xAPIC; no external IRQ routing, AP timer or real hardware yet.
unsafe fn init_ap_irq(index: usize, base: u64, id: u8) -> bool {
    let config = paging::read_msr(0x1b);
    if config & (3 << 10) != (1 << 11)
        || config & 0x000f_ffff_ffff_f000 != base || base == 0
        || !paging::identity_writable(base)
        || (read_volatile((base + 0x20) as *const u32) >> 24) as u8 != id { return false; }
    let version = read_volatile((base + 0x30) as *const u32);
    let max_lvt = (version >> 16) & 0xff;
    if version == 0 || version == u32::MAX || max_lvt < 3 { return false; }
    cpu::install_ap_irq(index, IPI_VECTOR, ipi_irq);
    cpu::install_ap_irq(index, WAKE_VECTOR, wake_irq);
    cpu::install_ap_irq(index, 0xff, ipi_spurious);
    let write = |reg: u64, val: u32| unsafe { write_volatile((base + reg) as *mut u32, val) };
    write(0x320, (1 << 16) | 0x40); // masked local timer
    write(0x380, 0);
    write(0x350, (1 << 16) | 0xfe); // LINT0
    write(0x360, (1 << 16) | 0xfe); // LINT1: isolated test only
    write(0x370, (1 << 16) | 0xfe); // error
    if max_lvt >= 4 { write(0x340, (1 << 16) | 0xfe); }
    if max_lvt >= 5 { write(0x330, (1 << 16) | 0xfe); }
    if max_lvt >= 6 { write(0x2f0, (1 << 16) | 0xfe); }
    write(0x80, 0);
    write(0xf0, 0x1ff);
    read_volatile((base + 0xf0) as *const u32) & 0x1ff == 0x1ff
}

const STOP: u64 = u64::MAX;
// STOP ends the boot workload, not AP availability. The runtime protocol is
// deliberately separate: bounded integer and trusted CPL3 work; allocator and drivers remain BSP-only.
const RUNTIME_TAG: u64 = 1 << 63;
// Boot STOP is the initial completed mailbox command. Later SMP probes
// advance the sequence and leave their last command acknowledged on each AP.
fn runtime_completed_command(seq:u64)->u64 {
    if seq==RUNTIME_TAG {STOP} else {seq}
}
static RUNTIME_CPUS: AtomicU64 = AtomicU64::new(0);
static RUNTIME_SEQ: AtomicU64 = AtomicU64::new(RUNTIME_TAG);
static RUNTIME_ARRIVED: AtomicU64 = AtomicU64::new(0);
static RUNTIME_RELEASE: AtomicU64 = AtomicU64::new(0);
const BLOB: &[u8] = include_bytes!("ap_trampoline.bin");
const LIMIT: u64 = 1 << 32;
const PAGE: u64 = 4096;

pub struct Topology { ids: [u8; MAX_CPUS], count: usize, page: u64, pub ecam: Option<crate::pci::Mcfg> }
fn u32_at(s: &[u8], n: usize) -> Option<u32> { Some(u32::from_le_bytes(s.get(n..n+4)?.try_into().ok()?)) }
fn u64_at(s: &[u8], n: usize) -> Option<u64> { Some(u64::from_le_bytes(s.get(n..n+8)?.try_into().ok()?)) }
fn checksum(s: &[u8]) -> bool { s.iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0 }
// Trusted firmware pointers in the UEFI identity address space. Lengths are
// bounded and checksums checked; this is not a hostile-firmware parser.
unsafe fn sdt(p: u64) -> Option<&'static [u8]> {
    if p == 0 || p >= (1 << 47) - 1024*1024 { return None; }
    let header = core::slice::from_raw_parts(p as *const u8, 36);
    let length = u32_at(header, 4)? as usize;
    if !(36..=1024*1024).contains(&length) { return None; }
    let table = core::slice::from_raw_parts(p as *const u8, length);
    checksum(table).then_some(table)
}
fn madt(table: &[u8]) -> Option<Topology> {
    if table.len() < 44 || &table[..4] != b"APIC" { return None; }
    let mut topology = Topology { ids: [0; MAX_CPUS], count: 0, page: 0, ecam: None };
    let mut pos = 44;
    while pos < table.len() {
        let kind = *table.get(pos)?;
        let len = *table.get(pos+1)? as usize;
        if len < 2 { return None; }
        let e = table.get(pos..pos+len)?;
        let id = match kind {
            0 if len >= 8 => if u32_at(e, 4)? & 1 != 0 { Some(e[3] as u32) } else { None },
            9 if len >= 16 => if u32_at(e, 8)? & 1 != 0 { Some(u32_at(e, 4)?) } else { None },
            0 | 9 => return None,
            _ => None,
        };
        if let Some(id) = id {
            if id >= 255 || topology.count == MAX_CPUS || topology.ids[..topology.count].contains(&(id as u8)) { return None; }
            topology.ids[topology.count] = id as u8;
            topology.count += 1;
        }
        pos += len;
    }
    (topology.count != 0).then_some(topology)
}
pub unsafe fn discover(system: *mut uefi::SystemTable, boot: *mut uefi::BootServices) -> Option<Topology> {
    let p = uefi::acpi_rsdp(system)?;
    let first = core::slice::from_raw_parts(p, 36);
    if &first[..8] != b"RSD PTR " || first[15] < 2 || !checksum(&first[..20]) { return None; }
    let length = u32_at(first, 20)? as usize;
    if !(36..=4096).contains(&length) || !checksum(core::slice::from_raw_parts(p, length)) { return None; }
    let xsdt = sdt(u64_at(first, 24)?)?;
    if &xsdt[..4] != b"XSDT" || (xsdt.len()-36)%8 != 0 { return None; }
    let mut result = None;
    let mut ecam = None;
    for n in (36..xsdt.len()).step_by(8) {
        let addr = u64_at(xsdt, n)?;
        if addr == 0 || addr >= (1 << 47)-4 { return None; }
        let signature = core::slice::from_raw_parts(addr as *const u8, 4);
        if signature == b"MCFG" {
            if ecam.is_some() { return None; }
            ecam = Some(crate::pci::Mcfg::parse(sdt(addr)?)?);
        }
        if signature == b"APIC" {
            if result.is_some() { return None; }
            result = Some(madt(sdt(addr)?)?);
        }
    }
    let mut result = result?;
    result.ecam = ecam;
    if result.count > 1 { result.page = uefi::allocate_sipi_page(boot)?; }
    Some(result)
}
#[repr(C, align(64))]
struct Slot { ready: AtomicU64, id: AtomicU64, sp: AtomicU64, done: AtomicU64, command: AtomicU64, input: AtomicU64, count: AtomicU64, result: AtomicU64, completed: AtomicU64, tables: AtomicU64, root: AtomicU64, ipi_ack: AtomicU64, idle_entries: AtomicU64, idle_returns: AtomicU64 }
impl Slot { const fn new() -> Self { Self { ready: AtomicU64::new(0), id: AtomicU64::new(u64::MAX), sp: AtomicU64::new(0), done: AtomicU64::new(0), command: AtomicU64::new(0), input: AtomicU64::new(0), count: AtomicU64::new(0), result: AtomicU64::new(0), completed: AtomicU64::new(0), tables: AtomicU64::new(0), root: AtomicU64::new(0), ipi_ack: AtomicU64::new(0), idle_entries: AtomicU64::new(0), idle_returns: AtomicU64::new(0) } } }
#[repr(C, align(64))]
struct Shared { go: AtomicU64, total: AtomicU64, root: AtomicU64, pat: AtomicU64, policy: AtomicU64, alias: AtomicU64 }
static SLOTS: [Slot; MAX_CPUS-1] = [const { Slot::new() }; MAX_CPUS-1];
// Separate from the assembly-visible Slot layout. AP writes a coherent
// packed snapshot after each completed HLT, measured on its own local TSC.
static RUNTIME_IDLE:[AtomicU64;MAX_CPUS]=[const {AtomicU64::new(0)};MAX_CPUS];
pub(crate) fn runtime_idle_snapshot(index:usize)->u64 {
    RUNTIME_IDLE.get(index).map_or(0,|v|v.load(Ordering::Acquire))
}
static SHARED: Shared = Shared { go: AtomicU64::new(0), total: AtomicU64::new(0), root: AtomicU64::new(0), pat: AtomicU64::new(0), policy: AtomicU64::new(0), alias: AtomicU64::new(0) };
#[repr(align(16))]
struct Stacks([[u8; STACK_SIZE]; MAX_CPUS-1]);
static mut STACKS: Stacks = Stacks([[0; STACK_SIZE]; MAX_CPUS-1]);
const _: () = {
    assert!(core::mem::offset_of!(Slot, id)==8 && core::mem::offset_of!(Slot, sp)==16 && core::mem::offset_of!(Slot, done)==24);
    assert!(core::mem::offset_of!(Shared, total)==8);
    assert!(core::mem::offset_of!(Slot, command)==32 && core::mem::offset_of!(Slot, input)==40);
    assert!(core::mem::offset_of!(Slot, count)==48 && core::mem::offset_of!(Slot, result)==56 && core::mem::offset_of!(Slot, completed)==64);
    assert!(core::mem::offset_of!(Slot, tables)==72 && core::mem::offset_of!(Slot, root)==80);
    assert!(core::mem::offset_of!(Slot, ipi_ack)==88);
    assert!(core::mem::size_of::<Slot>()==128);
    assert!(BLOB.len()>0x208 && BLOB.len()<4096);
};
// Bootstrap AP root: low 4 GiB using 2 MiB pages. APs leave it in Rust.
// Retain the six reserved pages conservatively; no early reclaim yet.
unsafe fn root(a: &mut EarlyAllocator<'_>) -> Option<u64> {
    let base = a.reserve(6)?;
    if base.checked_add(6*PAGE)? > LIMIT { return None; }
    for i in 0..6 { if !paging::identity_writable(base+i*PAGE) { return None; } }
    write_bytes(base as *mut u8, 0, (6*PAGE) as usize);
    (base as *mut u64).write((base+PAGE)|3);
    for i in 0..4u64 {
        let pd = base+(2+i)*PAGE;
        ((base+PAGE) as *mut u64).add(i as usize).write(pd|3);
        for j in 0..512u64 { (pd as *mut u64).add(j as usize).write(((i*512+j)<<21)|0x83); }
    }
    Some(base)
}
unsafe fn wait(rate: u64, us: u64, mut done: impl FnMut()->bool) -> bool {
    let start = timer::tsc();
    let ticks = (rate/1_000_000).max(1).saturating_mul(us);
    loop {
        if done() { return true; }
        if timer::tsc().wrapping_sub(start) >= ticks { return false; }
        core::hint::spin_loop();
    }
}
unsafe fn delay(rate:u64, us:u64) { let _ = wait(rate,us,||false); }
unsafe fn ipi(base:u64, rate:u64, id:u8, low:u32) -> bool {
    let icr = (base+0x300) as *mut u32;
    if !wait(rate,100_000,||read_volatile(icr)&(1<<12)==0) { return false; }
    write_volatile((base+0x310) as *mut u32,(id as u32)<<24);
    write_volatile(icr,low);
    wait(rate,100_000,||read_volatile(icr)&(1<<12)==0)
}
unsafe fn start_ap(base:u64,rate:u64,id:u8,page:u64,slot:&Slot) -> bool {
    if !ipi(base,rate,id,0xc500) { return false; }
    delay(rate,10_000);
    if !ipi(base,rate,id,0x8500) { return false; }
    delay(rate,200);
    let sipi = 0x600 | (page>>12) as u32;
    if !ipi(base,rate,id,sipi) { return false; }
    if wait(rate,200,||slot.ready.load(Ordering::Acquire)==1) { return true; }
    if !ipi(base,rate,id,sipi) { return false; }
    wait(rate,2_000_000,||slot.ready.load(Ordering::Acquire)==1)
}
fn line(label: &str, value: u64) { serial::write(label); serial::number(value); serial::line(""); }
unsafe fn mapped_range(start:u64, size:u64) -> bool {
    let Some(end) = start.checked_add(size) else {return false;};
    if start==0 || size==0 || end>LIMIT {return false;}
    let mut p = start & !4095;
    while p < end { if !paging::identity_writable(p) {return false;} p+=4096; }
    true
}
pub unsafe fn self_test(t: &Topology, a: &mut EarlyAllocator<'_>, diagnostic: bool) -> bool {
    let bsp = (__cpuid(1).ebx >> 24) as u8;
    if !t.ids[..t.count].contains(&bsp) {serial::line("SMP BSP MISSING FROM MADT");return false;}
    let base = timer::MMIO_BASE;
    let rate = timer::calibrated_tsc_rate();
    if rate==0 || base==0 || (read_volatile((base+0x20) as *const u32)>>24) as u8 != bsp {return false;}
    line("SMP DISCOVERED CPUS: ", t.count as u64);
    line("SMP BSP APIC ID: ", bsp as u64);
    serial::line("SMP_TOPOLOGY_SELF_TEST_OK");
    BSP_ID.store(bsp as u64, Ordering::Relaxed);
    cpu::install_irq(IPI_VECTOR, ipi_irq);
    let Some((alias, physical)) = paging::shared_test_page() else { return false; };
    let common = paging::current_cr3();
    if alias < LIMIT { return false; }
    SHARED.root.store(common, Ordering::Relaxed);
    SHARED.pat.store(paging::read_msr(0x277), Ordering::Relaxed);
    SHARED.policy.store(paging::paging_policy(), Ordering::Relaxed);
    SHARED.alias.store(alias, Ordering::Relaxed);
    atomic_word(physical, 0).store(ALIAS_MAGIC, Ordering::Release);
    if atomic_word(alias, 0).load(Ordering::Acquire) != ALIAS_MAGIC { return false; }
    let mut ap_count=0usize;
    if t.count>1 {
        if t.page==0 || !mapped_range(t.page,PAGE) {serial::line("SMP TRAMPOLINE MAPPING REJECTED");return false;}
        let Some(root)=root(a) else{serial::line("SMP BOOTSTRAP ROOT ALLOCATION FAILED");return false;};
        let stacks=addr_of_mut!(STACKS.0).cast::<u8>() as u64;
        if !mapped_range(stacks,((MAX_CPUS-1)*STACK_SIZE) as u64) || !mapped_range(SLOTS.as_ptr() as u64,core::mem::size_of_val(&SLOTS) as u64) || !mapped_range(&SHARED as *const Shared as u64,core::mem::size_of::<Shared>() as u64) {return false;}
        let (tables, bytes) = cpu::ap_storage();
        let entry = ap_rust_probe as *const () as u64;
        if !mapped_range(tables,bytes) || entry >= LIMIT || !cpu::ap_handlers_low() {return false;}
        let p=t.page as *mut u8;
        write_bytes(p,0,PAGE as usize);
        copy_nonoverlapping(BLOB.as_ptr(),p,BLOB.len());
        p.add(0x62).cast::<u32>().write_unaligned((t.page+0x70) as u32);
        p.add(0x10a).cast::<u32>().write_unaligned((t.page+0x130) as u32);
        p.add(0x110).cast::<u32>().write_unaligned(root as u32);
        p.add(0x128).cast::<u64>().write_unaligned(&SHARED as *const Shared as u64);
        p.add(0x200).cast::<u64>().write_unaligned(entry);
        for &id in &t.ids[..t.count] {
            if id==bsp {continue;}
            let slot=&SLOTS[ap_count];
            let top=stacks+((ap_count+1)*STACK_SIZE) as u64;
            p.add(0x118).cast::<u64>().write_unaligned(top);
            p.add(0x120).cast::<u64>().write_unaligned(slot as *const Slot as u64);
            fence(Ordering::SeqCst);
            if !start_ap(base,rate,id,t.page,slot) {line("SMP AP START TIMEOUT: ",id as u64);return false;}
            if slot.id.load(Ordering::Acquire)!=id as u64 || slot.sp.load(Ordering::Acquire)!=top {return false;}
            line("SMP AP ONLINE: ",id as u64);
            ap_count+=1;
        }
    }
    if ap_count+1!=t.count {return false;}
    line("SMP ONLINE CPUS: ",(ap_count+1) as u64);
    serial::line("SMP_STARTUP_SELF_TEST_OK");
    // All APs have loaded their own stack and mailbox before the common release.
    SHARED.go.store(1,Ordering::Release);
    for _ in 0..WORK { SHARED.total.fetch_add(1,Ordering::Relaxed); }
    for slot in &SLOTS[..ap_count] {
        if !wait(rate,2_000_000,||slot.done.load(Ordering::Acquire)==WORK) {line("SMP SHARED WORK TIMEOUT ID: ",slot.id.load(Ordering::Relaxed));return false;}
    }
    let total=SHARED.total.load(Ordering::Acquire);
    line("SMP SHARED WORK: ",total);
    if total!=WORK*t.count as u64 {return false;}
    serial::line("SMP_SHARED_WORK_SELF_TEST_OK");
    let mut ready = 0;
    for slot in &SLOTS[..ap_count] {
        if !wait(rate,2_000_000,||slot.tables.load(Ordering::Acquire)!=0) {
            line("SMP AP TABLES TIMEOUT: ",slot.id.load(Ordering::Relaxed)); return false;
        }
        if slot.tables.load(Ordering::Acquire)!=1 {return false;}
        line("SMP AP TABLES ID: ",slot.id.load(Ordering::Relaxed));
        ready+=1;
    }
    line("SMP AP TABLES READY: ",ready);
    serial::line("SMP_AP_TABLES_SELF_TEST_OK");
    let mut shared_ready = 1u64; // BSP has already used the alias.
    for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
        if !wait(rate,2_000_000,||slot.root.load(Ordering::Acquire)!=0) {
            line("SMP SHARED ROOT TIMEOUT: ",slot.id.load(Ordering::Relaxed)); return false;
        }
        if slot.root.load(Ordering::Acquire)!=common
            || atomic_word(physical, i+1).load(Ordering::Acquire)!=alias_token(i) { return false; }
        line("SMP SHARED ROOT ID: ",slot.id.load(Ordering::Relaxed));
        shared_ready += 1;
    }
    if atomic_word(physical, 0).load(Ordering::Acquire)!=ALIAS_MAGIC { return false; }
    line("SMP SHARED ROOT CPUS: ",shared_ready);
    serial::line("SMP_SHARED_ROOT_SELF_TEST_OK");
    serial::line("SMP_SHARED_ALIAS_SELF_TEST_OK");
    if !ipi_test(ap_count, rate, base, bsp) { serial::line("SMP IPI TEST FAILED"); return false; }
    if !shootdown_test(ap_count, rate, base) { serial::line("SMP TLB TEST FAILED"); return false; }
    if diagnostic {
        if !dispatch_test(ap_count, rate, base) { return false; }
    } else {
        if !stop_aps(ap_count, rate, base) { return false; }
        serial::line("SMP_NORMAL_STOP_OK");
    }
    RUNTIME_CPUS.store((ap_count+1) as u64, Ordering::Release);
    true
}

// This callback runs on the AP via the EFI x64 ABI. No heap/serial calls.
unsafe extern "efiapi" fn ap_rust_probe(raw: *const Slot) -> ! {
    let index = raw.offset_from(SLOTS.as_ptr()) as usize;
    if index >= SLOTS.len() {park();}
    let slot = &*raw;
    let sp = slot.sp.load(Ordering::Relaxed);
    let here: u64;
    core::arch::asm!("mov {}, rsp", out(reg) here, options(nomem, nostack, preserves_flags));
    let ok = here < sp && here >= sp - STACK_SIZE as u64
        && (__cpuid(1).ebx >> 24) as u64 == slot.id.load(Ordering::Relaxed)
        && cpu::ap_init(index,sp);
    slot.tables.store(if ok {1} else {2},Ordering::Release);
    if !ok { park(); }
    // Acquire the BSP publication also in Rust, before reading its settings.
    if SHARED.go.load(Ordering::Acquire)!=1 { park(); }
    let root = SHARED.root.load(Ordering::Relaxed);
    if !paging::adopt_shared_root(root, SHARED.pat.load(Ordering::Relaxed), SHARED.policy.load(Ordering::Relaxed)) {
        slot.root.store(u64::MAX, Ordering::Release); park();
    }
    let alias = SHARED.alias.load(Ordering::Relaxed);
    if atomic_word(alias, 0).load(Ordering::Acquire)!=ALIAS_MAGIC {
        slot.root.store(u64::MAX, Ordering::Release); park();
    }
    let base = timer::MMIO_BASE;
    let id = slot.id.load(Ordering::Relaxed) as u8;
    if !cpu::configure_user_abi() || !init_ap_irq(index, base, id) { slot.root.store(u64::MAX, Ordering::Release); park(); }
    atomic_word(alias, index+1).store(alias_token(index), Ordering::Release);
    slot.root.store(paging::current_cr3(), Ordering::Release);
    // Do not return into the SIPI data page: the common root can mark it NX.
    // The Rust worker runs entirely in the shared address space.
    asm!("sti", options(nostack));
    rust_worker(slot, base, id)
}

const ALIAS_MAGIC: u64 = 0x5a45_524f_5341_4c49;
fn alias_token(index: usize) -> u64 { ALIAS_MAGIC ^ (index as u64 + 1) }
unsafe fn atomic_word(address: u64, index: usize) -> &'static AtomicU64 {
    &*((address as *const AtomicU64).add(index))
}
fn park() -> ! {
    loop { unsafe { core::arch::asm!("cli", "hlt", options(nomem, nostack)); } }
}
fn rust_worker(slot: &Slot, base: u64, id: u8) -> ! {
    let mut seen = 0;
    let mut replied = 0;
    let mut wake_seen = 0;
    let bsp = BSP_ID.load(Ordering::Relaxed) as u8;
    let rate = unsafe { timer::calibrated_tsc_rate() };
    loop {
        let hits = IPI_HITS[id as usize].load(Ordering::Acquire);
        if hits != replied {
            // This executes after IRETQ, on the ordinary AP stack.
            if hits != replied + 1 || unsafe { ipi_in_service(base) || !ipi(base, rate, bsp, IPI_VECTOR as u32) } {
                slot.ipi_ack.store(u64::MAX, Ordering::Release); park();
            }
            replied = hits;
            slot.ipi_ack.store(replied, Ordering::Release);
        }
        let wakes = WAKE_HITS[id as usize].load(Ordering::Acquire);
        if wakes == wake_seen {
            // Avoid the check/sleep race: with IF=0, a new IPI remains pending.
            // STI's interrupt shadow lasts through the immediately following HLT.
            unsafe { asm!("cli", options(nostack)); }
            if IPI_HITS[id as usize].load(Ordering::Acquire) == replied
                && WAKE_HITS[id as usize].load(Ordering::Acquire) == wake_seen {
                slot.idle_entries.fetch_add(1, Ordering::Release);
                unsafe { asm!("sti", "hlt", options(nostack)); }
                slot.idle_returns.fetch_add(1, Ordering::Release);
            } else { unsafe { asm!("sti", options(nostack)); } }
            continue;
        }
        let cmd = slot.command.load(Ordering::Acquire);
        if wakes != wake_seen + 1 || cmd == seen || cmd == 0 { park(); }
        wake_seen = wakes;
        if cmd == STOP {
            slot.completed.store(STOP, Ordering::Release);
            runtime_worker(slot, id, wake_seen, rate);
        }
        let value = if cmd == SCHEDULE || cmd == PREEMPT || cmd == MIGRATE || cmd == UNIFIED {
            let index = unsafe { (slot as *const Slot).offset_from(SLOTS.as_ptr()) as usize } + 1;
            unsafe { asm!("cli", options(nostack)); }
            let ok = unsafe { if cmd == SCHEDULE { smp_scheduler::run(index, id) } else if cmd == PREEMPT { smp_preempt::run(index, id) } else if cmd == MIGRATE { smp_migration::run(index,id) } else { smp_preempt::run_unified(index,id) } };
            unsafe { asm!("sti", options(nostack)); }
            if ok { 1 } else { 0 }
        } else if cmd == PRIME || cmd == FLUSH {
            let Some((va, _, _)) = paging::shootdown_page() else { park(); };
            let index = slot.input.load(Ordering::Relaxed) as usize;
            if index >= MAX_CPUS { park(); }
            unsafe {
                if cmd == FLUSH { paging::invalidate_local(va); }
                let word = atomic_word(va, TEST_WORD + index);
                let v = word.load(Ordering::Acquire);
                if cmd == FLUSH { word.store(NEW_VALUE ^ (index as u64 + 1), Ordering::Release); }
                v
            }
        } else {
            calculate(slot.input.load(Ordering::Relaxed), slot.count.load(Ordering::Relaxed))
        };
        slot.result.store(value, Ordering::Relaxed);
        seen = cmd;
        slot.completed.store(cmd, Ordering::Release);
    }
}
// Only BSP submits/allocates; APs use private roots only for bounded CPL3 jobs.
// STOP acknowledgement proves all boot jobs ended; runtime idle remains interruptible.
fn runtime_worker(slot: &Slot, id: u8, mut wake_seen: u64, rate: u64) -> ! {
    let mut seq = RUNTIME_TAG;
    let index=unsafe {(slot as *const Slot).offset_from(SLOTS.as_ptr()) as usize}+1;
    let epoch=unsafe {timer::tsc()};
    let mut hlt_ticks=0u64;
    loop {
        unsafe { asm!("cli", options(nostack)); }
        if WAKE_HITS[id as usize].load(Ordering::Acquire) == wake_seen {
            let start=unsafe {timer::tsc()};
            slot.idle_entries.fetch_add(1, Ordering::Release);
            unsafe { asm!("sti", "hlt", options(nostack)); }
            let end=unsafe {timer::tsc()};
            slot.idle_returns.fetch_add(1, Ordering::Release);
            hlt_ticks=hlt_ticks.saturating_add(end.wrapping_sub(start));
            RUNTIME_IDLE[index].store(timer::pack_idle(hlt_ticks,end.wrapping_sub(epoch),rate),Ordering::Release);
            continue;
        }
        unsafe { asm!("sti", options(nostack)); }
        let wakes = WAKE_HITS[id as usize].load(Ordering::Acquire);
        let cmd = slot.command.load(Ordering::Acquire);
        if runtime_tlb_pending(id) {
            if wakes != wake_seen + 1 || seq != RUNTIME_TAG || cmd != STOP
                || slot.completed.load(Ordering::Acquire) != STOP
                || !run_runtime_tlb(id) { park(); }
            wake_seen = wakes;
            continue;
        }
        if crate::ap_ring3::elf_pending(id) {
            let completed=runtime_completed_command(seq);
            if wakes!=wake_seen+1 || RUNTIME_SEQ.load(Ordering::Acquire)!=seq
                || cmd!=completed || slot.completed.load(Ordering::Acquire)!=completed {
                crate::ap_ring3::record_elf_error(index,120);
                park();
            }
            let index=unsafe { (slot as *const Slot).offset_from(SLOTS.as_ptr()) as usize }+1;
            unsafe { asm!("cli",options(nostack)); }
            if !unsafe { crate::ap_ring3::run_elf_job(index,id) } { park(); }
            wake_seen=wakes;
            unsafe { asm!("sti",options(nostack)); }
            continue;
        }
        if wakes != wake_seen + 1 || seq.checked_add(1) != Some(cmd) || cmd == STOP { park(); }
        let start = slot.input.load(Ordering::Relaxed);
        let count = slot.count.load(Ordering::Relaxed);
        if !(1..=64_000).contains(&start) || !(1..=1024).contains(&count) { park(); }
        // Every participating AP must reach this barrier before BSP releases work.
        RUNTIME_ARRIVED.fetch_add(1, Ordering::AcqRel);
        if !unsafe { wait(rate, 2_000_000, || RUNTIME_RELEASE.load(Ordering::Acquire)==cmd) } { park(); }
        let index = unsafe { (slot as *const Slot).offset_from(SLOTS.as_ptr()) as usize } + 1;
        unsafe { asm!("cli", options(nostack)); }
        let context_ok = unsafe { crate::runtime_context::run(index, id, cmd) };
        let user_ok = context_ok && unsafe { crate::ap_ring3::run(index, id) };
        unsafe { asm!("sti", options(nostack)); }
        slot.result.store(if user_ok { calculate(start,count) } else { u64::MAX }, Ordering::Relaxed);
        seq = cmd;
        wake_seen = wakes;
        slot.completed.store(cmd, Ordering::Release);
    }
}

// Called after BSP initialization, before publishing terminal readiness.
// A sleeping AP can be woken later without another SIPI or reinitialization.
pub fn runtime_ready() -> bool {
    let cpus = RUNTIME_CPUS.load(Ordering::Acquire) as usize;
    if cpus == 0 || cpus > MAX_CPUS { return false; }
    let rate = unsafe { timer::calibrated_tsc_rate() };
    for slot in &SLOTS[..cpus-1] {
        if slot.completed.load(Ordering::Acquire)!=STOP || !unsafe { wait(rate, 2_000_000, || slot.idle_entries.load(Ordering::Acquire)>slot.idle_returns.load(Ordering::Acquire)) } { return false; }
    }
    line("SMP RUNTIME READY CPUS: ",cpus as u64);
    serial::line("SMP_RUNTIME_READY");
    true
}

// BSP-owned asynchronous controller for the existing bounded AP jobs. The
// terminal services one step per iteration; never spin for AP publication or
// completion here. Only BSP allocates/reclaims. On failure keep roots alive.
const DEPTH: usize = crate::ap_ring3::QUEUE_DEPTH;
#[derive(Clone, Copy, PartialEq, Eq)]
enum ProbePhase { Idle, Prepare, Arrive, Drain, Failed }
pub(crate) struct RuntimeProbe {
    phase: ProbePhase,
    cpus: usize,
    round: u64,
    seq: u64,
    rate: u64,
    since: u64,
    before: [u64; MAX_CPUS-1],
    spaces: [[Option<paging::UserSpace>; DEPTH]; MAX_CPUS-1],
    published: [usize; MAX_CPUS-1],
    live_enqueues: usize,
    checksum: u64,
    polls: u64,
}
impl RuntimeProbe {
    pub(crate) const fn new() -> Self {
        Self { phase: ProbePhase::Idle, cpus:0, round:0, seq:0, rate:0, since:0,
            before:[0;MAX_CPUS-1], spaces:[const { [const { None };DEPTH] };MAX_CPUS-1],
            published:[0;MAX_CPUS-1], live_enqueues:0, checksum:0, polls:0 }
    }
    pub(crate) fn active(&self) -> bool { self.phase!=ProbePhase::Idle }
    fn owner_ok(&self) -> bool {
        (unsafe { paging::current_cr3() }) == SHARED.root.load(Ordering::Acquire)
            && (__cpuid(1).ebx >> 24) as u64 == BSP_ID.load(Ordering::Relaxed)
    }
    fn arm(&mut self, phase: ProbePhase) {
        self.phase=phase;
        self.since=unsafe { timer::tsc() };
    }
    fn seed(&self, i: usize, j: usize) -> u64 {
        0x5100_0000 + (self.round*MAX_CPUS as u64+i as u64)*DEPTH as u64+j as u64
    }
    pub(crate) fn start(&mut self) -> bool {
        if self.active() || !self.owner_ok() || crate::ap_ring3::elf_busy() { return false; }
        self.cpus=RUNTIME_CPUS.load(Ordering::Acquire) as usize;
        self.rate=unsafe { timer::calibrated_tsc_rate() };
        if self.cpus==0 || self.cpus>MAX_CPUS || self.rate==0 { return false; }
        self.round=0;
        self.arm(ProbePhase::Prepare);
        true
    }
    // Emit only on the existing failure path. Lane and job are one-based;
    // zero means not applicable. Sequence is the last armed probe sequence.
    fn failure(&self, code: u64, lane: usize, job: usize) -> bool {
        let phase = match self.phase {
            ProbePhase::Idle => 0, ProbePhase::Prepare => 1,
            ProbePhase::Arrive => 2, ProbePhase::Drain => 3, ProbePhase::Failed => 4,
        };
        serial::line("");
        serial::write("SMP_RUNTIME_PROBE_ERROR ROUND="); serial::number(self.round);
        serial::write(" PHASE="); serial::number(phase);
        serial::write(" SEQ="); serial::number(self.seq);
        serial::write(" CODE="); serial::number(code);
        serial::write(" LANE="); serial::number(lane as u64);
        line(" JOB=", job as u64);
        false
    }
    fn publish(&mut self, frames: &mut crate::allocator::Frames, i: usize, j: usize) -> bool {
        let free=frames.remaining();
        let seed=self.seed(i,j);
        if self.spaces[i][j].is_some() || self.published[i]!=j { return self.failure(10,i+1,j+1); }
        let Some(space)=(unsafe { crate::ap_ring3::prepare(frames,i,j,seed) }) else { return self.failure(11,i+1,j+1); };
        let pages=space.pages.len() as u64;
        self.spaces[i][j]=Some(space);
        self.published[i]+=1;
        // Other BSP work may allocate between polls, not during this operation.
        if free.checked_sub(pages)!=Some(frames.remaining()) { return self.failure(12,i+1,j+1); }
        true
    }
    pub(crate) fn poll(&mut self, frames: &mut crate::allocator::Frames) -> bool {
        if self.phase==ProbePhase::Idle { return true; }
        if self.phase==ProbePhase::Failed { return false; }
        if !self.owner_ok() {
            self.failure(1,0,0);
            self.phase=ProbePhase::Failed; return false;
        }
        if (unsafe { timer::tsc() }).wrapping_sub(self.since)>=self.rate.saturating_mul(2) {
            self.failure(2,0,0);
            self.phase=ProbePhase::Failed; return false;
        }
        if !self.step(frames) { self.phase=ProbePhase::Failed; return false; }
        true
    }
    fn step(&mut self, frames: &mut crate::allocator::Frames) -> bool {
        let cpus=self.cpus;
        let rate=self.rate;
        let initial=if self.round==0 { DEPTH } else { 1 };
        match self.phase {
            ProbePhase::Prepare => {
                let previous=RUNTIME_SEQ.load(Ordering::Relaxed);
                let expected_previous=runtime_completed_command(previous);
                for (i,slot) in SLOTS[..cpus-1].iter().enumerate() {
                    if slot.completed.load(Ordering::Acquire)!=expected_previous { return self.failure(20,i+1,0); }
                    if slot.idle_entries.load(Ordering::Acquire)<=slot.idle_returns.load(Ordering::Acquire) { return true; }
                }
                let Some(seq)=previous.checked_add(1).filter(|&n|n!=STOP) else { return self.failure(21,0,0); };
                self.seq=seq;
                self.polls=0;
                self.live_enqueues=0;
                self.published=[0;MAX_CPUS-1];
                RUNTIME_ARRIVED.store(0,Ordering::Relaxed);
                for i in 0..cpus-1 {
                    for j in 0..initial { if !self.publish(frames,i,j) { return false; } }
                    let after_prepare=frames.remaining();
                    if crate::ap_ring3::drained(i).is_some() { return self.failure(22,i+1,0); }
                    if unsafe { crate::ap_ring3::prepare(frames,i,DEPTH,0) }.is_some() { return self.failure(23,i+1,DEPTH+1); }
                    if frames.remaining()!=after_prepare { return self.failure(24,i+1,0); }
                }
                let base=unsafe { timer::MMIO_BASE };
                for (i,slot) in SLOTS[..cpus-1].iter().enumerate() {
                    self.before[i]=slot.idle_returns.load(Ordering::Acquire);
                    let (start,count)=job(self.round*cpus as u64+i as u64+1);
                    slot.input.store(start,Ordering::Relaxed);
                    slot.count.store(count,Ordering::Relaxed);
                    if !unsafe { post(slot,rate,base,seq) } { return self.failure(25,i+1,0); }
                }
                self.arm(ProbePhase::Arrive);
            }
            ProbePhase::Arrive => {
                if RUNTIME_ARRIVED.load(Ordering::Acquire)!=(cpus-1) as u64 { return true; }
                RUNTIME_RELEASE.store(self.seq,Ordering::Release);
                let (start,count)=job(self.round*cpus as u64);
                if !unsafe { crate::runtime_context::run(0,BSP_ID.load(Ordering::Relaxed) as u8,self.seq) } { return self.failure(30,0,0); }
                self.checksum=calculate(start,count);
                if self.checksum!=expected(start,count) { return self.failure(31,0,0); }
                // Return to the ordinary event loop before polling completions.
                self.arm(ProbePhase::Drain);
            }
            ProbePhase::Drain => {
                self.polls=self.polls.saturating_add(1);
                for i in 0..cpus-1 {
                    let j=self.published[i];
                    if j<DEPTH && crate::ap_ring3::awaiting(i,j) {
                        if !self.publish(frames,i,j) { return false; }
                        self.live_enqueues+=1;
                        self.arm(ProbePhase::Drain);
                        return true; // one live publication per terminal iteration
                    }
                }
                let seq=self.seq;
                if !SLOTS[..cpus-1].iter().all(|slot| slot.completed.load(Ordering::Acquire)==seq) { return true; }
                if self.live_enqueues!=(cpus-1)*(DEPTH-initial) { return self.failure(40,0,0); }
                if self.polls==0 { return self.failure(41,0,0); }
                let mut checksum=self.checksum;
                for (i,slot) in SLOTS[..cpus-1].iter().enumerate() {
                    if slot.idle_returns.load(Ordering::Acquire)<=self.before[i] { return self.failure(42,i+1,0); }
                    let (start,count)=job(self.round*cpus as u64+i as u64+1);
                    let result=slot.result.load(Ordering::Relaxed);
                    if result!=expected(start,count) { return self.failure(43,i+1,0); }
                    checksum=checksum.wrapping_add(result);
                }
                // All APs acknowledged their kernel root before any reclaim.
                serial::line("");
                let mut exits=0usize;
                let mut preemptions=0usize;
                for i in 0..cpus-1 {
                    let Some(drained)=crate::ap_ring3::drained(i) else { return self.failure(44,i+1,0); };
                    let Some(slices)=crate::ap_ring3::preemptions(i) else { return self.failure(45,i+1,0); };
                    preemptions+=slices;
                    let Some(trace)=crate::ap_ring3::dispatch_trace(i) else { return self.failure(46,i+1,0); };
                    serial::write("SMP RUNTIME AP RR LANE: "); serial::number((i+1) as u64);
                    line(" TRACE: ",trace as u64);
                    for j in 0..DEPTH {
                        let seed=self.seed(i,j);
                        let Some(space)=self.spaces[i][j].take() else { return self.failure(47,i+1,j+1); };
                        let free=frames.remaining();
                        let pages=space.pages.len() as u64;
                        if !unsafe { crate::ap_ring3::reclaim(frames,i,j,space,seed) } { return self.failure(48,i+1,j+1); }
                        if free.checked_add(pages)!=Some(frames.remaining()) { return self.failure(49,i+1,j+1); }
                    }
                    exits+=drained;
                    serial::write("SMP RUNTIME AP QUEUE LANE: "); serial::number((i+1) as u64);
                    line(" JOBS: ",drained as u64);
                }
                if exits!=(cpus-1)*DEPTH { return self.failure(50,0,0); }
                if preemptions!=4*(cpus-1) { return self.failure(51,0,0); }
                RUNTIME_SEQ.store(seq,Ordering::Release);
                line("SMP RUNTIME AP RING3 EXITS: ",exits as u64);
                line("SMP RUNTIME AP LIVE ENQUEUES: ",self.live_enqueues as u64);
                line("SMP RUNTIME AP PREEMPTIONS: ",preemptions as u64);
                line("SMP RUNTIME BSP POLLS: ",self.polls);
                line("SMP RUNTIME ROUND CPUS: ",cpus as u64);
                line("SMP RUNTIME CHECKSUM: ",checksum);
                let mode=crate::runtime_context::xstate_mode(0);
                if mode!=1 && mode!=2 { return self.failure(52,0,0); }
                for index in 0..cpus {
                    if crate::runtime_context::xstate_mode(index)!=mode { return self.failure(53,index,0); }
                    serial::write("ZEROOS_P2_XSTATE CPU="); serial::number(index as u64);
                    line(" MODE=",mode as u64);
                    if mode==2 {
                        line("ZEROOS_P2_XSTATE_SWITCH CPU=",index as u64);
                        line("ZEROOS_P2_XSTATE_ALL_YMM CPU=",index as u64);
                    }
                }
                line("SMP RUNTIME CONTEXT CPUS: ",cpus as u64);
                line("SMP RUNTIME CONTEXT SWITCHES: ",6*cpus as u64);
                if self.round==0 {
                    self.round=1;
                    self.arm(ProbePhase::Prepare);
                } else {
                    serial::line("SMP_RUNTIME_CONTEXT_OK");
                    serial::line("SMP_RUNTIME_AP_RING3_OK");
                    serial::line("SMP_RUNTIME_AP_QUEUE_OK");
                    serial::line("SMP_RUNTIME_AP_LIVE_QUEUE_OK");
                    serial::line("SMP_RUNTIME_AP_PREEMPT_OK");
                    serial::line("SMP_RUNTIME_AP_ROUND_ROBIN_OK");
                    serial::line("SMP_RUNTIME_AP_ASYNC_OK");
                    serial::line("SMP_RUNTIME_PROBE_OK");
                    self.phase=ProbePhase::Idle;
                }
            }
            _ => return self.failure(99,0,0),
        }
        true
    }
}
// Each directed IPI is acknowledged by an actual reply IPI, not a software INT.
// Only one request is outstanding, so delivery coalescing cannot hide a loss.
// Always restore BSP IF=0, including on failure, before the next self-test.
unsafe fn ipi_test(ap_count: usize, rate: u64, base: u64, bsp: u8) -> bool {
    asm!("sti", options(nostack));
    let ok = ipi_exchange(ap_count, rate, base, bsp);
    asm!("cli", options(nostack));
    ok
}
unsafe fn ipi_exchange(ap_count: usize, rate: u64, base: u64, bsp: u8) -> bool {
    let counter = &IPI_HITS[bsp as usize];
    if counter.load(Ordering::Acquire) != 0 { return false; }
    let mut expected_bsp = 0;
    for round in 1..=IPI_ROUNDS {
        expected_bsp += 1;
        if !ipi(base, rate, bsp, IPI_VECTOR as u32)
            || !wait(rate, 2_000_000, || counter.load(Ordering::Acquire) == expected_bsp)
            || ipi_in_service(base) { return false; }
        for slot in &SLOTS[..ap_count] {
            let id = slot.id.load(Ordering::Relaxed) as u8;
            expected_bsp += 1;
            if !ipi(base, rate, id, IPI_VECTOR as u32)
                || !wait(rate, 2_000_000, || slot.ipi_ack.load(Ordering::Acquire) == round && counter.load(Ordering::Acquire) == expected_bsp)
                || IPI_HITS[id as usize].load(Ordering::Acquire) != round || ipi_in_service(base) {
                line("SMP IPI TIMEOUT OR MISMATCH ID: ", id as u64); return false;
            }
        }
    }
    for slot in &SLOTS[..ap_count] {
        let id = slot.id.load(Ordering::Relaxed);
        if slot.ipi_ack.load(Ordering::Acquire) != IPI_ROUNDS || IPI_HITS[id as usize].load(Ordering::Acquire) != IPI_ROUNDS { return false; }
        line("SMP IPI AP ID: ", id);
    }
    let total = IPI_HITS.iter().map(|n| n.load(Ordering::Acquire)).sum::<u64>();
    if counter.load(Ordering::Acquire) != expected_bsp || total != IPI_ROUNDS * (1 + 2 * ap_count as u64) { return false; }
    line("SMP IPI BSP RX: ", expected_bsp);
    line("SMP IPI ROUNDTRIPS: ", IPI_ROUNDS * ap_count as u64);
    line("SMP IPI TOTAL IRQ: ", total);
    serial::line("SMP_IPI_SELF_SEND_SELF_TEST_OK");
    serial::line("SMP_IPI_ROUNDTRIP_SELF_TEST_OK");
    serial::line("SMP_IPI_EOI_SELF_TEST_OK");
    true
}
// One outstanding command per AP. No allocation or shared mutable references.
// BSP owns dispatch; each AP owns its result slot.
fn job(index: u64) -> (u64, u64) { (1000 * (index + 1), 256 + 17 * index) }
fn calculate(start: u64, count: u64) -> u64 {
    let mut total = 0u64;
    for i in 0..count {
        let n = start.wrapping_add(i);
        total = total.wrapping_add(n.wrapping_mul(n));
    }
    total
}
// Independent closed-form oracle; inputs bounded by ROUNDS * MAX_CPUS.
fn expected(start: u64, count: u64) -> u64 {
    fn prefix(n: u64) -> u64 { n * (n + 1) * (2 * n + 1) / 6 }
    prefix(start + count - 1) - prefix(start - 1)
}
// Single producer; release publication precedes the MMIO doorbell. The AP
// gates each command on a distinct received IRQ, including STOP. No coalescing.
unsafe fn post(slot: &Slot, rate: u64, base: u64, cmd: u64) -> bool {
    slot.command.store(cmd, Ordering::Release);
    fence(Ordering::SeqCst);
    ipi(base, rate, slot.id.load(Ordering::Relaxed) as u8, WAKE_VECTOR as u32)
}

unsafe fn shootdown_test(ap_count: usize, rate: u64, base: u64) -> bool {
    let Some((va, old, new)) = paging::shootdown_page() else { return false; };
    for i in 0..=ap_count {
        atomic_word(old, TEST_WORD+i).store(OLD_VALUE, Ordering::Release);
        atomic_word(new, TEST_WORD+i).store(NEW_VALUE, Ordering::Release);
    }
    // Prime the old translation on every CPU; wait until each AP has entered idle.
    let mut before_wake = [0u64; MAX_CPUS-1];
    for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
        if !wait(rate, 2_000_000, || slot.idle_entries.load(Ordering::Acquire) > slot.idle_returns.load(Ordering::Acquire)) { return false; }
        before_wake[i] = slot.idle_returns.load(Ordering::Acquire);
        slot.input.store((i+1) as u64, Ordering::Relaxed);
        if !post(slot, rate, base, PRIME) { return false; }
    }
    if atomic_word(va, TEST_WORD).load(Ordering::Acquire) != OLD_VALUE { return false; }
    for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
        if !wait(rate, 2_000_000, || slot.completed.load(Ordering::Acquire)==PRIME)
            || slot.result.load(Ordering::Relaxed)!=OLD_VALUE
            || slot.idle_returns.load(Ordering::Acquire)<=before_wake[i] { return false; }
    }
    serial::line("SMP_IDLE_WAKE_SELF_TEST_OK");
    serial::line("SMP_TLB_PRIME_SELF_TEST_OK");
    // APs are quiescent with respect to the alias; no access between PRIME and FLUSH.
    if !paging::remap_shootdown_page() { return false; }
    fence(Ordering::SeqCst);
    for slot in &SLOTS[..ap_count] { if !post(slot, rate, base, FLUSH) { return false; } }
    if atomic_word(va, TEST_WORD).load(Ordering::Acquire)!=NEW_VALUE { return false; }
    atomic_word(va, TEST_WORD).store(NEW_VALUE ^ 1, Ordering::Release);
    for slot in &SLOTS[..ap_count] {
        if !wait(rate, 2_000_000, || slot.completed.load(Ordering::Acquire)==FLUSH)
            || slot.result.load(Ordering::Relaxed)!=NEW_VALUE { return false; }
    }
    for i in 0..=ap_count {
        if atomic_word(old, TEST_WORD+i).load(Ordering::Acquire)!=OLD_VALUE
            || atomic_word(new, TEST_WORD+i).load(Ordering::Acquire)!=(NEW_VALUE ^ (i as u64 + 1)) { return false; }
    }
    line("SMP TLB ACK CPUS: ", (ap_count+1) as u64);
    serial::line("SMP_TLB_SHOOTDOWN_SELF_TEST_OK");
    true
}
unsafe fn stop_aps(ap_count: usize, rate: u64, base: u64) -> bool {
    for slot in &SLOTS[..ap_count] { if !post(slot, rate, base, STOP) { return false; } }
    for slot in &SLOTS[..ap_count] {
        if !wait(rate, 2_000_000, || slot.completed.load(Ordering::Acquire) == STOP) { line("SMP STOP TIMEOUT ID: ",slot.id.load(Ordering::Relaxed));return false; }
    }
    true
}

unsafe fn dispatch_test(ap_count: usize, rate: u64, base: u64) -> bool {
    let cpus = (ap_count + 1) as u64;
    let mut jobs = 0u64;
    let mut checksum = 0u64;
    for round in 0..ROUNDS {
        let seq = round + FLUSH + 1;
        for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
            if slot.completed.load(Ordering::Acquire) != round + FLUSH { return false; }
            let (start, count) = job(round * cpus + i as u64 + 1);
            slot.input.store(start, Ordering::Relaxed);
            slot.count.store(count, Ordering::Relaxed);
            if !post(slot, rate, base, seq) { return false; }
        }
        let (start, count) = job(round * cpus);
        let result = calculate(start, count);
        if result != expected(start, count) { return false; }
        checksum = checksum.wrapping_add(result);
        jobs += 1;
        for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
            if !wait(rate, 2_000_000, || slot.completed.load(Ordering::Acquire) == seq) { return false; }
            let (start, count) = job(round * cpus + i as u64 + 1);
            let result = slot.result.load(Ordering::Relaxed);
            if result != expected(start, count) { return false; }
            checksum = checksum.wrapping_add(result);
            jobs += 1;
        }
    }
    if jobs != cpus * ROUNDS { return false; }
    line("SMP DISPATCH JOBS: ", jobs);
    line("SMP DISPATCH CHECKSUM: ", checksum);
    serial::line("SMP_DISPATCH_REUSE_SELF_TEST_OK");
    if !schedule_test(ap_count, rate, base) { serial::line("SMP SCHED TEST FAILED"); return false; }
    if !preempt_test(ap_count, rate, base) { serial::line("SMP PREEMPT TEST FAILED"); return false; }
    if !migration_test(ap_count, rate, base) { serial::line("SMP MIGRATION TEST FAILED"); return false; }
    if !unified_test(ap_count, rate, base) { serial::line("SMP UNIFIED TEST FAILED"); return false; }
    if !stop_aps(ap_count, rate, base) { return false; }
    let mut wakes = 0;
    let mut idle_aps = 0;
    for slot in &SLOTS[..ap_count] {
        let id = slot.id.load(Ordering::Relaxed) as usize;
        let n = WAKE_HITS[id].load(Ordering::Acquire);
        if n != ROUNDS + 7 || slot.idle_returns.load(Ordering::Acquire)==0 { return false; }
        wakes += n;
        idle_aps += 1;
    }
    line("SMP IDLE AP CPUS: ", idle_aps);
    line("SMP WAKE IRQ COUNT: ", wakes);
    serial::line("SMP_WAKE_DELIVERY_SELF_TEST_OK");
    line("SMP STOP ACKS: ", ap_count as u64);
    serial::line("SMP_DISPATCH_STOP_SELF_TEST_OK");
    serial::line("SMP_DISPATCH_SELF_TEST_OK");
    true
}

// Dispatch the same weighted policy concurrently on every CPU. All task
// contexts remain CPU-local; the first task on each CPU joins a shared barrier.
unsafe fn schedule_test(ap_count: usize, rate: u64, base: u64) -> bool {
    if !smp_scheduler::configure(ap_count+1) { return false; }
    for slot in &SLOTS[..ap_count] {
        if slot.completed.load(Ordering::Acquire)!=SCHEDULE-1 || !post(slot, rate, base, SCHEDULE) { return false; }
    }
    let bsp = BSP_ID.load(Ordering::Relaxed) as u8;
    if !smp_scheduler::run(0, bsp) || !smp_scheduler::verify(0, bsp) { return false; }
    line("SMP SCHED CPU ID: ", bsp as u64);
    for (i, slot) in SLOTS[..ap_count].iter().enumerate() {
        if !wait(rate, 4_000_000, || slot.completed.load(Ordering::Acquire)==SCHEDULE)
            || slot.result.load(Ordering::Relaxed)!=1
            || !smp_scheduler::verify(i+1, slot.id.load(Ordering::Relaxed) as u8) { return false; }
        line("SMP SCHED CPU ID: ", slot.id.load(Ordering::Relaxed));
    }
    if !smp_scheduler::all_arrived() { return false; }
    let cpus = (ap_count+1) as u64;
    line("SMP SCHED CPUS: ", cpus);
    line("SMP SCHED THREADS: ", cpus * 3);
    line("SMP SCHED DISPATCHES: ", cpus * 8);
    line("SMP SCHED REGISTER PROBES: ", cpus * 5);
    serial::line("SMP_SCHED_BARRIER_SELF_TEST_OK");
    serial::line("SMP_SCHED_CONTEXT_SELF_TEST_OK");
    serial::line("SMP_SCHED_LIFECYCLE_SELF_TEST_OK");
    serial::line("SMP_SCHED_SELF_TEST_OK");
    true
}

fn preempt_failure(code:u64,index:usize,cpus:usize)->bool {
    serial::line("");
    serial::write("SMP_PREEMPT_ERROR CODE=");serial::number(code);
    line(" LANE=",index as u64);
    for lane in 0..cpus {
        let [detail,count,current,done,failed,a,b,stall,quantum,elapsed,pending]=smp_preempt::preempt_error(lane);
        serial::write("SMP_PREEMPT_LANE_ERROR LANE=");serial::number(lane as u64);
        serial::write(" DETAIL=");serial::number(detail);
        serial::write(" IRQ=");serial::number(count);
        serial::write(" CURRENT=");serial::number(current);
        serial::write(" DONE=");serial::number(done);
        serial::write(" FAILED=");serial::number(failed);
        serial::write(" A=");serial::number(a);
        serial::write(" B=");serial::number(b);
        serial::write(" STALL_IRQ=");serial::number(stall>>8);
        serial::write(" STALL_WORKER=");serial::number(stall&255);
        serial::write(" QUANTUM_RELOAD=");serial::number(quantum);
        serial::write(" STALL_ELAPSED_TSC=");serial::number(elapsed);
        line(" STALL_PENDING_BEFORE_ARM=",pending);
    }
    false
}
unsafe fn preempt_test(ap_count: usize, rate: u64, base: u64) -> bool {
    if !smp_preempt::configure(ap_count+1) { return preempt_failure(1,0,ap_count+1); }
    for (i,slot) in SLOTS[..ap_count].iter().enumerate() {
        if slot.completed.load(Ordering::Acquire)!=SCHEDULE {return preempt_failure(2,i+1,ap_count+1);}
        if !post(slot,rate,base,PREEMPT) {return preempt_failure(3,i+1,ap_count+1);}
    }
    let bsp = BSP_ID.load(Ordering::Relaxed) as u8;
    if !smp_preempt::run(0,bsp) { return preempt_failure(4,0,ap_count+1); }
    let mut total=0;
    for i in 0..=ap_count {
        let id = if i==0 { bsp } else {
            let slot=&SLOTS[i-1];
            if !wait(rate,4_000_000,|| slot.completed.load(Ordering::Acquire)==PREEMPT) {return preempt_failure(5,i,ap_count+1);}
            if slot.result.load(Ordering::Relaxed)!=1 {return preempt_failure(6,i,ap_count+1);}
            slot.id.load(Ordering::Relaxed) as u8
        };
        let Some((count,a,b))=smp_preempt::verify(i,id) else { return preempt_failure(7,i,ap_count+1); };
        if count!=9 || a==0 || b==0 { return preempt_failure(8,i,ap_count+1); }
        total+=count;
        line("SMP PREEMPT CPU ID: ",id as u64);
        line("SMP PREEMPT WORK A: ",a);
        line("SMP PREEMPT WORK B: ",b);
    }
    line("SMP PREEMPT CPUS: ",(ap_count+1) as u64);
    line("SMP PREEMPT IRQS: ",total);
    serial::line("SMP_PREEMPT_PROGRESS_SELF_TEST_OK");
    serial::line("SMP_PREEMPT_CONTEXT_SELF_TEST_OK");
    serial::line("SMP_PREEMPT_RETURN_SELF_TEST_OK");
    serial::line("SMP_PREEMPT_SELF_TEST_OK");
    true
}

unsafe fn migration_test(ap_count: usize, rate: u64, base: u64) -> bool {
    let bsp=BSP_ID.load(Ordering::Relaxed) as u8;
    if !smp_migration::prepare(ap_count+1,bsp) { return false; }
    for slot in &SLOTS[..ap_count] {
        if slot.completed.load(Ordering::Acquire)!=PREEMPT || !post(slot,rate,base,MIGRATE) { return false; }
    }
    if !smp_migration::run(0,bsp) || !smp_migration::verify(0,bsp) { return false; }
    line("SMP MIGRATION CPU ID: ",bsp as u64);
    for (i,slot) in SLOTS[..ap_count].iter().enumerate() {
        let id=slot.id.load(Ordering::Relaxed) as u8;
        if !wait(rate,4_000_000,||slot.completed.load(Ordering::Acquire)==MIGRATE)
            || slot.result.load(Ordering::Relaxed)!=1 || !smp_migration::verify(i+1,id) { return false; }
        line("SMP MIGRATION CPU ID: ",id as u64);
    }
    let Some((count,migrated))=smp_migration::totals(ap_count+1,bsp) else { return false; };
    line("SMP MIGRATION THREADS: ",count as u64);
    line("SMP MIGRATION MOVED: ",migrated as u64);
    line("SMP MIGRATION PROBES: ",count as u64);
    serial::line("SMP_MIGRATION_BALANCE_SELF_TEST_OK");
    serial::line("SMP_MIGRATION_CONTEXT_SELF_TEST_OK");
    serial::line("SMP_MIGRATION_SELF_TEST_OK");
    true
}

fn unified_failure(code:u64,index:usize,cpus:usize)->bool {
    serial::line("");
    serial::write("SMP_UNIFIED_ERROR CODE=");serial::number(code);
    line(" LANE=",index as u64);
    for lane in 0..cpus {
        let (detail,failed)=smp_preempt::unified_error(lane);
        if detail!=0 || failed!=0 {
            serial::write("SMP_UNIFIED_LANE_ERROR LANE=");serial::number(lane as u64);
            serial::write(" DETAIL=");serial::number(detail);
            line(" FAILED=",failed);
        }
    }
    false
}
unsafe fn unified_test(ap_count: usize,rate:u64,base:u64)->bool {
    let bsp=BSP_ID.load(Ordering::Relaxed) as u8;
    let cpus=ap_count+1;
    if !smp_preempt::prime_unified(cpus,bsp){return unified_failure(1,0,cpus);}
    for (i,slot) in SLOTS[..ap_count].iter().enumerate() {
        if slot.completed.load(Ordering::Acquire)!=MIGRATE {return unified_failure(2,i+1,cpus);}
        if !post(slot,rate,base,UNIFIED){return unified_failure(3,i+1,cpus);}
    }
    if !smp_preempt::run_unified(0,bsp) {return unified_failure(4,0,cpus);}
    if !smp_preempt::verify_unified(0,bsp){return unified_failure(5,0,cpus);}
    line("SMP UNIFIED CPU ID: ",bsp as u64);
    for (i,slot) in SLOTS[..ap_count].iter().enumerate(){
        let id=slot.id.load(Ordering::Relaxed) as u8;
        if id==bsp {return unified_failure(6,i+1,cpus);}
        if !wait(rate,4_000_000,||slot.completed.load(Ordering::Acquire)==UNIFIED) {return unified_failure(7,i+1,cpus);}
        if slot.result.load(Ordering::Relaxed)!=1 {return unified_failure(8,i+1,cpus);}
        if !smp_preempt::verify_unified(i+1,id){return unified_failure(9,i+1,cpus);}
        line("SMP UNIFIED CPU ID: ",id as u64);
    }
    line("SMP UNIFIED THREADS: ",(2*cpus) as u64);
    line("SMP UNIFIED MOVED: ",(2*ap_count) as u64);
    line("SMP UNIFIED PRIME IRQS: ",(3*cpus) as u64);
    line("SMP UNIFIED RESUME IRQS: ",(7*cpus) as u64);
    line("SMP UNIFIED HIGH SLICES: ",(4*cpus) as u64);
    line("SMP UNIFIED NORMAL SLICES: ",(2*cpus) as u64);
    serial::line("SMP_UNIFIED_IRQ_MIGRATION_SELF_TEST_OK");
    serial::line("SMP_UNIFIED_WEIGHT_SELF_TEST_OK");
    serial::line("SMP_UNIFIED_SELF_TEST_OK");
    true
}

// B diagnostic only: select one already-idle non-BSP AP without changing the
// legacy RuntimeProbe epoch or queue. No second allocator and no new scheduler.
pub(crate) fn elf_target() -> Option<u8> {
    if crate::ap_ring3::elf_busy() {return None;}
    let id=first_runtime_ap()?;
    let slot=&SLOTS[0];
    if slot.idle_entries.load(Ordering::Acquire)<=slot.idle_returns.load(Ordering::Acquire) {return None;}
    Some(id)
}
pub(crate) fn runtime_ap_id(index:usize)->Option<u8> {
    if index==0 || index>=MAX_CPUS || index>=RUNTIME_CPUS.load(Ordering::Acquire) as usize {return None;}
    let id=SLOTS[index-1].id.load(Ordering::Acquire);
    (id<256 && id!=BSP_ID.load(Ordering::Relaxed)).then_some(id as u8)
}
pub(crate) fn runtime_ap_index(id:u8)->Option<usize> {
    (1..MAX_CPUS).find(|&index|runtime_ap_id(index)==Some(id))
}
pub(crate) fn acknowledged_ap(index:usize)->Option<u8> {
    let id=runtime_ap_id(index)?;
    let completed=runtime_completed_command(RUNTIME_SEQ.load(Ordering::Acquire));
    let slot=&SLOTS[index-1];
    if slot.command.load(Ordering::Acquire)!=completed
        || slot.completed.load(Ordering::Acquire)!=completed {return None;}
    Some(id)
}
pub(crate) fn first_runtime_ap()->Option<u8> {acknowledged_ap(1)}
pub(crate) fn runtime_elf_target(index:usize)->Option<u8> {
    let id=acknowledged_ap(index)?;
    if crate::ap_ring3::elf_lane_busy(index) {return None;}
    let slot=&SLOTS[index-1];
    if slot.idle_entries.load(Ordering::Acquire)<=slot.idle_returns.load(Ordering::Acquire) {return None;}
    Some(id)
}
pub(crate) fn has_runtime_ap() -> bool { RUNTIME_CPUS.load(Ordering::Acquire)>1 }
pub(crate) fn post_elf(job:crate::ap_ring3::ElfJob) -> bool {
    let target=if job.runtime {runtime_ap_index(job.key.apic).and_then(runtime_elf_target)} else {elf_target()};
    if target!=Some(job.key.apic) || unsafe { paging::current_cr3() }!=SHARED.root.load(Ordering::Acquire)
        || (__cpuid(1).ebx>>24) as u64!=BSP_ID.load(Ordering::Relaxed) { return false; }
    let rate=unsafe { timer::calibrated_tsc_rate() };
    if rate==0 { return false; }
    if !unsafe { crate::ap_ring3::publish_elf_job(job) } { return false; }
    // Once published, even IPI failure cannot release the task's pages.
    fence(Ordering::SeqCst);
    if !unsafe { ipi(timer::MMIO_BASE,rate,job.key.apic,WAKE_VECTOR as u32) } { crate::halt(); }
    true
}

// One diagnostic runtime transaction, after the accepted ELF migration and
// before other terminal work. The old/new frames are allocator-owned RAM,
// not the permanently reserved boot shootdown frames. Only BSP and one AP
// touch this supervisor alias. Other runtime jobs remain excluded by the
// sole BSP terminal controller. This is not a general all-address-space
// shootdown or an interrupt-time CPL3 invalidation handler.
static TLB_REQUEST: AtomicU64 = AtomicU64::new(0);
static TLB_ACK: AtomicU64 = AtomicU64::new(0);
static TLB_TARGET: AtomicU64 = AtomicU64::new(256);
static TLB_ROOT: AtomicU64 = AtomicU64::new(0);
static TLB_VALUE: AtomicU64 = AtomicU64::new(0);
const TLB_OLD_VALUE: u64 = 41;
const TLB_NEW_VALUE: u64 = 73;

fn runtime_tlb_pending(id: u8) -> bool {
    let request = TLB_REQUEST.load(Ordering::Acquire);
    request != TLB_ACK.load(Ordering::Acquire)
        && TLB_TARGET.load(Ordering::Relaxed) == id as u64
}

// AP runtime mailbox handler, on the shared kernel root. The BSP never
// accesses AP-local state. Request generation 1 primes a translation; 2
// invalidates before reading the replacement; 3 invalidates the removal.
// No read of an unmapped address and no AP allocator/serial access.
fn run_runtime_tlb(id: u8) -> bool {
    let request = TLB_REQUEST.load(Ordering::Acquire);
    let previous = TLB_ACK.load(Ordering::Acquire);
    if previous.checked_add(1) != Some(request) || TLB_TARGET.load(Ordering::Relaxed) != id as u64
        || unsafe { paging::current_cr3() } != TLB_ROOT.load(Ordering::Relaxed) { return false; }
    let Some(va) = paging::runtime_tlb_alias() else { return false; };
    let value = match request {
        1 => unsafe { read_volatile(va as *const u64) },
        2 => unsafe { paging::invalidate_local(va); read_volatile(va as *const u64) },
        3 => { unsafe { paging::invalidate_local(va); } 0 },
        _ => return false,
    };
    TLB_VALUE.store(value, Ordering::Relaxed);
    TLB_ACK.store(request, Ordering::Release);
    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TlbPhase { Prime, Hold, Flush, Unmap }

pub(crate) struct RuntimeTlbProbe {
    target: u8, root: u64, old: u64, new: u64,
    free: u64, allocated: u64, rate: u64, since: u64, phase: TlbPhase,
}

impl RuntimeTlbProbe {
    fn owner_ok(&self) -> bool {
        (unsafe { paging::current_cr3() == self.root })
            && (__cpuid(1).ebx >> 24) as u64 == BSP_ID.load(Ordering::Relaxed)
            && RUNTIME_SEQ.load(Ordering::Acquire) == RUNTIME_TAG
            && TLB_TARGET.load(Ordering::Relaxed) == self.target as u64
            && TLB_ROOT.load(Ordering::Relaxed) == self.root
    }

    fn event(&self, name: &str, generation: u64, value: u64) {
        serial::write("ZEROOS_P2_TLB "); serial::write(name);
        for (label, n) in [(" APIC=", self.target as u64), (" GEN=", generation),
            (" ROOT=", self.root), (" VALUE=", value)] {
            serial::write(label); serial::number(n);
        }
        serial::line("");
    }

    fn publish(&self, generation: u64) -> bool {
        if TLB_ACK.load(Ordering::Acquire).checked_add(1) != Some(generation)
            || TLB_REQUEST.load(Ordering::Acquire).checked_add(1) != Some(generation)
            || elf_target() != Some(self.target) { return false; }
        TLB_REQUEST.store(generation, Ordering::Release);
        true
    }

    fn wake(&self) -> bool {
        if elf_target() != Some(self.target) { return false; }
        fence(Ordering::SeqCst);
        unsafe { ipi(timer::MMIO_BASE, self.rate, self.target, WAKE_VECTOR as u32) }
    }

    fn retained(&self, frames: &crate::allocator::Frames) -> bool {
        self.free.checked_sub(2) == Some(frames.remaining())
            && self.allocated.checked_add(2) == frames.audit_allocated()
            && unsafe { read_volatile(self.old as *const u64) == TLB_OLD_VALUE
                && read_volatile(self.new as *const u64) == TLB_NEW_VALUE }
    }

    fn arm(&mut self, phase: TlbPhase) {
        self.phase = phase;
        self.since = unsafe { timer::tsc() };
    }

    pub(crate) fn start(frames: &mut crate::allocator::Frames) -> Result<Option<Self>, ()> {
        let Some(target) = elf_target() else { return Ok(None); };
        let root = SHARED.root.load(Ordering::Acquire);
        let rate = unsafe { timer::calibrated_tsc_rate() };
        if rate == 0 || unsafe { paging::current_cr3() } != root
            || (__cpuid(1).ebx >> 24) as u64 != BSP_ID.load(Ordering::Relaxed)
            || TLB_REQUEST.load(Ordering::Acquire) != 0 || TLB_ACK.load(Ordering::Acquire) != 0
            || TLB_TARGET.load(Ordering::Relaxed) != 256 { return Err(()); }
        let free = frames.remaining();
        let allocated = frames.audit_allocated().ok_or(())?;
        let old = frames.allocate().ok_or(())?;
        let new = frames.allocate().ok_or(())?;
        if old == new { return Err(()); }
        // Allocation failures or any uncertain mapping/ACK fail closed in
        // the terminal; no release on an error path, even after unmapping.
        unsafe {
            if !paging::replace_runtime_tlb_alias(None, Some(old)) { return Err(()); }
            write_volatile(old as *mut u64, TLB_OLD_VALUE);
            if !paging::identity_writable(new) { return Err(()); }
            write_volatile(new as *mut u64, TLB_NEW_VALUE);
        }
        TLB_ROOT.store(root, Ordering::Relaxed);
        TLB_TARGET.store(target as u64, Ordering::Relaxed);
        let probe = Self { target, root, old, new, free, allocated, rate,
            since: unsafe { timer::tsc() }, phase: TlbPhase::Prime };
        if !probe.retained(frames) || !probe.publish(1) || !probe.wake() { return Err(()); }
        Ok(Some(probe))
    }

    pub(crate) fn poll(&mut self, frames: &mut crate::allocator::Frames) -> Result<bool, ()> {
        let elapsed = (unsafe { timer::tsc() }).wrapping_sub(self.since);
        if !self.owner_ok() || elapsed >= self.rate.saturating_mul(2) { return Err(()); }
        let ack = TLB_ACK.load(Ordering::Acquire);
        let va = paging::runtime_tlb_alias().ok_or(())?;
        match self.phase {
            TlbPhase::Prime => {
                if ack == 0 { return Ok(false); }
                if ack != 1 || TLB_VALUE.load(Ordering::Relaxed) != TLB_OLD_VALUE { return Err(()); }
                if elf_target() != Some(self.target) { return Ok(false); }
                if !self.retained(frames) || unsafe { read_volatile(va as *const u64) } != TLB_OLD_VALUE { return Err(()); }
                self.event("PRIME", 1, TLB_OLD_VALUE);
                if !unsafe { paging::replace_runtime_tlb_alias(Some(self.old), Some(self.new)) }
                    || unsafe { read_volatile(va as *const u64) } != TLB_NEW_VALUE
                    || !self.publish(2) { return Err(()); }
                self.event("REMAP", 2, TLB_NEW_VALUE);
                // Deliberately delay this doorbell. The previous real ACK is
                // stale for request 2. A bounded deadline expires without a
                // matching ACK; both frames must remain allocated. Then
                // deliver the SAME request, not a new generation.
                self.arm(TlbPhase::Hold);
            }
            TlbPhase::Hold => {
                if ack != 1 || TLB_REQUEST.load(Ordering::Acquire) != 2 { return Err(()); }
                if elapsed < (self.rate / 1000).max(1) { return Ok(false); }
                if !self.retained(frames) { return Err(()); }
                self.event("TIMEOUT_HELD", 2, 2);
                if !self.wake() { return Err(()); }
                self.arm(TlbPhase::Flush);
            }
            TlbPhase::Flush => {
                if ack == 1 { return Ok(false); }
                if ack != 2 || TLB_VALUE.load(Ordering::Relaxed) != TLB_NEW_VALUE { return Err(()); }
                if elf_target() != Some(self.target) { return Ok(false); }
                if !self.retained(frames) || unsafe { read_volatile(va as *const u64) } != TLB_NEW_VALUE { return Err(()); }
                self.event("FLUSH_ACK", 2, TLB_NEW_VALUE);
                if !unsafe { paging::replace_runtime_tlb_alias(Some(self.new), None) }
                    || !self.publish(3) || !self.wake() { return Err(()); }
                self.arm(TlbPhase::Unmap);
            }
            TlbPhase::Unmap => {
                if ack == 2 { return Ok(false); }
                if ack != 3 || TLB_VALUE.load(Ordering::Relaxed) != 0 || !self.retained(frames) { return Err(()); }
                self.event("UNMAP_ACK", 3, 0);
                // Neither CPU has a live reference through this alias now.
                // Keep both frames through the final exact ACK, then audit.
                if !unsafe { frames.release(self.old) && frames.release(self.new) }
                    || frames.remaining() != self.free || frames.audit_allocated() != Some(self.allocated) { return Err(()); }
                self.event("RECLAIM", 3, 2);
                return Ok(true);
            }
        }
        Ok(false)
    }
}
