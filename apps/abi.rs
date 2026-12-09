//! Shared numeric ABI contract, usable without the kernel crate.
pub const QUERY: u64 = 0x5b00;
pub const VERSION: u64 = 0x0001_0000; // major 1, minor 0
pub const CONSOLE: u64 = 1;
pub const PID: u64 = 2;
pub const PROCESS_EXIT: u64 = 4;
pub const BASE_FEATURES: u64 = CONSOLE | PID | PROCESS_EXIT;
pub const MAX_WRITE: u64 = 128;
pub const WRITE: u64 = 1;
pub const GETPID: u64 = 39;
pub const EXIT: u64 = 60;

// Pure, unprivileged discovery. No pointer access and no capability grant.
pub const fn query(selector: u64, reserved: u64) -> u64 {
    if reserved != 0 { return (-22i64) as u64; }
    match selector {
        0 => VERSION,
        1 => BASE_FEATURES,
        2 => MAX_WRITE,
        _ => (-22i64) as u64,
    }
}

// Optional explicit BSP mailbox capability. Base 1.0 discovery unchanged.
pub const IPC: u64 = 0x5b03;
pub const IPC_BYTES: u64 = 32;
pub const IPC_SEND: u64 = 1;
pub const IPC_RECV: u64 = 2;
pub const IPC_WAIT: u64 = 3;

// Optional explicit foreground console; fd 0 input, 1 output, 2 error.
pub const STDIO: u64 = 0x5b04;
pub const STDIO_BYTES: u64 = 32;
pub const FD_READ: u64 = 1;
pub const FD_WRITE: u64 = 2;
pub const FD_CLOSE: u64 = 3;
