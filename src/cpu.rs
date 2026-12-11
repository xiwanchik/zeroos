//! Boot CPU descriptor tables and exception entry. IRQs off during setup.
//! BSP/AP descriptor tables, TSS and dedicated IST stacks.
use core::{arch::{asm, naked_asm}, mem::size_of, ptr::{addr_of, addr_of_mut, read_volatile, write_volatile}};
use crate::serial;

const CODE: u16 = 0x08;
const DATA: u16 = 0x10;
const TSS_SELECTOR: u16 = 0x18;
const IST_TEST_VECTOR: u8 = 0x41;
const RUNTIME_ENTRY_VECTOR: usize = 0x54;
const STACK_BYTES: usize = 32 * 1024;
const BOOT_STACK_BYTES: usize = 128 * 1024;
#[repr(C, align(16))]
struct Stack<const N: usize>([u8; N]);
// Loader-owned image data, never included in the conventional-frame pool.
static mut BOOT_STACK: Stack<BOOT_STACK_BYTES> = Stack([0; BOOT_STACK_BYTES]);
static mut RING0_STACK: Stack<STACK_BYTES> = Stack([0; STACK_BYTES]);
// Four general slots plus one explicitly admitted HOME session slot.
pub const TASK_ENTRY_STACK_COUNT: usize = 5;
// BSP-only fixed slot pool in loader-owned supervisor image memory.
static mut TASK_ENTRY_STACKS: [Stack<STACK_BYTES>; TASK_ENTRY_STACK_COUNT] =
    [const { Stack([0; STACK_BYTES]) }; TASK_ENTRY_STACK_COUNT];

pub(crate) fn task_entry_stack_top(slot: usize) -> u64 {
    assert!(slot < TASK_ENTRY_STACK_COUNT);
    unsafe { addr_of!(TASK_ENTRY_STACKS).cast::<Stack<STACK_BYTES>>().add(slot) as u64 + STACK_BYTES as u64 }
}
fn default_entry_stack_top() -> u64 { unsafe { addr_of!(RING0_STACK.0) as u64 + STACK_BYTES as u64 } }
pub(crate) unsafe fn reset_task_entry_stack(slot: usize) {
    let top = task_entry_stack_top(slot);
    core::ptr::write_bytes((top - STACK_BYTES as u64) as *mut u8, 0, STACK_BYTES);
}
pub(crate) unsafe fn select_task_entry_stack(slot: usize) {
    addr_of_mut!(TSS.0.rsp).write_unaligned([task_entry_stack_top(slot), 0, 0]);
}
pub(crate) unsafe fn restore_entry_stack() {
    addr_of_mut!(TSS.0.rsp).write_unaligned([default_entry_stack_top(), 0, 0]);
}
pub(crate) fn default_entry_stack_selected() -> bool {
    unsafe { addr_of!(TSS.0.rsp).read_unaligned()[0] == default_entry_stack_top() }
}

// CPU-local active execution-context slot: the single owning APIC's supervisor
// context pointer, or zero when no slice is active on that logical CPU. The BSP
// and each AP own exactly one slot indexed by their APIC ID; another CPU never
// reads or writes a live slot. Bounds are checked before any access.
pub(crate) const ACTIVE_CONTEXT_SLOT_COUNT: usize = 256;
pub(crate) static mut ACTIVE_CONTEXT_SLOTS: [u64; ACTIVE_CONTEXT_SLOT_COUNT] = [0; ACTIVE_CONTEXT_SLOT_COUNT];
pub(crate) unsafe fn active_context_slot_for_apic(apic_id: u8) -> Option<u64> {
    let slot = apic_id as usize;
    if slot >= ACTIVE_CONTEXT_SLOT_COUNT { return None; }
    Some(addr_of!(ACTIVE_CONTEXT_SLOTS).cast::<u64>().add(slot) as u64)
}
/// Bounds-checked read of the owning CPU's live context token. Returns None
/// when the APIC ID is out of range (treat as no live execution, never panic).
pub(crate) unsafe fn read_active_context_slot(apic_id: u8) -> Option<u64> {
    let slot = apic_id as usize;
    if slot >= ACTIVE_CONTEXT_SLOT_COUNT { return None; }
    Some(read_volatile(addr_of!(ACTIVE_CONTEXT_SLOTS).cast::<u64>().add(slot)))
}
/// Bounds-checked write of the owning CPU's live context token. Returns None
/// when the APIC ID is out of range; the slot is left unchanged.
pub(crate) unsafe fn write_active_context_slot(apic_id: u8, value: u64) -> Option<()> {
    let slot = apic_id as usize;
    if slot >= ACTIVE_CONTEXT_SLOT_COUNT { return None; }
    write_volatile(addr_of_mut!(ACTIVE_CONTEXT_SLOTS).cast::<u64>().add(slot), value);
    Some(())
}
static mut DOUBLE_FAULT_STACK: Stack<STACK_BYTES> = Stack([0; STACK_BYTES]);
static mut IST_TEST_STACK: Stack<STACK_BYTES> = Stack([0; STACK_BYTES]);

pub fn boot_stack_top() -> usize {
    unsafe { addr_of!(BOOT_STACK.0) as usize + BOOT_STACK_BYTES }
}
pub fn on_boot_stack() -> bool {
    let sp: usize;
    unsafe { asm!("mov {}, rsp", out(reg) sp, options(nomem, nostack, preserves_flags)); }
    let top = boot_stack_top();
    sp >= top - BOOT_STACK_BYTES && sp < top
}

// Long-mode TSS: RSP0 at 4, IST1/IST2 at 36/44, I/O map base at 102.
#[repr(C, packed)]
struct Tss {
    reserved0: u32,
    rsp: [u64; 3],
    reserved1: u64,
    ist: [u64; 7],
    reserved2: u64,
    reserved3: u16,
    iomap_base: u16,
}
#[repr(C, align(16))]
struct AlignedTss(Tss);
static mut TSS: AlignedTss = AlignedTss(Tss {
    reserved0: 0, rsp: [0; 3], reserved1: 0, ist: [0; 7],
    reserved2: 0, reserved3: 0, iomap_base: 104,
});
const _: () = {
    assert!(size_of::<Tss>() == 104);
    assert!(core::mem::offset_of!(Tss, rsp) == 4);
    assert!(core::mem::offset_of!(Tss, ist) == 36);
    assert!(core::mem::offset_of!(Tss, iomap_base) == 102);
};

unsafe fn setup_tss() {
    let rsp0 = addr_of!(RING0_STACK.0) as u64 + STACK_BYTES as u64;
    let df = addr_of!(DOUBLE_FAULT_STACK.0) as u64 + STACK_BYTES as u64;
    let test = addr_of!(IST_TEST_STACK.0) as u64 + STACK_BYTES as u64;
    addr_of_mut!(TSS.0.rsp).write_unaligned([rsp0, 0, 0]);
    addr_of_mut!(TSS.0.ist).write_unaligned([df, test, rsp0, 0, 0, 0, 0]);
    let base = addr_of!(TSS.0) as u64;
    let limit = (size_of::<Tss>() - 1) as u64;
    // 16-byte available 64-bit TSS descriptor, byte granularity, DPL0.
    let low = (limit & 0xffff) | ((base & 0x00ff_ffff) << 16)
        | (0x89u64 << 40) | (((limit >> 16) & 0xf) << 48)
        | (((base >> 24) & 0xff) << 56);
    let entries = addr_of_mut!(GDT.0).cast::<u64>();
    entries.add(3).write(low);
    entries.add(4).write(base >> 32);
}
// Accessed bits pre-set: the processor need not write to the GDT.
#[repr(C, align(16))]
struct Gdt([u64; 7]);
// LTR sets the busy bit: the GDT must be writable.
static mut GDT: Gdt = Gdt([0, 0x00af_9b00_0000_ffff, 0x00cf_9300_0000_ffff, 0, 0,
        0x00cf_f300_0000_ffff, 0x00af_fb00_0000_ffff]);

#[repr(C, packed)]
struct TablePtr { limit: u16, base: u64 }
#[repr(C)]
#[derive(Clone, Copy)]
struct Gate { low: u16, selector: u16, ist: u8, attr: u8, mid: u16, high: u32, zero: u32 }
impl Gate {
    const EMPTY: Self = Self { low: 0, selector: 0, ist: 0, attr: 0, mid: 0, high: 0, zero: 0 };
    fn interrupt(handler: unsafe extern "efiapi" fn()) -> Self { Self::with_ist(handler, 0) }
    fn with_ist(handler: unsafe extern "efiapi" fn(), ist: u8) -> Self {
        let address = handler as usize as u64;
        Self { low: address as u16, selector: CODE, ist, attr: 0x8e,
            mid: (address >> 16) as u16, high: (address >> 32) as u32, zero: 0 }
    }
}
#[repr(C, align(16))]
struct Idt([Gate; 256]);
static mut IDT: Idt = Idt([Gate::EMPTY; 256]);
static mut BREAKPOINT_HITS: u64 = 0;
static mut IST_HANDLER_RSP: u64 = 0;
static mut IST_SAVED_RSP: u64 = 0;

// No error code for software INT 0x41. The long-mode frame is RIP, CS,
// RFLAGS, old RSP, old SS. Preserve every GPR and return via IRETQ.
#[unsafe(naked)]
unsafe extern "efiapi" fn ist_probe() {
    naked_asm!("mov qword ptr [rip + {actual}], rsp", "push rax",
        "mov rax, [rsp + 32]", "mov qword ptr [rip + {saved}], rax",
        "pop rax", "iretq", actual = sym IST_HANDLER_RSP, saved = sym IST_SAVED_RSP);
}

unsafe fn test_ist() -> bool {
    write_volatile(addr_of_mut!(IST_HANDLER_RSP), 0);
    write_volatile(addr_of_mut!(IST_SAVED_RSP), 0);
    let (before, after): (u64, u64);
    asm!("mov {before}, rsp", "int 0x41", "mov {after}, rsp",
        before = out(reg) before, after = out(reg) after);
    let top = addr_of!(IST_TEST_STACK.0) as u64 + STACK_BYTES as u64;
    let seen = read_volatile(addr_of!(IST_HANDLER_RSP));
    let saved = read_volatile(addr_of!(IST_SAVED_RSP));
    before == after && saved == before && seen >= top - STACK_BYTES as u64 && seen == top - 40
}
const _: () = { assert!(size_of::<TablePtr>() == 10); assert!(size_of::<Gate>() == 16); };

// No registers changed; the CPU restores flags and the interrupted stack.
#[unsafe(naked)]
unsafe extern "efiapi" fn breakpoint() {
    naked_asm!("inc qword ptr [rip + {hits}]", "iretq", hits = sym BREAKPOINT_HITS);
}

// Fatal exceptions never return. Normalize stack alignment and allocate the
// x64 EFI ABI home area before calling Rust. Do not rely on an error-code frame.
macro_rules! fatal_stub {
    ($name:ident, $vector:expr) => {
        #[unsafe(naked)]
        pub(crate) unsafe extern "efiapi" fn $name() {
            naked_asm!("cli", "cld", "mov ecx, {vector}", "and rsp, -16", "sub rsp, 32",
                "call {handler}", "ud2", vector = const $vector, handler = sym fatal);
        }
    };
}
fatal_stub!(divide, 0);
fatal_stub!(invalid_opcode, 6);
fatal_stub!(double_fault, 8);
fatal_stub!(general_protection, 13);
fatal_stub!(page_fault, 14);
fatal_stub!(unexpected, 255);

extern "efiapi" fn fatal(vector: u32) -> ! {
    serial::write("CPU_FATAL VECTOR: "); serial::number(vector as u64); serial::line("");
    if vector == 14 {
        let addr: u64;
        unsafe { asm!("mov {}, cr2", out(reg) addr, options(nomem, nostack, preserves_flags)); }
        serial::write("FAULT ADDRESS DEC: "); serial::number(addr); serial::line("");
    }
    crate::halt()
}

// Only legacy x87/SSE state is saved by the BSP task switcher. Disable user
// instructions and alternate entry paths whose state/entry points we do not own.
// This is an explicit P1 ABI limit, not a general hostile-code sandbox.
const USER_UNSUPPORTED_CR4: u64 = (1 << 16) | (1 << 18); // FSGSBASE, OSXSAVE
unsafe fn write_msr(msr: u32, value: u64) {
    asm!("wrmsr", in("ecx") msr, in("eax") value as u32, in("edx") (value >> 32) as u32,
        options(nostack, preserves_flags));
}
pub(crate) unsafe fn configure_user_abi() -> bool {
    let cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack, preserves_flags));
    if cr4 & USER_UNSUPPORTED_CR4 != 0 {
        asm!("mov cr4, {}", in(reg) cr4 & !USER_UNSUPPORTED_CR4, options(nostack, preserves_flags));
    }
    let efer = crate::paging::read_msr(0xc0000080);
    if efer & 1 != 0 { write_msr(0xc0000080, efer & !1); } // no SYSCALL entry
    if core::arch::x86_64::__cpuid(1).edx & (1 << 11) != 0 {
        write_msr(0x174, 0); // disable SYSENTER entry when SEP is advertised
    }
    user_abi_bounded()
}
pub(crate) unsafe fn user_abi_bounded() -> bool {
    let cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack, preserves_flags));
    cr4 & USER_UNSUPPORTED_CR4 == 0 && crate::paging::read_msr(0xc0000080) & 1 == 0
        && (core::arch::x86_64::__cpuid(1).edx & (1 << 11) == 0 || crate::paging::read_msr(0x174) == 0)
}

/// Must be called exactly once on the boot CPU, with maskable interrupts off.
pub unsafe fn init() -> bool {
    setup_tss();
    let gdtr = TablePtr { limit: (7 * size_of::<u64>() - 1) as u16, base: addr_of!(GDT.0) as u64 };
    let entries = addr_of_mut!(IDT.0).cast::<Gate>();
    for i in 0..256 { entries.add(i).write(Gate::interrupt(unexpected)); }
    for (vector, handler) in [(0, divide as unsafe extern "efiapi" fn()), (3, breakpoint),
        (6, invalid_opcode), (8, double_fault), (13, general_protection), (14, page_fault)] {
        entries.add(vector).write(Gate::interrupt(handler));
    }
    entries.add(8).write(Gate::with_ist(double_fault, 1));
    entries.add(IST_TEST_VECTOR as usize).write(Gate::with_ist(ist_probe, 2));
    entries.add(RUNTIME_ENTRY_VECTOR).write(Gate::with_ist(ap_ist_probe, 3));
    let idtr = TablePtr { limit: 4095, base: entries as u64 };
    // Keep stack balanced; do not claim nostack or preserves_flags.
    asm!("lgdt [{gdt}]", "push 8", "lea rax, [rip + 2f]", "push rax", "retfq", "2:",
        "mov ax, 16", "mov ds, ax", "mov es, ax", "mov ss, ax",
        "mov ax, 24", "ltr ax", "lidt [{idt}]",
        gdt = in(reg) &gdtr, idt = in(reg) &idtr, out("rax") _);
    let mut actual_gdt = TablePtr { limit: 0, base: 0 };
    let mut actual_idt = TablePtr { limit: 0, base: 0 };
    let (cs, ss): (u16, u16);
    asm!("sgdt [{gdt}]", "sidt [{idt}]", "mov {cs:x}, cs", "mov {ss:x}, ss",
        gdt = in(reg) &mut actual_gdt, idt = in(reg) &mut actual_idt,
        cs = out(reg) cs, ss = out(reg) ss, options(nostack, preserves_flags));
    if actual_gdt.base != gdtr.base || actual_gdt.limit != gdtr.limit || cs != CODE || ss != DATA {
        return false;
    }
    serial::line("GDT_SELF_TEST_OK");
    if actual_idt.base != idtr.base || actual_idt.limit != idtr.limit { return false; }
    serial::line("IDT_SELF_TEST_OK");
    let tr: u16;
    asm!("str {tr:x}", tr = out(reg) tr, options(nomem, nostack, preserves_flags));
    let descriptor = read_volatile(addr_of!(GDT.0).cast::<u64>().add(3));
    if tr != TSS_SELECTOR || (descriptor >> 40) & 0xff != 0x8b { return false; }
    serial::line("TSS_SELF_TEST_OK");
    if !test_ist() { return false; }
    serial::line("IST_SWITCH_SELF_TEST_OK");
    write_volatile(addr_of_mut!(BREAKPOINT_HITS), 0);
    asm!("int3");
    asm!("int3");
    if read_volatile(addr_of!(BREAKPOINT_HITS)) != 2 { return false; }
    serial::line("INT3_SELF_TEST_OK");
    configure_user_abi()
}

/// Install a maskable IRQ gate after init, on the BSP, with IF=0.
pub unsafe fn install_irq(vector: u8, handler: unsafe extern "efiapi" fn()) {
    assert!(vector >= 32);
    addr_of_mut!(IDT.0).cast::<Gate>().add(vector as usize).write(Gate::interrupt(handler));
}

// Per-AP descriptors never alias the BSP tables or another AP's TSS.
// APs keep IF=0 during setup; local IRQ gates can be installed before STI.
const AP_MAX: usize = 15;
const AP_IST_BYTES: usize = 8192;
struct ApLocal {
    gdt: Gdt, idt: Idt, tss: AlignedTss,
    emergency: Stack<AP_IST_BYTES>, probe: Stack<AP_IST_BYTES>, entry: Stack<STACK_BYTES>,
}
impl ApLocal {
    const fn new() -> Self {
        Self { gdt: Gdt([0, 0x00af_9b00_0000_ffff, 0x00cf_9300_0000_ffff, 0, 0,
        0x00cf_f300_0000_ffff, 0x00af_fb00_0000_ffff]),
            idt: Idt([Gate::EMPTY; 256]), tss: AlignedTss(Tss {
                reserved0: 0, rsp: [0; 3], reserved1: 0, ist: [0; 7],
                reserved2: 0, reserved3: 0, iomap_base: 104,
            }), emergency: Stack([0; AP_IST_BYTES]), probe: Stack([0; AP_IST_BYTES]), entry: Stack([0; STACK_BYTES]) }
    }
}
static mut AP_LOCALS: [ApLocal; AP_MAX] = [const { ApLocal::new() }; AP_MAX];
pub fn ap_storage() -> (u64, u64) {
    (addr_of!(AP_LOCALS) as u64, size_of::<[ApLocal; AP_MAX]>() as u64)
}
#[unsafe(naked)]
unsafe extern "efiapi" fn ap_fatal() {
    // Never use the shared serial port, heap or BSP exception counters here.
    naked_asm!("cli", "2:", "hlt", "jmp 2b");
}
#[unsafe(naked)]
unsafe extern "efiapi" fn ap_ist_probe() {
    // RAX is the intentional output of this software interrupt.
    naked_asm!("mov rax, rsp", "iretq");
}
pub fn ap_handlers_low() -> bool {
    (ap_fatal as *const () as u64) < (1u64 << 32)
        && (ap_ist_probe as *const () as u64) < (1u64 << 32)
}
/// Called once on each AP with its own stack and SSE enabled. Each index
/// has one writer; the BSP reads only the mailbox's atomic completion flag.
pub unsafe fn ap_init(index: usize, _stack_top: u64) -> bool {
    if index >= AP_MAX { return false; }
    let local = addr_of_mut!(AP_LOCALS).cast::<ApLocal>().add(index);
    let tss = addr_of_mut!((*local).tss.0);
    let emergency = addr_of!((*local).emergency.0) as u64 + AP_IST_BYTES as u64;
    let top = addr_of!((*local).probe.0) as u64 + AP_IST_BYTES as u64;
    let entry = addr_of!((*local).entry.0) as u64 + STACK_BYTES as u64;
    addr_of_mut!((*tss).rsp).write_unaligned([entry, 0, 0]);
    addr_of_mut!((*tss).ist).write_unaligned([emergency, top, entry, 0, 0, 0, 0]);
    let base = tss as u64;
    let gdt = addr_of_mut!((*local).gdt.0).cast::<u64>();
    let low = 103 | ((base & 0x00ff_ffff) << 16) | (0x89u64 << 40) | (((base >> 24) & 0xff) << 56);
    gdt.add(3).write(low);
    gdt.add(4).write(base >> 32);
    let idt = addr_of_mut!((*local).idt.0).cast::<Gate>();
    for i in 0..256 { idt.add(i).write(Gate::interrupt(ap_fatal)); }
    idt.add(8).write(Gate::with_ist(ap_fatal, 1));
    idt.add(0x42).write(Gate::with_ist(ap_ist_probe, 2));
    idt.add(RUNTIME_ENTRY_VECTOR).write(Gate::with_ist(ap_ist_probe, 3));
    let gdtr = TablePtr { limit: 55, base: gdt as u64 };
    let idtr = TablePtr { limit: 4095, base: idt as u64 };
    // CS/SS cache already contains the same descriptors from the SIPI GDT.
    asm!("lgdt [{gdt}]", "lidt [{idt}]", "mov ax, 24", "ltr ax",
        gdt = in(reg) &gdtr, idt = in(reg) &idtr, out("rax") _, options(nostack));
    let mut actual_gdt = TablePtr { limit: 0, base: 0 };
    let mut actual_idt = TablePtr { limit: 0, base: 0 };
    let tr: u16;
    asm!("sgdt [{gdt}]", "sidt [{idt}]", "str {tr:x}",
        gdt = in(reg) &mut actual_gdt, idt = in(reg) &mut actual_idt,
        tr = out(reg) tr, options(nostack, preserves_flags));
    if actual_gdt.base != gdtr.base || actual_gdt.limit != 55 || actual_idt.base != idtr.base
        || actual_idt.limit != 4095 || tr != TSS_SELECTOR || (read_volatile(gdt.add(3)) >> 40) & 0xff != 0x8b { return false; }
    let (before, after, seen): (u64, u64, u64);
    asm!("mov {before}, rsp", "int 0x42", "mov {after}, rsp",
        before = out(reg) before, after = out(reg) after, out("rax") seen);
    before == after && seen == top - 40
}

/// Owner CPU only, IF=0 and no user slice active. Verify the loaded tables,
/// RSP0 and a real IST3 entry/return on the reserved local entry stack.
/// IST3 is a DPL0 probe, not a user-callable gate.
// Validate CPU-local descriptor ownership even when BSP selected a task RSP0.
// Unlike runtime_entry_state, this does not require the default entry stack.
pub(crate) unsafe fn owns_runtime_idt(index:usize)->bool {
    let expected=if index==0 {addr_of!(IDT.0) as u64} else {
        if index>AP_MAX {return false;}
        let local=addr_of!(AP_LOCALS).cast::<ApLocal>().add(index-1);
        addr_of!((*local).idt.0) as u64
    };
    let mut idtr=TablePtr {limit:0,base:0};
    asm!("sidt [{}]",in(reg) &mut idtr,options(nostack,preserves_flags));
    idtr.limit==4095 && idtr.base==expected
}
pub(crate) unsafe fn runtime_entry_state(index: usize) -> bool {
    let (gdt, idt, tss, top) = if index == 0 {
        (addr_of!(GDT.0) as u64, addr_of!(IDT.0) as u64,
            addr_of!(TSS.0), default_entry_stack_top())
    } else {
        if index > AP_MAX { return false; }
        let local = addr_of!(AP_LOCALS).cast::<ApLocal>().add(index-1);
        (addr_of!((*local).gdt.0) as u64, addr_of!((*local).idt.0) as u64,
            addr_of!((*local).tss.0), addr_of!((*local).entry.0) as u64 + STACK_BYTES as u64)
    };
    let mut gdtr = TablePtr { limit: 0, base: 0 };
    let mut idtr = TablePtr { limit: 0, base: 0 };
    let tr: u16;
    let flags: u64;
    asm!("sgdt [{gdt}]", "sidt [{idt}]", "str {tr:x}", "pushfq", "pop {flags}",
        gdt = in(reg) &mut gdtr, idt = in(reg) &mut idtr,
        tr = out(reg) tr, flags = out(reg) flags, options(preserves_flags));
    if flags & 0x200 != 0 || gdtr.base != gdt || gdtr.limit != 55 || idtr.base != idt
        || idtr.limit != 4095 || tr != TSS_SELECTOR || !user_abi_bounded()
        || addr_of!((*tss).rsp).read_unaligned()[0] != top
        || addr_of!((*tss).ist).read_unaligned()[2] != top { return false; }
    let (before, after, seen): (u64, u64, u64);
    asm!("mov {before}, rsp", "int 0x54", "mov {after}, rsp",
        before = out(reg) before, after = out(reg) after, out("rax") seen);
    before == after && seen == top - 40
}

/// Install an AP-local maskable IRQ gate, only on its owning CPU with IF=0.
pub unsafe fn install_ap_irq(index: usize, vector: u8, handler: unsafe extern "efiapi" fn()) {
    assert!(index < AP_MAX && vector >= 32);
    let local = addr_of_mut!(AP_LOCALS).cast::<ApLocal>().add(index);
    addr_of_mut!((*local).idt.0).cast::<Gate>().add(vector as usize).write(Gate::interrupt(handler));
}

/// Owner AP only, IF=0. Restore the fail-closed gate after the bounded CPL3 job.
pub(crate) unsafe fn set_ap_user_gate(index: usize, handler: Option<unsafe extern "efiapi" fn()>) {
    assert!(index < AP_MAX);
    let local = addr_of_mut!(AP_LOCALS).cast::<ApLocal>().add(index);
    let mut gate = Gate::interrupt(handler.unwrap_or(ap_fatal));
    if handler.is_some() { gate.attr = 0xee; }
    addr_of_mut!((*local).idt.0).cast::<Gate>().add(0x80).write(gate);
}
pub(crate) unsafe fn set_ap_fault_gate(index:usize,vector:u8,handler:Option<unsafe extern "efiapi" fn()>) {
    assert!(index<AP_MAX && matches!(vector,0|1|3|4|5|6|7|10|11|12|13|14|16|17|19));
    let local=addr_of_mut!(AP_LOCALS).cast::<ApLocal>().add(index);
    let mut gate=Gate::interrupt(handler.unwrap_or(ap_fatal));
    if handler.is_some() && vector==3 {gate.attr=0xee;}
    addr_of_mut!((*local).idt.0).cast::<Gate>().add(vector as usize).write(gate);
}
pub(crate) unsafe fn ap_user_entry_top(index: usize) -> u64 {
    assert!(index < AP_MAX);
    let local = addr_of_mut!(AP_LOCALS).cast::<ApLocal>().add(index);
    addr_of!((*local).entry.0) as u64 + STACK_BYTES as u64
}

/// BSP-only, IF=0. Only vector 0x80 is callable from CPL3.
pub unsafe fn install_user_test_gates(pf: unsafe extern "efiapi" fn(), exit: unsafe extern "efiapi" fn()) {
    let entries = addr_of_mut!(IDT.0).cast::<Gate>();
    entries.add(14).write(Gate::interrupt(pf));
    let mut gate = Gate::interrupt(exit);
    gate.attr = 0xee;
    entries.add(0x80).write(gate);
}
/// Install process fault gates only while a BSP user process is active.
pub unsafe fn install_process_gates(de: unsafe extern "efiapi" fn(), ud: unsafe extern "efiapi" fn(), gp: unsafe extern "efiapi" fn(), pf: unsafe extern "efiapi" fn(), exit: unsafe extern "efiapi" fn()) {
    install_user_test_gates(pf, exit);
    let entries = addr_of_mut!(IDT.0).cast::<Gate>();
    entries.add(0).write(Gate::interrupt(de));
    entries.add(6).write(Gate::interrupt(ud));
    entries.add(13).write(Gate::interrupt(gp));
}
// Additional synchronous exception vectors (not NMI, DF, MC or IRQs).
pub(crate) const USER_EXTRA_FAULTS: [u8; 11] = [1, 3, 4, 5, 7, 10, 11, 12, 16, 17, 19];
pub(crate) unsafe fn install_extra_process_gates(handlers: [unsafe extern "efiapi" fn(); 11]) {
    let entries = addr_of_mut!(IDT.0).cast::<Gate>();
    for (vector, handler) in USER_EXTRA_FAULTS.into_iter().zip(handlers) {
        let mut gate = Gate::interrupt(handler);
        if vector == 3 { gate.attr = 0xee; } // INT3, never grant arbitrary INT vectors
        entries.add(vector as usize).write(gate);
    }
}
pub unsafe fn restore_user_test_gates() {
    let entries = addr_of_mut!(IDT.0).cast::<Gate>();
    entries.add(0).write(Gate::interrupt(divide));
    entries.add(6).write(Gate::interrupt(invalid_opcode));
    entries.add(13).write(Gate::interrupt(general_protection));
    entries.add(14).write(Gate::interrupt(page_fault));
    entries.add(0x80).write(Gate::interrupt(unexpected));
    for vector in USER_EXTRA_FAULTS {
        entries.add(vector as usize).write(Gate::interrupt(if vector == 3 { breakpoint } else { unexpected }));
    }
}
pub fn on_ring0_entry_stack(sp: u64) -> bool {
    // Only form a raw address; no reference, read or write to the mutable stack.
    let top = unsafe { addr_of!(RING0_STACK.0) as u64 + STACK_BYTES as u64 };
    sp >= top - STACK_BYTES as u64 && sp == top - 40
}
