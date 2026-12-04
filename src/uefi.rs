//! Minimal x86-64 UEFI ABI. Firmware-owned pointers are used only before exit.
use core::{ffi::c_void, mem::{offset_of, size_of}, ptr};
use crate::screen::Frame;

pub type Status = usize;
pub type Handle = *mut c_void;
const ERROR: usize = 1 << (usize::BITS - 1);
pub const INVALID_PARAMETER: Status = ERROR | 2;
const SUCCESS: Status = 0;

#[repr(C)]
struct TableHeader { signature: u64, revision: u32, header_size: u32, crc32: u32, reserved: u32 }

#[repr(C)]
pub struct SystemTable {
    header: TableHeader,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: Handle,
    con_in: *mut c_void,
    console_out_handle: Handle,
    con_out: *mut c_void,
    stderr_handle: Handle,
    stderr: *mut c_void,
    runtime_services: *mut c_void,
    pub boot_services: *mut BootServices,
    number_of_table_entries: usize,
    configuration_table: *mut c_void,
}

type AllocatePages = unsafe extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status;
type GetMemoryMap = unsafe extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> Status;
type ExitBootServices = unsafe extern "efiapi" fn(Handle, usize) -> Status;
type LocateProtocol = unsafe extern "efiapi" fn(*const Guid, *mut c_void, *mut *mut c_void) -> Status;

#[repr(C)]
pub struct BootServices {
    header: TableHeader,
    before_allocate_pages: [usize; 2],
    allocate_pages: AllocatePages,
    free_pages: usize,
    get_memory_map: GetMemoryMap,
    before_exit_boot_services: [usize; 21],
    exit_boot_services: ExitBootServices,
    before_locate_protocol: [usize; 10],
    locate_protocol: LocateProtocol,
}

#[repr(C)]
pub(crate) struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }
const GOP: Guid = Guid { a: 0x9042a9de, b: 0x23dc, c: 0x4a38, d: [0x96,0xfb,0x7a,0xde,0xd0,0x80,0x51,0x6a] };

#[repr(C)]
struct GraphicsOutput { query_mode: usize, set_mode: usize, blt: usize, mode: *const GraphicsMode }
#[repr(C)]
struct GraphicsMode { max_mode: u32, mode: u32, info: *const ModeInfo, size_of_info: usize, base: u64, size: usize }
#[repr(C)]
struct ModeInfo { version: u32, width: u32, height: u32, format: u32, masks: [u32; 4], stride: u32 }

#[repr(C)]
struct MemoryDescriptor { kind: u32, pad: u32, physical_start: u64, virtual_start: u64, pages: u64, attributes: u64 }

// Fail compilation on an accidental ABI layout change.
const _: () = {
    assert!(size_of::<TableHeader>() == 24);
    assert!(offset_of!(SystemTable, boot_services) == 96);
    assert!(offset_of!(BootServices, allocate_pages) == 40);
    assert!(offset_of!(SystemTable, configuration_table) == 112);
    assert!(offset_of!(BootServices, get_memory_map) == 56);
    assert!(offset_of!(BootServices, exit_boot_services) == 232);
    assert!(offset_of!(BootServices, locate_protocol) == 320);
    assert!(size_of::<MemoryDescriptor>() == 40);
    assert!(offset_of!(GraphicsMode, base) == 24);
    assert!(offset_of!(ModeInfo, stride) == 32);
};

pub unsafe fn framebuffer(boot: *mut BootServices) -> Option<Frame> {
    let mut raw = ptr::null_mut();
    if ((*boot).locate_protocol)(&GOP, ptr::null_mut(), &mut raw) != SUCCESS || raw.is_null() { return None; }
    let gop = &*raw.cast::<GraphicsOutput>();
    let mode = gop.mode.as_ref()?;
    let info = mode.info.as_ref()?;
    if mode.size_of_info < size_of::<ModeInfo>() { return None; }
    Frame::new(mode.base as usize, mode.size, info.width as usize, info.height as usize, info.stride as usize, info.format)
}

const MAP_CAPACITY: usize = 256 * 1024;
#[repr(align(16))]
struct MapBuffer([u8; MAP_CAPACITY]);
static mut MAP: MapBuffer = MapBuffer([0; MAP_CAPACITY]);

pub struct MemoryMap { buffer: *const u8, bytes: usize, stride: usize }
#[derive(Clone, Copy)]
pub struct Region { pub kind: u32, pub start: u64, pub pages: u64, pub attributes: u64 }
pub struct MemoryStats { pub descriptors: usize, pub free_pages: u64 }
impl MemoryMap {
    pub fn len(&self) -> usize { self.bytes / self.stride }
    pub fn region(&self, index: usize) -> Option<Region> {
        if index >= self.len() { return None; }
        let d = unsafe { ptr::read_unaligned(self.buffer.add(index * self.stride).cast::<MemoryDescriptor>()) };
        Some(Region { kind: d.kind, start: d.physical_start, pages: d.pages, attributes: d.attributes })
    }
    pub fn stats(&self) -> MemoryStats {
        let descriptors = self.bytes / self.stride;
        let mut free_pages = 0u64;
        for i in 0..descriptors {
            let d = unsafe { ptr::read_unaligned(self.buffer.add(i * self.stride).cast::<MemoryDescriptor>()) };
            if d.kind == 7 { free_pages = free_pages.saturating_add(d.pages); } // EfiConventionalMemory
        }
        MemoryStats { descriptors, free_pages }
    }
}

pub unsafe fn exit_boot_services(image: Handle, boot: *mut BootServices) -> Result<MemoryMap, Status> {
    let buffer = ptr::addr_of_mut!(MAP.0).cast::<u8>();
    // No allocations, console calls or protocol calls between map and exit.
    for _ in 0..8 {
        let mut bytes = MAP_CAPACITY;
        let (mut key, mut stride, mut version) = (0usize, 0usize, 0u32);
        let status = ((*boot).get_memory_map)(&mut bytes, buffer, &mut key, &mut stride, &mut version);
        if status != SUCCESS { return Err(status); }
        if stride < size_of::<MemoryDescriptor>() || bytes > MAP_CAPACITY || bytes == 0 || bytes % stride != 0 || version != 1 {
            return Err(INVALID_PARAMETER);
        }
        let status = ((*boot).exit_boot_services)(image, key);
        if status == SUCCESS { return Ok(MemoryMap { buffer, bytes, stride }); }
        if status != INVALID_PARAMETER { return Err(status); }
    }
    Err(INVALID_PARAMETER)
}

// ACPI 2.0 configuration table GUID. Firmware owns these tables until exit;
// only a copied list of APIC IDs is retained.
#[repr(C)]
struct ConfigurationTable { guid: Guid, table: *const u8 }
pub unsafe fn acpi_rsdp(system: *mut SystemTable) -> Option<*const u8> {
    let st = &*system;
    if st.number_of_table_entries > 4096 || st.configuration_table.is_null() { return None; }
    let entries = st.configuration_table.cast::<ConfigurationTable>();
    for i in 0..st.number_of_table_entries {
        let entry = &*entries.add(i);
        let g = &entry.guid;
        if g.a == 0x8868e871 && g.b == 0xe4f1 && g.c == 0x11d3
            && g.d == [0xbc,0x22,0x00,0x80,0xc7,0x3c,0x88,0x81] && !entry.table.is_null() {
            return Some(entry.table);
        }
    }
    None
}
// Reserve a SIPI page below 640 KiB using firmware; never pick an arbitrary
// physical address or return it to the conventional-frame pool.
pub unsafe fn allocate_sipi_page(boot: *mut BootServices) -> Option<u64> {
    let mut address = 0x9ffffu64;
    if ((*boot).allocate_pages)(1, 2, 1, &mut address) != SUCCESS { return None; }
    if address < 0x1000 || address > 0x9f000 || address & 4095 != 0 { return None; }
    Some(address)
}
