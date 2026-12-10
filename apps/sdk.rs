//! ZeroOS native no_std SDK. Copy this file, abi.rs and native.ld with an app.
//! No kernel linking or host OS system-call compatibility.
use core::arch::asm;
#[path = "abi.rs"]
pub mod abi;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Error(pub i64);
pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Info {
    pub version: u64,
    pub features: u64,
    pub max_write: usize,
}

/// Native INT 0x80: RAX=number/result, RDX=argument, R8=argument.
/// # Safety
/// Caller must honor the selected syscall's pointer, capability and lifetime
/// contract. Returning calls preserve other registers; this is not Linux.
#[inline(always)]
pub unsafe fn raw_syscall(number: u64, arg: u64, len: u64) -> i64 {
    let result: u64;
    unsafe {
        asm!("int 0x80", inlateout("rax") number => result,
             in("rdx") arg, in("r8") len, options(nostack));
    }
    result as i64
}

#[inline]
fn result(value: i64) -> Result<u64> {
    if value < 0 { Err(Error(value)) } else { Ok(value as u64) }
}

pub fn discover() -> Result<Info> {
    let version = result(unsafe { raw_syscall(abi::QUERY, 0, 0) })?;
    if version > u32::MAX as u64 || version >> 16 != abi::VERSION >> 16
        || version < abi::VERSION { return Err(Error(-95)); }
    let features = result(unsafe { raw_syscall(abi::QUERY, 1, 0) })?;
    let limit = result(unsafe { raw_syscall(abi::QUERY, 2, 0) })?;
    if features & abi::BASE_FEATURES != abi::BASE_FEATURES || limit != abi::MAX_WRITE {
        return Err(Error(-95));
    }
    Ok(Info { version, features, max_write: limit as usize })
}

pub fn pid() -> Result<u64> {
    let pid = result(unsafe { raw_syscall(abi::GETPID, 0, 0) })?;
    if pid == 0 { Err(Error(-5)) } else { Ok(pid) }
}

/// One bounded console write. Do not retry automatically: AP output may be
/// buffered and have a smaller remaining total budget.
pub fn console_write(bytes: &[u8]) -> Result<usize> {
    if bytes.len() > abi::MAX_WRITE as usize { return Err(Error(-22)); }
    let n = result(unsafe { raw_syscall(abi::WRITE, bytes.as_ptr() as u64, bytes.len() as u64) })?;
    if n > bytes.len() as u64 { return Err(Error(-5)); }
    Ok(n as usize)
}

/// Terminate the calling task. The trap makes an erroneous kernel return fatal.
pub fn exit(status: u64) -> ! {
    unsafe { asm!("int 0x80", "ud2", in("rax") abi::EXIT, in("rdx") status,
                  in("r8") 0u64, options(nostack, noreturn)); }
}

// Optional IPC: an explicitly admitted BSP client only. The request is a
// 32-byte local stack record, with no retained pointer or shared memory.
#[repr(C)]
struct IpcRequest { op:u64, peer:u64, value:u64, reserved:u64 }
const _: () = assert!(core::mem::size_of::<IpcRequest>() == abi::IPC_BYTES as usize);
fn ipc(req:&mut IpcRequest)->Result<()> {
    let n=unsafe{raw_syscall(abi::IPC,req as *mut IpcRequest as u64,abi::IPC_BYTES)};
    if result(n)?!=0{return Err(Error(-5));}
    Ok(())
}
pub fn send(peer:u64,value:u64)->Result<()>{
    let mut req=IpcRequest{op:abi::IPC_SEND,peer,value,reserved:0};
    ipc(&mut req)
}
pub fn receive()->Result<(u64,u64)>{
    let mut req=IpcRequest{op:abi::IPC_RECV,peer:0,value:0,reserved:0};
    ipc(&mut req)?;
    if req.op!=abi::IPC_RECV || req.reserved!=0 || req.peer==0{return Err(Error(-5));}
    Ok((req.peer,req.value))
}

#[repr(C)]
struct FdRequest { op:u64, fd:u64, ptr:u64, len:u64 }
const _: () = assert!(core::mem::size_of::<FdRequest>() == abi::STDIO_BYTES as usize);
fn fd_call(op:u64,fd:u64,ptr:u64,len:u64)->Result<u64>{
    let req=FdRequest{op,fd,ptr,len};
    result(unsafe{raw_syscall(abi::STDIO,&req as *const FdRequest as u64,abi::STDIO_BYTES)})
}
/// Blocking read from the explicitly granted foreground stdin.
pub fn stdin_read(out:&mut[u8])->Result<usize>{
    if out.len()>128{return Err(Error(-22));}
    let mut bounce=[0u8;128];
    let n=fd_call(abi::FD_READ,0,bounce.as_mut_ptr() as u64,out.len() as u64)? as usize;
    if n>out.len(){return Err(Error(-5));}
    out[..n].copy_from_slice(&bounce[..n]);Ok(n)
}
/// Bounded, copied write to stdout (1) or stderr (2).
pub fn fd_write(fd:u64,bytes:&[u8])->Result<usize>{
    if bytes.len()>128{return Err(Error(-22));}
    let mut bounce=[0u8;128];bounce[..bytes.len()].copy_from_slice(bytes);
    let n=fd_call(abi::FD_WRITE,fd,bounce.as_ptr() as u64,bytes.len() as u64)? as usize;
    if n>bytes.len(){return Err(Error(-5));}Ok(n)
}
pub fn fd_close(fd:u64)->Result<()>{
    if fd_call(abi::FD_CLOSE,fd,0,0)?!=0{return Err(Error(-5));}Ok(())
}

/// Wait for a message without polling. A zero sender is reserved for a
/// kernel-originated operator service signal; ordinary IPC senders are PIDs.
pub fn receive_wait()->Result<(u64,u64)>{
    let mut req=IpcRequest{op:abi::IPC_WAIT,peer:0,value:0,reserved:0};
    ipc(&mut req)?;
    if req.op!=abi::IPC_WAIT || req.reserved!=0{return Err(Error(-5));}
    Ok((req.peer,req.value))
}

/// Separate read-only file handle namespace; requires explicit file grant.
#[repr(C)]
struct FileRequest { op:u64, id:u64, ptr:u64, len:u64, path_len:u64, path:[u8;40] }
const _: () = assert!(core::mem::size_of::<FileRequest>() == 80);
fn file_call(req:&FileRequest)->Result<u64>{result(unsafe{raw_syscall(0x5b02,req as *const FileRequest as u64,0)})}
pub fn file_open(path:&str)->Result<u64>{
    if path.is_empty() || path.len()>40{return Err(Error(-22));}
    let mut req=FileRequest{op:3,id:0,ptr:0,len:0,path_len:path.len() as u64,path:[0;40]};
    req.path[..path.len()].copy_from_slice(path.as_bytes());
    let id=file_call(&req)?;if id==0{return Err(Error(-5));}Ok(id)
}
pub fn file_read(id:u64,out:&mut[u8])->Result<usize>{
    if out.len()>256{return Err(Error(-22));}
    let mut bounce=[0u8;256];
    let req=FileRequest{op:4,id,ptr:bounce.as_mut_ptr() as u64,len:out.len() as u64,path_len:0,path:[0;40]};
    let n=file_call(&req)? as usize;if n>out.len(){return Err(Error(-5));}out[..n].copy_from_slice(&bounce[..n]);Ok(n)
}
pub fn file_close(id:u64)->Result<()>{
    let req=FileRequest{op:6,id,ptr:0,len:0,path_len:0,path:[0;40]};
    if file_call(&req)?!=0{return Err(Error(-5));}Ok(())
}

/// Kernel-assigned principal. This is informational; no capability grant.
pub fn uid()->Result<u64>{
    let uid=result(unsafe{raw_syscall(abi::GETUID,0,0)})?;
    if uid!=abi::UID_GUEST && uid!=abi::UID_SERVICE{return Err(Error(-5));}
    Ok(uid)
}

/// Submit a complete, copied 16x12 RGB888 surface. No framebuffer mapping.
pub fn gui_present(pixels:&[u32;abi::GUI_PIXELS])->Result<()> {
    let mut bounce=[0u32;abi::GUI_PIXELS];bounce.copy_from_slice(pixels);
    let req=[abi::GUI_PRESENT,bounce.as_ptr() as u64,(abi::GUI_PIXELS*4) as u64,0];
    if result(unsafe{raw_syscall(abi::GUI,req.as_ptr() as u64,abi::GUI_REQUEST_BYTES)})?!=0{return Err(Error(-5));}Ok(())
}
/// Blocks until a focused keyboard or content-pointer event is queued.
pub fn gui_wait()->Result<u64>{
    let req=[abi::GUI_WAIT,0,0,0];result(unsafe{raw_syscall(abi::GUI,req.as_ptr() as u64,abi::GUI_REQUEST_BYTES)})
}

/// Submit a bounded copied text surface; RGB-only clients cannot use it.
pub fn gui_text(cells:&[u8;abi::GUI_TEXT_CELLS])->Result<()> {
    let mut bounce=[0u8;abi::GUI_TEXT_CELLS];bounce.copy_from_slice(cells);
    let req=[abi::GUI_TEXT,bounce.as_ptr() as u64,abi::GUI_TEXT_CELLS as u64,0];
    if result(unsafe{raw_syscall(abi::GUI,req.as_ptr() as u64,abi::GUI_REQUEST_BYTES)})?!=0{return Err(Error(-5));}Ok(())
}
