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
