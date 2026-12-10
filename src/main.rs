#![no_std]
#![no_main]

mod uefi;
mod serial;
mod screen;
mod memory;
mod cpu;
mod paging;
mod timer;
mod allocator;
mod heap;
mod thread;
mod scheduler;
mod preempt;
mod smp;
mod runtime_context;
mod ap_ring3;
mod smp_scheduler;
mod smp_preempt;
mod smp_migration;
mod user;
mod elf;
mod pci;
mod ahci;
mod block;
mod nvme;
mod fat16;
mod fat32;
mod gpt;
mod ntfs;
mod exfat;
mod ext2;
mod vfs;
mod package;
mod terminal;
mod applications;
mod files;
mod keyboard;
mod input;
mod mouse;
mod desktop;
mod alpha;
mod windows;
mod settings;
mod graphics;
mod render3d;
mod virtio_gpu;

use core::{arch::{asm, naked_asm}, panic::PanicInfo};
use uefi::{Handle, Status, SystemTable};

#[no_mangle]
extern "efiapi" fn efi_main(image: Handle, system: *mut SystemTable) -> Status {
    serial::init();
    serial::line("ZEROOS 0.30.7: UEFI ENTRY");
    if system.is_null() { return uefi::INVALID_PARAMETER; }
    let boot = unsafe { (*system).boot_services };
    if boot.is_null() { return uefi::INVALID_PARAMETER; }
    let frame = unsafe { uefi::framebuffer(boot) };
    serial::line(if frame.is_some() { "GOP: OK" } else { "GOP: UNAVAILABLE (serial only)" });
    let topology = match unsafe { smp::discover(system, boot) } {
        Some(t) => t, None => { serial::line("SMP_DISCOVERY_FAILED"); return uefi::INVALID_PARAMETER; }
    };
    match unsafe { uefi::exit_boot_services(image, boot) } {
        Ok(map) => {
            unsafe { asm!("cli", options(nomem, nostack)); }
            let context = BootContext { map, frame, topology };
            unsafe { enter_kernel_stack(&context, cpu::boot_stack_top()) }
        }
        Err(status) => {
            serial::write("EXIT_BOOT_SERVICES FAILED: ");
            serial::number(status as u64);
            serial::line("");
            // ExitBootServices may have partially shut down firmware. Do not return to it.
            halt()
        }
    }
}

struct BootContext { map: uefi::MemoryMap, frame: Option<screen::Frame>, topology: smp::Topology }

// UEFI x64 ABI: RCX=context, RDX=stack top. No return to the firmware stack.
// Keep the caller's context alive until kernel_on_stack moves it out.
#[unsafe(naked)]
unsafe extern "efiapi" fn enter_kernel_stack(_context: *const BootContext, _top: usize) -> ! {
    naked_asm!("mov rsp, rdx", "and rsp, -16", "sub rsp, 32", "cld",
        "call {entry}", "ud2", entry = sym kernel_on_stack);
}

unsafe extern "efiapi" fn kernel_on_stack(context: *const BootContext) -> ! {
    let BootContext { map, frame, topology } = core::ptr::read(context);
    kernel_main(map, frame, topology)
}

// Post-calibration BSP timings. Serial output is outside each measured interval.
pub(crate) fn boot_phase(name: &str, start: u64) -> u64 {
    let end = unsafe { timer::tsc() };
    serial::write("BOOT PROFILE "); serial::write(name); serial::write(" TSC: ");
    serial::number(end.wrapping_sub(start)); serial::line("");
    unsafe { timer::tsc() }
}

// QEMU fw_cfg PIO: selector LE, file directory fields BE. No DMA or writes
// to the data port; bounded directory walk, exact opt-in. Absent = normal.
unsafe fn diagnostic_boot() -> bool {
    unsafe fn select(key: u16) {
        asm!("out dx, ax", in("dx") 0x510u16, in("ax") key, options(nomem, nostack, preserves_flags));
    }
    unsafe fn read<const N: usize>() -> [u8; N] {
        let mut bytes = [0; N];
        for b in &mut bytes {
            let value: u8;
            asm!("in al, dx", in("dx") 0x511u16, out("al") value, options(nomem, nostack, preserves_flags));
            *b = value;
        }
        bytes
    }
    select(0);
    if read::<4>() != *b"QEMU" { return false; }
    select(0x19);
    let count = u32::from_be_bytes(read::<4>());
    if count > 256 { return false; }
    let name = b"opt/zeroos/boot-mode";
    for _ in 0..count {
        let item = read::<64>();
        if &item[8..8+name.len()] != name || item[8+name.len()] != 0 { continue; }
        let key = u16::from_be_bytes([item[4], item[5]]);
        let size = u32::from_be_bytes([item[0], item[1], item[2], item[3]]);
        if !(0x20..0x4000).contains(&key) || size != 10 { return false; }
        select(key);
        return read::<10>() == *b"diagnostic";
    }
    false
}

fn kernel_main(map: uefi::MemoryMap, frame: Option<screen::Frame>, topology: smp::Topology) -> ! {
    serial::line("EXIT_BOOT_SERVICES: OK");
    let diagnostic = unsafe { diagnostic_boot() };
    serial::line(if diagnostic { "BOOT_MODE_DIAGNOSTIC" } else { "BOOT_MODE_NORMAL" });
    if !cpu::on_boot_stack() { serial::line("STACK_SELF_TEST_FAILED"); halt(); }
    serial::line("KERNEL_STACK_SELF_TEST_OK");
    let stats = map.stats();
    serial::write("MEMORY DESCRIPTORS: "); serial::number(stats.descriptors as u64); serial::line("");
    serial::write("CONVENTIONAL MEMORY MIB: "); serial::number(stats.free_pages / 256); serial::line("");
    let mut allocator = match memory::EarlyAllocator::new(&map) {
        Some(a) => a,
        None => { serial::line("PMM: INVALID MEMORY MAP"); halt() }
    };
    serial::write("PMM USABLE PAGES: "); serial::number(allocator.remaining()); serial::line("");
    if diagnostic {
        if !memory::self_test(&mut allocator) { serial::line("PMM_SELF_TEST_FAILED"); halt(); }
        serial::line("PMM_SELF_TEST_OK");
    }
    if !unsafe { cpu::init() } { serial::line("CPU_SELF_TEST_FAILED"); halt(); }
    if !unsafe { paging::init(&mut allocator) } { serial::line("VMM_SELF_TEST_FAILED"); halt(); }
    serial::line("VMM_SELF_TEST_OK");
    if !unsafe { timer::self_test() } { serial::line("LAPIC_SELF_TEST_FAILED"); halt(); }
    serial::write("BOOT PROFILE TSC HZ: "); serial::number(unsafe { timer::calibrated_tsc_rate() }); serial::line("");
    let profile_start = unsafe { timer::tsc() };
    if !unsafe { pci::self_test() } { serial::line("PCI_SELF_TEST_FAILED"); halt(); }
    serial::line("PCI_SELF_TEST_OK");
    if !unsafe { pci::ecam_self_test(topology.ecam, &map) } { serial::line("PCI_ECAM_SELF_TEST_FAILED"); halt(); }
    serial::line("PCI_ECAM_SELF_TEST_OK");
    let Some(mut gpu) = (unsafe { virtio_gpu::self_test(&map, &mut allocator) }) else { serial::line("VIRTIO_GPU_SELF_TEST_FAILED"); halt(); };
    serial::line("VIRTIO_GPU_SELF_TEST_OK");
    let profile_start = boot_phase("PCI_GPU", profile_start);
    if !unsafe { pci::ahci_mmio_self_test(&map) } { serial::line("MMIO_SELF_TEST_FAILED"); halt(); }
    serial::line("MMIO_SELF_TEST_OK");
    if !unsafe { ahci::self_test(&map, &mut allocator) } { serial::line("AHCI_IDENTIFY_SELF_TEST_FAILED"); halt(); }
    serial::line("AHCI_IDENTIFY_SELF_TEST_OK");
    if diagnostic {
        if !unsafe { ahci::read_self_test(&map, &mut allocator) } { serial::line("AHCI_READ_SELF_TEST_FAILED"); halt(); }
        serial::line("AHCI_READ_SELF_TEST_OK");
    }
    let mut disk_app = [0u8;8192];
    let mut disk_app_len = 0usize;
    let mut catalog = files::Catalog::new();
    let Some(mut storage) = (unsafe { nvme::self_test(&map, &mut allocator, &mut disk_app, &mut disk_app_len, &mut catalog, diagnostic) }) else { serial::line("NVME_SELF_TEST_FAILED"); halt(); };
    serial::line("NVME_SELF_TEST_OK");
    let profile_start = boot_phase("STORAGE", profile_start);
    if !unsafe { smp::self_test(&topology, &mut allocator, diagnostic) } { serial::line("SMP_SELF_TEST_FAILED"); halt(); }
    serial::line("SMP_SELF_TEST_OK");
    let profile_start = boot_phase("SMP", profile_start);
    if diagnostic {
        if !unsafe { user::self_test(&mut allocator) } { serial::line("USER_SELF_TEST_FAILED"); halt(); }
        serial::line("USER_SELF_TEST_OK");
    }
    let Some(mut heap) = (unsafe { heap::Heap::new(&mut allocator) }) else { serial::line("HEAP_SELF_TEST_FAILED"); halt(); };
    let Some(mut frames) = (unsafe { allocator::Frames::new(&mut allocator) }) else { serial::line("FRAME_SELF_TEST_FAILED"); halt(); };
    if diagnostic {
        if !unsafe { allocator::self_test(&mut frames, heap.base()) } { serial::line("FRAME_SELF_TEST_FAILED"); halt(); }
        serial::line("FRAME_SELF_TEST_OK");
        if !unsafe { user::process_self_test(&mut frames) } { serial::line("PROCESS_SELF_TEST_FAILED"); halt(); }
        serial::line("PROCESS_SELF_TEST_OK");
        if !unsafe { user::process_fault_self_test(&mut frames) } { serial::line("PROCESS_FAULT_SELF_TEST_FAILED"); halt(); }
        serial::line("PROCESS_FAULT_SELF_TEST_OK");
        if !user::task_table_self_test(&mut frames) { serial::line("TASK_TABLE_SELF_TEST_FAILED"); halt(); }
        if !unsafe { user::resume_context_self_test(&mut frames) } { serial::line("USER_CONTEXT_SELF_TEST_FAILED"); halt(); }
        if !user::task_resume_self_test(&mut frames) { serial::line("TASK_RESUME_SELF_TEST_FAILED"); halt(); }
        if !user::task_timer_self_test(&mut frames) { serial::line("TASK_TIMER_SELF_TEST_FAILED"); halt(); }
        if !user::task_block_self_test(&mut frames) { serial::line("TASK_BLOCK_SELF_TEST_FAILED"); halt(); }
        if !user::task_elf_self_test(&mut frames, &disk_app[..disk_app_len]) { serial::line("TASK_ELF_SELF_TEST_FAILED"); halt(); }
        if !user::task_lifecycle_self_test(&mut frames, &disk_app[..disk_app_len]) { serial::line("TASK_LIFECYCLE_SELF_TEST_FAILED"); halt(); }
        if !package::self_test() { serial::line("PACKAGE_SELF_TEST_FAILED"); halt(); }
        if !user::task_qualification_self_test(&mut frames, &disk_app[..disk_app_len]) { serial::line("TASK_QUAL_SELF_TEST_FAILED"); halt(); }
        if !unsafe { user::elf_self_test(&mut frames) } { serial::line("ELF_SELF_TEST_FAILED"); halt(); }
        serial::line("ELF_SELF_TEST_OK");
        if !unsafe { user::elf_multi_self_test(&mut frames) } { serial::line("ELF_MULTI_SELF_TEST_FAILED"); halt(); }
        serial::line("ELF_MULTI_SELF_TEST_OK");
        if !unsafe { user::elf_native_self_test(&mut frames) } { serial::line("ELF_NATIVE_SELF_TEST_FAILED"); halt(); }
        serial::line("ELF_NATIVE_SELF_TEST_OK");
        if !unsafe { user::disk_app_self_test(&mut frames, &disk_app[..disk_app_len]) } { serial::line("DISK_APP_SELF_TEST_FAILED"); halt(); }
        serial::line("DISK_APP_SELF_TEST_OK");
        if !unsafe { heap::self_test(&mut heap) } { serial::line("HEAP_SELF_TEST_FAILED"); halt(); }
        serial::line("HEAP_SELF_TEST_OK");
        if !unsafe { thread::self_test() } { serial::line("THREAD_SELF_TEST_FAILED"); halt(); }
        if !unsafe { scheduler::self_test() } { serial::line("SCHED_SELF_TEST_FAILED"); halt(); }
        if !unsafe { preempt::self_test() } { serial::line("PREEMPT_SELF_TEST_FAILED"); halt(); }
        serial::line("PREEMPT_SELF_TEST_OK");
    }
    serial::write("FRAME FREE PAGES: "); serial::number(frames.remaining()); serial::line("");
    if !cpu::on_boot_stack() { serial::line("STACK_SELF_TEST_FAILED"); halt(); }
    serial::line("KERNEL_STACK_FINAL_SELF_TEST_OK");
    if diagnostic {
        if !terminal::self_test() { serial::line("TERMINAL_SELF_TEST_FAILED"); halt(); }
        if !mouse::self_test() { serial::line("MOUSE_SELF_TEST_FAILED"); halt(); }
    }
    serial::line(if diagnostic { "BOOT_DIAGNOSTICS_COMPLETE" } else { "BOOT_NORMAL_INIT_COMPLETE" });
    boot_phase("PROCESSES", profile_start);
    terminal::run(frame, &mut frames, &disk_app[..disk_app_len], &mut catalog, &mut storage, &mut gpu, diagnostic)
}

fn halt() -> ! {
    loop { unsafe { asm!("cli", "hlt", options(nomem, nostack)); } }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    serial::line("ZEROOS PANIC");
    halt()
}
