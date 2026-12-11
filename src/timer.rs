//! BSP local APIC timer calibrated against PIT channel 2 on PC/QEMU.
//! Keep firmware xAPIC/x2APIC mode; do not enable interrupts on other CPUs.
use core::{arch::{asm, naked_asm, x86_64::__cpuid}, ptr::{read_volatile, write_volatile}, sync::atomic::{AtomicU64, Ordering}};
use crate::{cpu, paging, serial};

const VECTOR: u8 = 0x40;
const MASK: u32 = 1 << 16;
const PERIODIC: u32 = 1 << 17;
const LVT_TIMER: u32 = 0x320;
const INITIAL: u32 = 0x380;
const CURRENT: u32 = 0x390;
const PIT_HZ: u64 = 1_193_182;
const SAMPLE_COUNT: u16 = 23_864; // ~20 ms
const CHECK_COUNT: u16 = 59_659; // ~50 ms
const TARGET_HZ: u64 = 100;
const DIVIDE: u32 = 0x3e0;
static TICKS: AtomicU64 = AtomicU64::new(0);
// Zero means x2APIC. Otherwise this is the validated xAPIC virtual base.
pub(crate) static mut MMIO_BASE: u64 = 0;
// Written once by BSP calibration, before AP startup; read by local IRQ code.
pub(crate) static mut CAL_RELOAD: u32 = 0;
static mut CAL_TSC_RATE: u64 = 0;

// Interrupt gate: no Rust call, no SIMD, preserve every modified GPR.
// A real APIC IRQ has no error code. IRETQ restores the interrupted flags.
#[unsafe(naked)]
unsafe extern "efiapi" fn timer_irq() {
    naked_asm!(
        "push rax", "push rcx", "push rdx",
        "lock inc qword ptr [rip + {ticks}]",
        "mov rax, qword ptr [rip + {base}]", "test rax, rax", "jz 2f",
        "mov dword ptr [rax + 0xb0], 0", "jmp 3f",
        "2:", "mov ecx, 0x80b", "xor eax, eax", "xor edx, edx", "wrmsr",
        "3:", "pop rdx", "pop rcx", "pop rax", "iretq",
        ticks = sym TICKS, base = sym MMIO_BASE,
    );
}

// A spurious LAPIC interrupt does not need EOI.
#[unsafe(naked)]
unsafe extern "efiapi" fn spurious_irq() { naked_asm!("iretq"); }

unsafe fn rdmsr(index: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdmsr", in("ecx") index, out("eax") lo, out("edx") hi, options(nostack, preserves_flags));
    ((hi as u64) << 32) | lo as u64
}
unsafe fn wrmsr(index: u32, val: u64) {
    asm!("wrmsr", in("ecx") index, in("eax") val as u32, in("edx") (val >> 32) as u32, options(nostack, preserves_flags));
}
struct Lapic { base: u64 }
impl Lapic {
    unsafe fn read(&self, reg: u32) -> u32 {
        if self.base == 0 { rdmsr(0x800 + reg / 16) as u32 }
        else { read_volatile((self.base + reg as u64) as *const u32) }
    }
    unsafe fn write(&self, reg: u32, val: u32) {
        if self.base == 0 { wrmsr(0x800 + reg / 16, val as u64); }
        else { write_volatile((self.base + reg as u64) as *mut u32, val); }
    }
}
unsafe fn out(port: u16, val: u8) {
    asm!("out dx, al", in("dx") port, in("al") val, options(nostack, preserves_flags));
}
pub(crate) unsafe fn tsc() -> u64 {
    let (lo, hi): (u32, u32);
    asm!("lfence", "rdtsc", "lfence", out("eax") lo, out("edx") hi, options(nostack, preserves_flags));
    ((hi as u64) << 32) | lo as u64
}

unsafe fn input(port: u16) -> u8 {
    let val: u8;
    asm!("in al, dx", in("dx") port, out("al") val, options(nostack, preserves_flags));
    val
}

// Own channel 2 for calibration; disable speaker and lower GATE. Do not touch IRQ0.
unsafe fn pit_prepare(count: u16) -> bool {
    out(0x61, input(0x61) & !3);
    out(0x43, 0xb0); // channel 2, lobyte/hibyte, mode 0, binary
    out(0x42, count as u8);
    out(0x42, (count >> 8) as u8);
    input(0x61) & 0x20 == 0
}
unsafe fn pit_start() { out(0x61, (input(0x61) & !2) | 1); }
unsafe fn pit_stop() { out(0x61, input(0x61) & !3); }
unsafe fn pit_wait() -> bool {
    let start = tsc();
    for _ in 0..5_000_000 {
        if input(0x61) & 0x20 != 0 { return true; }
        if tsc().wrapping_sub(start) > 10_000_000_000 { break; }
        core::hint::spin_loop();
    }
    false
}

fn estimate_hz(delta: u64, count: u16) -> Option<u64> {
    if count == 0 || delta == 0 { return None; }
    delta.checked_mul(PIT_HZ)?.checked_add(count as u64 / 2).map(|v| v / count as u64)
}
fn median(mut samples: [u64; 3]) -> Option<u64> {
    samples.sort_unstable();
    let mid = samples[1];
    if mid == 0 || samples[2] - samples[0] > mid / 4 { return None; }
    Some(mid)
}

// APIC rate is the effective countdown frequency after divide-by-16.
// TSC rate is BSP-only, not a guarantee of invariant or synchronized TSC.
unsafe fn calibrate(apic: &Lapic) -> Option<(u64, u64, u32)> {
    let mut apic_hz = [0; 3];
    let mut tsc_hz = [0; 3];
    apic.write(DIVIDE, 0x3);
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    for i in 0..3 {
        if !pit_prepare(SAMPLE_COUNT) { pit_stop(); return None; }
        apic.write(INITIAL, u32::MAX);
        let before = apic.read(CURRENT);
        let start = tsc();
        pit_start();
        let ok = pit_wait();
        let end = tsc();
        let after = apic.read(CURRENT);
        apic.write(INITIAL, 0);
        pit_stop();
        if !ok || after == 0 || before <= after || end <= start { return None; }
        apic_hz[i] = estimate_hz((before - after) as u64, SAMPLE_COUNT)?;
        tsc_hz[i] = estimate_hz(end - start, SAMPLE_COUNT)?;
        serial::write("CAL SAMPLE APIC HZ: "); serial::number(apic_hz[i]); serial::line("");
        serial::write("CAL SAMPLE TSC HZ: "); serial::number(tsc_hz[i]); serial::line("");
    }
    let apic_rate = median(apic_hz)?;
    let tsc_rate = median(tsc_hz)?;
    let reload = (apic_rate + TARGET_HZ / 2) / TARGET_HZ;
    if reload == 0 || reload > u32::MAX as u64 { return None; }
    Some((apic_rate, tsc_rate, reload as u32))
}

/// Must be called once after IDT and paging setup, with IF=0, on the BSP.
/// QEMU q35 first: assumes firmware configured local APIC and IOAPIC masks.
/// Timer stopped and IF=0 on return. PIT channel 2 and speaker remain disabled.
pub unsafe fn self_test() -> bool {
    let features = __cpuid(1);
    if features.edx & ((1 << 9) | (1 << 5) | (1 << 4)) != ((1 << 9) | (1 << 5) | (1 << 4)) {
        serial::line("LAPIC: APIC/MSR/TSC unavailable"); return false;
    }
    let config = rdmsr(0x1b);
    if config & (1 << 11) == 0 { serial::line("LAPIC: disabled by firmware"); return false; }
    let base = if config & (1 << 10) != 0 {
        if features.ecx & (1 << 21) == 0 { return false; }
        0
    } else {
        let address = config & 0x000f_ffff_ffff_f000;
        if address == 0 || !paging::identity_writable(address) {
            serial::line("LAPIC: MMIO page not identity-mapped writable"); return false;
        }
        address
    };
    let apic = Lapic { base };
    write_volatile(core::ptr::addr_of_mut!(MMIO_BASE), base);
    let version = apic.read(0x30);
    if version == 0 || version == u32::MAX || ((version >> 16) & 0xff) < 3 {
        serial::line("LAPIC: unsupported version"); return false;
    }
    serial::line(if base == 0 { "LAPIC MODE: x2APIC" } else { "LAPIC MODE: xAPIC" });
    serial::write("LAPIC VERSION: "); serial::number(version as u64); serial::line("");
    // Stop any firmware timer and mask legacy PIC interrupts. Keep LINT1/NMI intact.
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    out(0x21, 0xff); out(0xa1, 0xff);
    apic.write(0x350, MASK | 0xfe); // LINT0
    let max_lvt = (version >> 16) & 0xff;
    if max_lvt >= 3 { apic.write(0x370, MASK | 0xfe); } // error
    if max_lvt >= 4 { apic.write(0x340, MASK | 0xfe); } // performance counter
    if max_lvt >= 5 { apic.write(0x330, MASK | 0xfe); } // thermal
    if max_lvt >= 6 { apic.write(0x2f0, MASK | 0xfe); } // CMCI
    cpu::install_irq(VECTOR, timer_irq);
    cpu::install_irq(0xff, spurious_irq);
    apic.write(0x80, 0); // task priority
    // Software enable, vector FF, normal EOI behavior; no reserved bits.
    apic.write(0xf0, 0x1ff);
    if apic.read(0xf0) & 0x1ff != 0x1ff { return false; }
    serial::line("LAPIC_SELF_TEST_OK");

    let Some((apic_rate, tsc_rate, reload)) = calibrate(&apic) else {
        serial::line("LAPIC CALIBRATION FAILED"); return false;
    };
    serial::write("CAL APIC HZ: "); serial::number(apic_rate); serial::line("");
    serial::write("CAL TSC HZ: "); serial::number(tsc_rate); serial::line("");
    serial::write("CAL RELOAD: "); serial::number(reload as u64); serial::line("");
    serial::line("TIMER_CALIBRATION_SELF_TEST_OK");

    // Independent ~50 ms PIT reference; preserve the 100 Hz / 4..=7 IRQ gate.
    // Arm the periodic timer with IF already enabled, then start the reference.
    // The old PIT-first ordering could consume the reference interval before
    // APIC was armed or IRQs enabled, especially if the host descheduled us.
    // Reject excessive arming skew rather than extend the window or retry.
    if !pit_prepare(CHECK_COUNT) { pit_stop(); return false; }
    TICKS.store(0, Ordering::Relaxed);
    apic.write(LVT_TIMER, PERIODIC | VECTOR as u32);
    asm!("sti", options(nostack));
    let arm_start = tsc();
    apic.write(INITIAL, reload);
    pit_start();
    let reference_start = tsc();
    let early = TICKS.load(Ordering::Relaxed);
    let ok = pit_wait();
    asm!("cli", options(nostack));
    let reference_end = tsc();
    let hits = TICKS.load(Ordering::Relaxed);
    let current = apic.read(CURRENT);
    let pending = apic.read(0x200 + u32::from(VECTOR / 32) * 0x10) & (1 << (VECTOR % 32)) != 0;
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    pit_stop();
    let stopped = apic.read(INITIAL) == 0;
    let arm = reference_start.wrapping_sub(arm_start);
    let elapsed = reference_end.wrapping_sub(reference_start);
    let limit = tsc_rate / 1000; // At most 1 ms setup skew; no early IRQ credit.
    serial::write("LAPIC IRQ WINDOW: ARM="); serial::number(arm);
    serial::write(" LIMIT="); serial::number(limit);
    serial::write(" ELAPSED="); serial::number(elapsed);
    serial::write(" EARLY="); serial::number(early);
    serial::write(" PIT="); serial::number(u64::from(ok));
    serial::write(" CURRENT="); serial::number(current as u64);
    serial::write(" PENDING="); serial::number(u64::from(pending));
    serial::write(" STOPPED="); serial::number(u64::from(stopped)); serial::line("");
    serial::write("LAPIC TIMER IRQ COUNT: "); serial::number(hits); serial::line("");
    if !ok || !(4..=7).contains(&hits) || !stopped || early != 0
        || arm == 0 || arm > limit || elapsed == 0 || current > reload { return false; }
    serial::line("LAPIC_TIMER_IRQ_SELF_TEST_OK");
    CAL_RELOAD = reload;
    CAL_TSC_RATE = tsc_rate;
    serial::line("TIMER_RATE_SELF_TEST_OK");
    true
}

// BSP only, IF=0 at entry and exit. Caller owns the alternate IRQ gate.
pub(crate) unsafe fn start_preempt(handler: unsafe extern "efiapi" fn()) -> Option<u64> {
    let reload = CAL_RELOAD;
    let rate = CAL_TSC_RATE;
    if reload == 0 || rate == 0 { return None; }
    let apic = Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    cpu::install_irq(VECTOR, handler);
    apic.write(LVT_TIMER, PERIODIC | VECTOR as u32);
    apic.write(INITIAL, reload);
    Some(rate)
}
// One-shot user quantum. IF remains clear until the Ring-3 IRETQ.
pub(crate) unsafe fn start_user_slice(handler: unsafe extern "efiapi" fn()) -> bool {
    if CAL_RELOAD == 0 || CAL_TSC_RATE == 0 { return false; }
    let apic = Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    cpu::install_irq(VECTOR, handler);
    apic.write(LVT_TIMER, VECTOR as u32);
    apic.write(INITIAL, CAL_RELOAD);
    true
}
pub(crate) unsafe fn stop_preempt() {
    let apic = Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    cpu::install_irq(VECTOR, timer_irq);
}

pub(crate) unsafe fn calibrated_tsc_rate() -> u64 { CAL_TSC_RATE }

// Per-CPU diagnostic timer, calibrated divisor and caller-selected reload. Caller IF=0.
pub(crate) unsafe fn start_smp_preempt(index: usize, handler: unsafe extern "efiapi" fn(),reload:u32) -> bool {
    if reload == 0 || CAL_TSC_RATE==0 || MMIO_BASE == 0 { return false; }
    let apic = Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    if index==0 {cpu::install_irq(VECTOR, handler);}
    else{apic.write(DIVIDE, 0x3);cpu::install_ap_irq(index-1, VECTOR, handler);}
    apic.write(LVT_TIMER, PERIODIC | VECTOR as u32);
    apic.write(INITIAL, reload);
    true
}
// AP-local one-shot user quantum; only owner installs the gate with IF=0.
pub(crate) unsafe fn start_ap_user_slice(index: usize, handler: unsafe extern "efiapi" fn()) -> bool {
    if index==0 || CAL_RELOAD==0 || MMIO_BASE==0 { return false; }
    let apic=Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER,MASK | VECTOR as u32);
    apic.write(INITIAL,0);
    apic.write(DIVIDE,0x3);
    cpu::install_ap_irq(index-1,VECTOR,handler);
    apic.write(LVT_TIMER,VECTOR as u32);
    apic.write(INITIAL,CAL_RELOAD);
    true
}
pub(crate) unsafe fn stop_smp_preempt(index: usize) {
    if index == 0 { stop_preempt(); return; }
    let apic = Lapic { base: MMIO_BASE };
    apic.write(LVT_TIMER, MASK | VECTOR as u32);
    apic.write(INITIAL, 0);
    // Leave the completed lane's IRQ handler for any already-pending IRQ.
}

/// BSP console-only idle wait. The calibrated local timer is a one-shot, not
/// a scheduler. IF is enabled only across HLT and restored to zero before
/// touching any device, user context, or DMA mapping. The existing timer IRQ
/// acknowledges the LAPIC and preserves all registers it modifies.
pub(crate) struct Idle { pub wakes: u64, pub elapsed_tsc: u64, pub hlt_tsc:u64, input_wake_reported:bool }
impl Idle {
    pub const fn new() -> Self { Self { wakes: 0, elapsed_tsc: 0, hlt_tsc:0, input_wake_reported:false } }
    pub fn wait(&mut self) {
        unsafe {
            let reload = CAL_RELOAD;
            if reload < 5 { core::hint::spin_loop(); return; }
            // Calibration uses 100 Hz; one fifth of that reload is ~2 ms.
            let apic = Lapic { base: MMIO_BASE };
            apic.write(LVT_TIMER, MASK | VECTOR as u32);
            apic.write(INITIAL, 0);
            apic.write(DIVIDE, 0x3);
            cpu::install_irq(VECTOR, timer_irq);
            let before = TICKS.load(Ordering::Relaxed);
            let start = tsc();
            apic.write(LVT_TIMER, VECTOR as u32);
            apic.write(INITIAL, reload / 5);
            let input_before=crate::keyboard::pending();
            // STI's interrupt shadow closes the interrupt-before-HLT race.
            let hlt_start=tsc();
            asm!("sti", "hlt", "cli", options(nostack));
            self.hlt_tsc=self.hlt_tsc.saturating_add(tsc().wrapping_sub(hlt_start));
            apic.write(LVT_TIMER, MASK | VECTOR as u32);
            apic.write(INITIAL, 0);
            let elapsed = tsc().wrapping_sub(start);
            if !self.input_wake_reported && !input_before && crate::keyboard::pending()
                && TICKS.load(Ordering::Relaxed)==before {
                self.input_wake_reported=true;
                serial::line("");
                serial::line("ZEROOS_P2_INPUT_IRQ_WAKE_OK");
            }
            // A spurious/other interrupt may wake HLT; count only timer IRQs.
            if TICKS.load(Ordering::Relaxed) != before && elapsed != 0 {
                self.wakes = self.wakes.saturating_add(1);
                self.elapsed_tsc = self.elapsed_tsc.saturating_add(elapsed);
                if self.wakes == 1 { serial::line("IDLE_TIMER_WAKE_OK"); }
            }
        }
    }
}


// Same calibrated guest TSC used throughout P2. The packed atomic idle
// snapshot carries elapsed microseconds and idle per-mille together, so BSP
// cannot observe a mixed AP sample. HLT duration includes IRQ return overhead.
pub(crate) fn ticks_us(ticks:u64,rate:u64)->u64 {
    if rate==0 {return 0;}
    ((ticks as u128*1_000_000)/rate as u128).min(u64::MAX as u128) as u64
}
pub(crate) fn pack_idle(hlt:u64,elapsed:u64,rate:u64)->u64 {
    if elapsed==0 || rate==0 || hlt>elapsed {return 0;}
    let us=ticks_us(elapsed,rate).min(u64::MAX>>10);
    let per_mille=(hlt as u128*1000/elapsed as u128) as u64;
    (us<<10)|per_mille
}
