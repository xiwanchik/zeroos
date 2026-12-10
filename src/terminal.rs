//! Small BSP console. On-demand fixture access; no arbitrary execution or IRQ routing.
use crate::{allocator::Frames, applications, desktop, files, keyboard, mouse, screen::Frame, serial, windows, settings};
const MAX_INPUT: usize = 48;
const PROMPT: &str = "zero> ";
#[derive(Clone, Copy, PartialEq, Eq)]
enum Command { Empty, Help, Version, Memory, Idle, Perf, StressStat, NvRead, IoWait, IoWaitAp, IoCancel, IoCheck, IoError, IoReset, IoCache, IoQuiesce, IoFile, IoUserFile, PersistWrite, PersistRead, PersistBinaryWrite, PersistBinaryRead, PersistBatchWrite, PersistBatchUpdate, PersistIntentCut, PersistIntentOld, PersistIntentNew, PersistIntentRecover, PersistIntentReject, PersistSectorOld, PersistSectorCut, PersistSectorNew, PersistSectorRecover, PersistSectorReject, PersistWorkOld, PersistWorkCut, PersistWorkNew, PersistWorkRecover, PersistWorkReject, PersistWorkUser, PersistWorkRead, PersistCut, PersistCutOne, PersistCutTen, PersistCutSparse, PersistRecut, PersistReject, PersistRecover, Smp, Clear, Run, Apps, Files, List, Cat, Refresh, WriteCheck, Save, Desktop, Alpha, AlphaData, AlphaCut, AlphaFiles, AlphaFilesCut, AlphaHome, Windows, Settings, Graphics, Gpu, GpuStop, GpuBench, Gpu3d, Gpu3dSpin, Gpu3dLive, Spawn, SpawnResume, SpawnTimed, SpawnSleep, SpawnWait, Exec, ExecBsp, ExecAp, ExecFile, ExecWorkspace, ExecIpc, Shell, ExecStdio, PackageShell, PackageCat, PackageService, PackageBad, ServicePing, ServiceStop, ServiceStatus, Ps, Dispatch, Kill, Reap, Halt, Unknown }
fn command(line: &[u8]) -> Command {
    let mut start = 0;
    let mut end = line.len();
    while start < end && line[start] == b' ' { start += 1; }
    while end > start && line[end-1] == b' ' { end -= 1; }
    let line = &line[start..end];
    if line.is_empty() { Command::Empty }
    else if line.eq_ignore_ascii_case(b"help") { Command::Help }
    else if line.eq_ignore_ascii_case(b"version") { Command::Version }
    else if line.eq_ignore_ascii_case(b"mem") { Command::Memory }
    else if line.eq_ignore_ascii_case(b"idle") { Command::Idle }
    else if line.eq_ignore_ascii_case(b"perf") { Command::Perf }
    else if line.eq_ignore_ascii_case(b"nvread") { Command::NvRead }
    else if line.eq_ignore_ascii_case(b"iowait") { Command::IoWait }
    else if line.eq_ignore_ascii_case(b"iowaitap") { Command::IoWaitAp }
    else if line.eq_ignore_ascii_case(b"iocancel") { Command::IoCancel }
    else if line.eq_ignore_ascii_case(b"iocheck") { Command::IoCheck }
    else if line.eq_ignore_ascii_case(b"ioerror") { Command::IoError }
    else if line.eq_ignore_ascii_case(b"ioreset") { Command::IoReset }
    else if line.eq_ignore_ascii_case(b"iocache") { Command::IoCache }
    else if line.eq_ignore_ascii_case(b"ioquiesce") { Command::IoQuiesce }
    else if line.eq_ignore_ascii_case(b"iofile") { Command::IoFile }
    else if line.eq_ignore_ascii_case(b"iouserfile") { Command::IoUserFile }
    else if line.eq_ignore_ascii_case(b"persistwrite") { Command::PersistWrite }
    else if line.eq_ignore_ascii_case(b"persistbinarywrite") { Command::PersistBinaryWrite }
    else if line.eq_ignore_ascii_case(b"persistbatchwrite") { Command::PersistBatchWrite }
    else if line.eq_ignore_ascii_case(b"persistbatchupdate") { Command::PersistBatchUpdate }
    else if line.eq_ignore_ascii_case(b"persistbinaryread") { Command::PersistBinaryRead }
    else if line.eq_ignore_ascii_case(b"persistread") { Command::PersistRead }
    else if line.eq_ignore_ascii_case(b"persistintentcut") { Command::PersistIntentCut }
    else if line.eq_ignore_ascii_case(b"persistintentold") { Command::PersistIntentOld }
    else if line.eq_ignore_ascii_case(b"persistintentnew") { Command::PersistIntentNew }
    else if line.eq_ignore_ascii_case(b"persistintentrecover") { Command::PersistIntentRecover }
    else if line.eq_ignore_ascii_case(b"persistintentreject") { Command::PersistIntentReject }
    else if line.eq_ignore_ascii_case(b"persistsectorold") { Command::PersistSectorOld }
    else if line.eq_ignore_ascii_case(b"persistsectorcut") { Command::PersistSectorCut }
    else if line.eq_ignore_ascii_case(b"persistsectornew") { Command::PersistSectorNew }
    else if line.eq_ignore_ascii_case(b"persistsectorrecover") { Command::PersistSectorRecover }
    else if line.eq_ignore_ascii_case(b"persistsectorreject") { Command::PersistSectorReject }
    else if line.eq_ignore_ascii_case(b"persistworkold") { Command::PersistWorkOld }
    else if line.eq_ignore_ascii_case(b"persistworkcut") { Command::PersistWorkCut }
    else if line.eq_ignore_ascii_case(b"persistworknew") { Command::PersistWorkNew }
    else if line.eq_ignore_ascii_case(b"persistworkrecover") { Command::PersistWorkRecover }
    else if line.eq_ignore_ascii_case(b"persistworkreject") { Command::PersistWorkReject }
    else if line.eq_ignore_ascii_case(b"persistworkuser") { Command::PersistWorkUser }
    else if line.eq_ignore_ascii_case(b"persistworkread") { Command::PersistWorkRead }
    else if line.eq_ignore_ascii_case(b"persistcut") { Command::PersistCut }
    else if line.eq_ignore_ascii_case(b"persistcutone") { Command::PersistCutOne }
    else if line.eq_ignore_ascii_case(b"persistcutten") { Command::PersistCutTen }
    else if line.eq_ignore_ascii_case(b"persistcutsparse") { Command::PersistCutSparse }
    else if line.eq_ignore_ascii_case(b"persistreject") { Command::PersistReject }
    else if line.eq_ignore_ascii_case(b"persistrecut") { Command::PersistRecut }
    else if line.eq_ignore_ascii_case(b"persistrecover") { Command::PersistRecover }
    else if line.eq_ignore_ascii_case(b"stressstat") { Command::StressStat }
    else if line.eq_ignore_ascii_case(b"smp") { Command::Smp }
    else if line.eq_ignore_ascii_case(b"clear") { Command::Clear }
    else if line.eq_ignore_ascii_case(b"run") || (line.len()>4 && line[..4].eq_ignore_ascii_case(b"run ") && applications::Registry::contains(&line[4..])) { Command::Run }
    else if line.eq_ignore_ascii_case(b"apps") { Command::Apps }
    else if line.eq_ignore_ascii_case(b"files") { Command::Files }
    else if line.eq_ignore_ascii_case(b"ls") { Command::List }
    else if line.len()>4 && line[..4].eq_ignore_ascii_case(b"cat ") { Command::Cat }
    else if line.eq_ignore_ascii_case(b"refresh") { Command::Refresh }
    else if line.len()>5 && line[..5].eq_ignore_ascii_case(b"save ") { Command::Save }
    else if line.eq_ignore_ascii_case(b"writecheck") { Command::WriteCheck }
    else if line.eq_ignore_ascii_case(b"desktop") { Command::Desktop }
    else if line.eq_ignore_ascii_case(b"alpha") { Command::Alpha }
    else if line.eq_ignore_ascii_case(b"alpha data") { Command::AlphaData }
    else if line.eq_ignore_ascii_case(b"alpha cut") { Command::AlphaCut }
    else if line.eq_ignore_ascii_case(b"alpha files") { Command::AlphaFiles }
    else if line.eq_ignore_ascii_case(b"alpha files cut") { Command::AlphaFilesCut }
    else if line.eq_ignore_ascii_case(b"alpha home") { Command::AlphaHome }
    else if line.eq_ignore_ascii_case(b"windows") { Command::Windows }
    else if line.eq_ignore_ascii_case(b"settings") { Command::Settings }
    else if line.eq_ignore_ascii_case(b"gfx") { Command::Graphics }
    else if line.eq_ignore_ascii_case(b"gpu") { Command::Gpu }
    else if line.eq_ignore_ascii_case(b"gpu3dlive") { Command::Gpu3dLive }
    else if line.eq_ignore_ascii_case(b"gpu3dspin") { Command::Gpu3dSpin }
    else if line.eq_ignore_ascii_case(b"gpu3d") { Command::Gpu3d }
    else if line.eq_ignore_ascii_case(b"gpubench") { Command::GpuBench }
    else if line.eq_ignore_ascii_case(b"gpustop") { Command::GpuStop }
    else if line.eq_ignore_ascii_case(b"spawn") { Command::Spawn }
    else if line.eq_ignore_ascii_case(b"spawnr") { Command::SpawnResume }
    else if line.eq_ignore_ascii_case(b"spawnp") { Command::SpawnTimed }
    else if line.eq_ignore_ascii_case(b"spawns") { Command::SpawnSleep }
    else if line.len()>7 && line[..7].eq_ignore_ascii_case(b"spawnw ") { Command::SpawnWait }
    else if line.len()>6 && line[..6].eq_ignore_ascii_case(b"execf ") { Command::ExecFile }
    else if line.len()>6 && line[..6].eq_ignore_ascii_case(b"execi ") { Command::ExecIpc }
    else if line.eq_ignore_ascii_case(b"shell") { Command::Shell }
    else if line.eq_ignore_ascii_case(b"pkg shell") { Command::PackageShell }
    else if line.eq_ignore_ascii_case(b"pkg cat") { Command::PackageCat }
    else if line.eq_ignore_ascii_case(b"pkg service") { Command::PackageService }
    else if line.eq_ignore_ascii_case(b"pkg bad") { Command::PackageBad }
    else if line.eq_ignore_ascii_case(b"svc ping") { Command::ServicePing }
    else if line.eq_ignore_ascii_case(b"svc stop") { Command::ServiceStop }
    else if line.eq_ignore_ascii_case(b"svc status") { Command::ServiceStatus }
    else if line.len()>6 && line[..6].eq_ignore_ascii_case(b"execs ") { Command::ExecStdio }
    else if line.len()>6 && line[..6].eq_ignore_ascii_case(b"execw ") { Command::ExecWorkspace }
    else if line.len()>7 && line[..7].eq_ignore_ascii_case(b"execap ") { Command::ExecAp }
    else if line.len()>6 && line[..6].eq_ignore_ascii_case(b"execb ") { Command::ExecBsp }
    else if line.len()>5 && line[..5].eq_ignore_ascii_case(b"exec ") { Command::Exec }
    else if line.eq_ignore_ascii_case(b"ps") { Command::Ps }
    else if line.eq_ignore_ascii_case(b"dispatch") { Command::Dispatch }
    else if line.len()>5 && line[..5].eq_ignore_ascii_case(b"kill ") { Command::Kill }
    else if line.eq_ignore_ascii_case(b"reap") { Command::Reap }
    else if line.eq_ignore_ascii_case(b"halt") { Command::Halt }
    else { Command::Unknown }
}
#[derive(PartialEq, Eq)]
enum Edit { None, Echo(u8), Erase, Submit(Command) }
struct Editor { data: [u8; MAX_INPUT], len: usize, limit: usize, after_cr: bool }
impl Editor {
    fn new(limit: usize) -> Self { Self { data: [0; MAX_INPUT], len: 0, limit: limit.min(MAX_INPUT), after_cr: false } }
    fn feed(&mut self, byte: u8) -> Edit {
        let was_cr = self.after_cr;
        self.after_cr = byte == b'\r';
        match byte {
            b'\n' if was_cr => Edit::None,
            b'\r' | b'\n' => { let cmd = command(&self.data[..self.len]); self.len = 0; Edit::Submit(cmd) }
            8 | 127 if self.len != 0 => { self.len -= 1; Edit::Erase }
            32..=126 if self.len < self.limit => { self.data[self.len] = byte; self.len += 1; Edit::Echo(byte) }
            _ => Edit::None,
        }
    }
}
struct Console { frame: Option<Frame>, lines: [[u8;80];32], cols: usize, rows: usize, row: usize, col: usize }
impl Console {
    fn new(frame: Option<Frame>) -> Self {
        let frame = frame.filter(|f| { let (cols, rows, _) = f.terminal_geometry(); cols >= 16 && rows >= 2 });
        let (cols, rows, _) = frame.map(|f|f.terminal_geometry()).unwrap_or((80,32,1));
        let mut c = Self { frame, lines: [[b' ';80];32], cols, rows, row: 0, col: 0 };
        c.clear(); c
    }
    fn clear(&mut self) {
        self.lines = [[b' ';80];32]; self.row = 0; self.col = 0;
        if let Some(f) = self.frame { f.terminal_clear(); }
    }
    fn restore(&self) {
        if let Some(f) = self.frame { f.terminal_clear(); }
        for row in 0..self.rows { self.redraw(row); }
    }
    fn redraw(&self, row: usize) {
        if let Some(f) = self.frame { f.terminal_row(row, &self.lines[row][..self.cols]); }
    }
    fn newline_screen(&mut self) {
        self.col = 0;
        if self.row + 1 < self.rows { self.row += 1; }
        else {
            self.lines.copy_within(1..self.rows,0);
            self.lines[self.rows-1] = [b' ';80];
            for i in 0..self.rows { self.redraw(i); }
        }
    }
    fn byte(&mut self, b: u8) {
        serial::write_byte(b);
        if b == b'\r' { return; }
        if b == b'\n' { self.newline_screen(); return; }
        if !(32..=126).contains(&b) { return; }
        if self.col == self.cols { self.newline_screen(); }
        self.lines[self.row][self.col] = b;
        if let Some(f) = self.frame { f.terminal_cell(self.row, self.col, b); }
        self.col += 1;
    }
    fn write(&mut self, s: &str) { for b in s.bytes() { self.byte(b); } }
    fn line(&mut self, s: &str) { self.write(s); self.write("\r\n"); }
    fn erase(&mut self) {
        if self.col == 0 { return; }
        serial::write("\x08 \x08");
        self.col -= 1; self.lines[self.row][self.col] = b' ';
        if let Some(f) = self.frame { f.terminal_cell(self.row, self.col, b' '); }
    }
    fn number(&mut self, mut n: u64) {
        let mut digits = [0u8;20]; let mut i = 20;
        loop { i -= 1; digits[i] = b'0' + (n % 10) as u8; n /= 10; if n == 0 { break; } }
        for &b in &digits[i..] { self.byte(b); }
    }
}
pub fn self_test() -> bool {
    if !keyboard::self_test() { return false; }
    serial::line("TERMINAL_KEY_DECODE_SELF_TEST_OK");
    let mut e = Editor::new(MAX_INPUT);
    for b in b"helx" { if e.feed(*b) != Edit::Echo(*b) { return false; } }
    if e.feed(8) != Edit::Erase || e.feed(b'p') != Edit::Echo(b'p') || e.feed(b'\r') != Edit::Submit(Command::Help)
        || e.feed(b'\n') != Edit::None || e.len != 0 || e.feed(127) != Edit::None { return false; }
    for _ in 0..MAX_INPUT { if e.feed(b'x') != Edit::Echo(b'x') { return false; } }
    if e.feed(b'y') != Edit::None || e.len != MAX_INPUT || e.feed(b'\n') != Edit::Submit(Command::Unknown) { return false; }
    serial::line("TERMINAL_EDITOR_SELF_TEST_OK");
    if command(b" HELP ") != Command::Help || command(b"version") != Command::Version
        || command(b"mem") != Command::Memory || command(b"idle") != Command::Idle || command(b"smp") != Command::Smp || command(b"clear") != Command::Clear
        || command(b"run DISKAPP.ELF") != Command::Run || command(b"run") != Command::Run
        || command(b"cat /nvme/hello.txt") != Command::Cat || command(b"refresh") != Command::Refresh || command(b"writecheck") != Command::WriteCheck || command(b"save hello") != Command::Save || command(b"save") != Command::Unknown || command(b"files") != Command::Files || command(b"ls") != Command::List || command(b"apps") != Command::Apps || command(b"windows") != Command::Windows || command(b"desktop") != Command::Desktop || command(b"alpha") != Command::Alpha || command(b"alpha data") != Command::AlphaData || command(b"alpha cut") != Command::AlphaCut || command(b"alpha files") != Command::AlphaFiles || command(b"alpha files cut") != Command::AlphaFilesCut || command(b"alpha home") != Command::AlphaHome || command(b"halt") != Command::Halt || command(b"  ") != Command::Empty
        || command(b"gpu3dlive") != Command::Gpu3dLive || command(b"gpu3dspin") != Command::Gpu3dSpin || command(b"gpu3d") != Command::Gpu3d || command(b"gpubench") != Command::GpuBench || command(b"gpu") != Command::Gpu || command(b"gpustop") != Command::GpuStop || command(b"gfx") != Command::Graphics || command(b"settings") != Command::Settings || command(b"run other.elf") != Command::Unknown { return false; }
    if command(b"spawn") != Command::Spawn || command(b"spawnr") != Command::SpawnResume || command(b"spawnp") != Command::SpawnTimed || command(b"ps") != Command::Ps
        || command(b"dispatch") != Command::Dispatch || command(b"kill 1000") != Command::Kill
        || command(b"reap") != Command::Reap || command(b"kill") != Command::Unknown
        || command(b"execf /apps/workspace-reader.elf") != Command::ExecFile
        || command(b"execw /apps/workspace.elf") != Command::ExecWorkspace
        || command(b"execi /apps/native.elf") != Command::ExecIpc || command(b"execi") != Command::Unknown
        || command(b"pkg shell") != Command::PackageShell || command(b"pkg cat") != Command::PackageCat || command(b"pkg service") != Command::PackageService || command(b"pkg bad") != Command::PackageBad
        || command(b"svc ping") != Command::ServicePing || command(b"svc stop") != Command::ServiceStop || command(b"svc status") != Command::ServiceStatus || command(b"pkg") != Command::Unknown
        || command(b"shell") != Command::Shell || command(b"execs /apps/shell.elf") != Command::ExecStdio || command(b"execs") != Command::Unknown
        || command(b"execw") != Command::Unknown || command(b"execf") != Command::Unknown { return false; }
    serial::line("TERMINAL_COMMAND_SELF_TEST_OK");
    serial::line("TERMINAL_SELF_TEST_OK");
    true
}
fn gpu_cursor(pointer:&mouse::Pointer){
    serial::write("VIRTIO GPU COMPOSITOR CURSOR: ");serial::number(pointer.x as u64);serial::write(" ");serial::number(pointer.y as u64);serial::line("");
}
pub fn run(frame: Option<Frame>, frames: &mut Frames, app: &[u8], catalog: &mut files::Catalog, storage: &mut crate::nvme::Runtime, gpu: &mut crate::virtio_gpu::Runtime, diagnostic: bool) -> ! {
    let profile_start = unsafe { crate::timer::tsc() };
    if diagnostic {
        if !crate::screen::compositor_self_test() { serial::line("COMPOSITOR_SELF_TEST_FAILED"); crate::halt(); }
        if !windows::self_test() { serial::line("WM_SELF_TEST_FAILED"); crate::halt(); }
        if !desktop::self_test() { serial::line("DESKTOP_SELF_TEST_FAILED"); crate::halt(); }
        if !applications::self_test() {serial::line("APPS_SELF_TEST_FAILED");crate::halt();}
        if !files::self_test() {serial::line("FILES_SELF_TEST_FAILED");crate::halt();}
        if !settings::self_test(){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}
    }
    let ps2 = keyboard::init();
    serial::line(if ps2 { "TERMINAL_PS2_READY" } else { "TERMINAL_PS2_UNAVAILABLE" });
    let mouse_ready = ps2 && keyboard::init_mouse();
    serial::line(if mouse_ready { "MOUSE_PS2_READY" } else { "MOUSE_PS2_UNAVAILABLE" });
    if ps2 && !keyboard::enable_irq(mouse_ready) {
        serial::line("KEYBOARD_IRQ_SELF_TEST_FAILED");crate::halt();
    }
    if !crate::input::self_test() {serial::line("INPUT_QUEUE_SELF_TEST_FAILED");crate::halt();}
    let mut events=crate::input::Input::new();
    let mut console = Console::new(frame);
    let (width,height) = console.frame.map(|f| f.dimensions()).unwrap_or((640,480));
    let mut pointer = mouse::Pointer::new(width,height);
    let layout = desktop::Layout::new(width,height);
    let mut desktop_active = false;
    let apps_layout=applications::Layout::new(width,height);
    let mut apps_active=false;
    let files_layout=files::Layout::new(width,height);
    let mut files_active=false;
    let settings_layout=settings::Layout::new(width,height);
    let mut config=settings::Settings::defaults();
    let mut settings_active=false;
    let mut gfx_active=false;
    // phase, previous update TSC, ticks/frame, paused, automatic frame count.
    let mut live:Option<(usize,u64,u64,bool,u64)>=None;
    let mut material=false;
    let mut asset=false;
    let mut files_resumed=false;
    let mut apps_resumed=false;
    let mut registry=applications::Registry::new();
    let mut tasks=crate::user::TaskTable::new();
    let mut wm: Option<windows::Manager> = None;
    let mut alpha:Option<crate::alpha::Session>=None;
    let mut wm_resumed = false;
    let mut compositor_reported = false;
    let mut resumed = false;
    let mut moved = false; let mut pressed = false; let mut released = false;
    let mut read_buffer=[0u8;24576];
    let mut editor = Editor::new(console.cols.saturating_sub(PROMPT.len()+1));
    console.line("ZeroOS 0.30.7 / x86-64");
    console.line(if ps2 { "Keyboard ready. Type HELP or DESKTOP." } else { "Keyboard unavailable. Use COM1." });
    crate::boot_phase("TERMINAL", profile_start);
    if !crate::smp::runtime_ready() { serial::line("SMP_RUNTIME_READY_FAILED"); crate::halt(); }
    let mut ap_elf=if diagnostic && crate::smp::has_runtime_ap() {
        let Some(probe)=tasks.start_ap_elf(frames) else { serial::line("TASKTABLE_B_FAILED"); crate::halt(); };
        Some(probe)
    } else { None };
    let mut ap_pair=None;
    let mut ap_pair_wait=None;
    let mut ap_migration=None;
    let mut ap_migration_wait=None;
    let mut ap_migration_extended=false;
    let mut ap_tlb=None;
    let mut ap_tlb_wait=None;
    serial::line("TERMINAL_READY");
    serial::line("ZEROOS_KERNEL_READY");
    console.write(PROMPT);
    let cursor = if mouse_ready { console.frame } else { None };
    if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
    let mut idle = crate::timer::Idle::new();
    let idle_epoch=unsafe {crate::timer::tsc()};
    let mut smp_probe = crate::smp::RuntimeProbe::new();
    // Fixture expectations belong to the caller, not the NVMe driver.
    let mut io_check:Option<(usize,usize,u32)>=None;
    // PID, execution generation, initial CID, next sector index, digest.
    // No process-memory pointer even if the waiter is reaped.
    let mut io_wait:Option<(u64,u64,u32,usize,u32)>=None;
    // Explicit qualification only: cancel after SQ publication, reclaim
    // the process, reuse the task slot while the old DMA request is live.
    let mut cancel_probe:Option<(u64,u64)>=None; // old PID, free frames
    let mut replacement:Option<(u64,u64)>=None; // old PID, new PID
    let mut cancel_free:Option<u64>=None;
    let mut error_probe:Option<(u64,u64,bool)>=None; // PID, free frames, recovery
    let mut file_probe:Option<(u64,u64)>=None; // PID, free frames
    let mut file_pair:Option<(u64,u64,u64)>=None; // two PIDs, free frames
    let mut file_mutation:Option<(u64,u64)>=None; // dedicated persistence ELF
    let mut batch_persist=false;
    let mut workspace_persist=false;
    // Qualification-only barrier: distinct ordinary admitted reader,
    // UI acknowledgement, reader and writer serviced request counts.
    let mut workspace_peer:Option<(u64,bool,u8,u8)>=None;
    // reader PID, actual UI acknowledgement, read/write request counts.
    // Diagnostic workload only; the two tasks still use ordinary CPL3
    // requests and the scheduler, never direct test-only disk access.
    let mut mixed_reader:Option<(u64,bool,u8,u8)>=None;
    let mut foreground:Option<u64>=None;
    let mut service:Option<u64>=None;
    let mut discard_input=false;
    let mut alpha_discard=false;
    loop {
        let scheduled = tasks.auto_slice();
        if let (Some(a),Some(f))=(alpha.as_mut(),console.frame){
            if a.needs_poll(&tasks){
                if let Some(c)=cursor{c.toggle_cursor(pointer.x,pointer.y);}
                let _=a.poll(f,&mut tasks,frames);
                if let Some(c)=cursor{c.toggle_cursor(pointer.x,pointer.y);}
            }
        }
        if let Some(pid)=foreground {
            if let Some(out)=tasks.console_output(pid){
                if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                for &b in &out.bytes[..out.len]{if b==8{console.erase();}else{console.byte(b);}}
                if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            }
            if let Some((state,status))=tasks.console_finished(pid){
                if tasks.reap_for(frames,Some(pid))!=1{serial::line("FOREGROUND_REAP_FAILED");crate::halt();}
                foreground=None;discard_input=true;editor.after_cr=false;
                if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                console.write("\r\nZEROOS_P4_FOREGROUND_RETURN STATE=");console.write(state);
                console.write(" STATUS=");console.number(status.unwrap_or(u64::MAX));console.line("");
                if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            }
        }
        if let Some(pid)=service {
            if let Some((state,status))=tasks.console_finished(pid){
                if tasks.reap_for(frames,Some(pid))!=1{serial::line("SERVICE_REAP_FAILED");crate::halt();}
                service=None;
                serial::write("\r\nZEROOS_P4_SERVICE_RETURN STATE=");serial::write(state);
                serial::write(" STATUS=");serial::number(status.unwrap_or(u64::MAX));serial::line("");
            }
        }
        if !smp_probe.poll(frames) { serial::line("SMP_RUNTIME_PROBE_FAILED"); crate::halt(); }
        if let Some(probe)=ap_elf.as_ref() {
            match tasks.poll_ap_elf(frames,probe) {
                Ok(true)=>{ ap_elf=None; ap_pair_wait=Some(unsafe { crate::timer::tsc() }); },
                Ok(false)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("TASKTABLE_B_FAILED"); crate::halt(); },
            }
        }
        if let Some(since)=ap_pair_wait {
            if (unsafe { crate::timer::tsc() }).wrapping_sub(since)>=(unsafe { crate::timer::calibrated_tsc_rate() }).saturating_mul(2) {
                serial::line("TASKTABLE_C_FAILED"); crate::halt();
            }
            match tasks.start_ap_pair(frames) {
                Ok(Some(probe))=>{ ap_pair=Some(probe); ap_pair_wait=None; },
                Ok(None)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("TASKTABLE_C_FAILED"); crate::halt(); },
            }
        }
        if let Some(probe)=ap_pair.as_mut() {
            match tasks.poll_ap_pair(frames,probe) {
                Ok(true)=>{ ap_pair=None; ap_migration_wait=Some(unsafe { crate::timer::tsc() }); },
                Ok(false)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("TASKTABLE_C_FAILED"); crate::halt(); },
            }
        }
        if let Some(since)=ap_migration_wait {
            if (unsafe { crate::timer::tsc() }).wrapping_sub(since)>=(unsafe { crate::timer::calibrated_tsc_rate() }).saturating_mul(2) {
                serial::line("TASKTABLE_MIGRATION_FAILED"); crate::halt();
            }
            match if ap_migration_extended {tasks.start_extended_migration(frames)} else {tasks.start_migration(frames)} {
                Ok(Some(probe))=>{ ap_migration=Some(probe); ap_migration_wait=None; },
                Ok(None)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("TASKTABLE_MIGRATION_FAILED"); crate::halt(); },
            }
        }
        if let Some(probe)=ap_migration.as_ref() {
            match tasks.poll_migration(frames,probe) {
                Ok(true)=>{
                    ap_migration=None;
                    if ap_migration_extended {ap_tlb_wait=Some(unsafe {crate::timer::tsc()});}
                    else {
                        match unsafe {crate::runtime_context::user_probe_mode()} {
                            Some(2)=>{ap_migration_extended=true; ap_migration_wait=Some(unsafe {crate::timer::tsc()});},
                            Some(1)=>{ap_tlb_wait=Some(unsafe {crate::timer::tsc()});},
                            _=>{serial::line("TASKTABLE_MIGRATION_FAILED"); crate::halt();},
                        }
                    }
                },
                Ok(false)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("TASKTABLE_MIGRATION_FAILED"); crate::halt(); },
            }
        }
        if let Some(since)=ap_tlb_wait {
            if (unsafe { crate::timer::tsc() }).wrapping_sub(since)>=(unsafe { crate::timer::calibrated_tsc_rate() }).saturating_mul(2) {
                serial::line("RUNTIME_TLB_FAILED"); crate::halt();
            }
            match crate::smp::RuntimeTlbProbe::start(frames) {
                Ok(Some(probe))=>{ ap_tlb=Some(probe); ap_tlb_wait=None; },
                Ok(None)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("RUNTIME_TLB_FAILED"); crate::halt(); },
            }
        }
        if let Some(probe)=ap_tlb.as_mut() {
            match probe.poll(frames) {
                Ok(true)=>ap_tlb=None,
                Ok(false)=>{ idle.wait(); continue; },
                Err(())=>{ serial::line("RUNTIME_TLB_FAILED"); crate::halt(); },
            }
        }
        let ap_scheduled=if !smp_probe.active() {
            match tasks.service_ap_runtime() {Ok(worked)=>worked,Err(())=>{serial::line("AP_RUNTIME_SELF_TEST_FAILED");crate::halt();}}
        } else {false};
        let scheduled=scheduled || ap_scheduled;
        if let Some((pid,token,start,index,mut hash))=io_wait {
            match storage.poll_async() {
                Ok(Some(sector))=>{
                    let lba=if index%2==0 {7} else {23};
                    if sector.index!=index || sector.lba!=lba || sector.last!=(index==31)
                        || sector.cid!=(start+index as u32+1)&0xffff {
                        serial::line("NVME_IO_WAIT_SELF_TEST_FAILED");crate::halt();
                    }
                    for b in sector.bytes {hash=(hash^u32::from(b)).wrapping_mul(16777619);}
                    if sector.last {
                        io_wait=None;
                        serial::line("");serial::write("ZEROOS_P3_IO_COMPLETE PID=");serial::number(pid);
                        serial::write(" TOKEN=");serial::number(token);
                        serial::write(" CID=");serial::number(sector.cid as u64);
                        serial::write(" FNV32=");serial::number(hash as u64);serial::line("");
                        tasks.report_io_peers("END",pid,token);
                        if let Some((old,new))=replacement.filter(|(old,_)|*old==pid) {
                            // New process must already be blocked on its own
                            // generation. Test both dead PID and wrong token.
                            let Some((next_pid,next_token))=tasks.io_wait_request() else {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            };
                            if old!=pid || next_pid!=new || next_token==token || hash!=86269381
                                || tasks.finish_io_wait(old,token,hash as u64)
                                || tasks.finish_io_wait(new,token,hash as u64)
                                || tasks.io_wait_request()!=Some((new,next_token)) {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            }
                            replacement=None;
                            serial::line("");serial::write("ZEROOS_P3_IO_STALE_REJECT PID=");serial::number(old);
                            serial::write(" TOKEN=");serial::number(token);
                            serial::write(" NEXT=");serial::number(new);
                            serial::write(" NEXT_TOKEN=");serial::number(next_token);serial::line("");
                        } else if !tasks.finish_io_wait(pid,token,hash as u64) {serial::line("ZEROOS_P3_IO_DISCARDED");}
                    } else {io_wait=Some((pid,token,start,index+1,hash));}
                },
                Ok(None)=>{},
                Err(_)=>{
                    io_wait=None;
                    if error_probe.is_some_and(|(id,_,recovery)|id==pid && !recovery) {
                        if !storage.error_probe_stopped() || index!=0 {
                            serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();
                        }
                        serial::line("");serial::write("ZEROOS_P3_IO_ERROR PID=");serial::number(pid);
                        serial::write(" TOKEN=");serial::number(token);
                        serial::write(" CID=");serial::number(((start+1)&0xffff) as u64);serial::line("");
                        if !tasks.finish_io_wait(pid,token,-5i64 as u64) {
                            serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();
                        }
                    } else if !tasks.finish_io_wait(pid,token,-5i64 as u64) {serial::line("ZEROOS_P3_IO_DISCARDED");}
                },
            }
        } else if storage.async_active() {
            match storage.poll_async() {
                Ok(Some(sector))=>{
                    let Some((count,index,mut hash))=io_check else {serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();};
                    let lba=if count==32 {if index%2==0 {7} else {23}} else {[24,7,23][index]};
                    if sector.index!=index || sector.lba!=lba || sector.last!=(index+1==count)
                        || !sector.bytes.iter().enumerate().all(|(i,&v)|v==((lba*31+i as u64*17+((i as u64)>>8)*13) as u8)) {
                        serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();
                    }
                    for b in sector.bytes {hash=(hash^u32::from(b)).wrapping_mul(16777619);}
                    if !sector.last {io_check=Some((count,index+1,hash));}
                    else if count==32 {
                        if hash!=86269381 {serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();}
                        serial::line("");
                        serial::write("ZEROOS_P3_ASYNC_DONE COUNT=32 CID=");serial::number(sector.cid as u64);
                        serial::write(" FNV32=");serial::number(hash as u64);serial::line("");
                        tasks.report_io_workers("END");
                        let start=storage.start_async(&[24,7,23]);
                        if start!=Ok(sector.cid) {serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();}
                        serial::write("ZEROOS_P3_ASYNC_LIST_BEGIN CID=");serial::number(sector.cid as u64);serial::line("");
                        io_check=Some((3,0,2166136261));
                    } else {
                        if hash!=566966469 {serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();}
                        serial::line("");
                        serial::write("ZEROOS_P3_ASYNC_LIST_DONE COUNT=3 CID=");serial::number(sector.cid as u64);
                        serial::write(" FNV32=");serial::number(hash as u64);serial::line("");
                        io_check=None;
                    }
                },
                Ok(None)=>{},
                Err(_)=>{serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();},
            }
        }
        if io_wait.is_none() && !storage.async_active() {
            if let Some((pid,token))=tasks.io_wait_request() {
                let mut lbas=[7u64;32];for i in (1..32).step_by(2) {lbas[i]=23;}
                let error=error_probe.is_some_and(|(id,_,recovery)|id==pid && !recovery);
                let submission=if error {storage.start_async_error_probe()} else {storage.start_async(&lbas)};
                match submission {
                    Ok(start)=>{
                        io_wait=Some((pid,token,start,0,2166136261));
                        serial::line("");serial::write("ZEROOS_P3_IO_SUBMIT PID=");serial::number(pid);
                        serial::write(" TOKEN=");serial::number(token);
                        serial::write(" CID=");serial::number(start as u64);serial::line("");
                        tasks.report_io_peers("START",pid,token);
                        if let Some((old,free))=cancel_probe.take() {
                            if old!=pid || tasks.io_wait_request()!=Some((pid,token))
                                || !storage.async_active() || !tasks.cancel(pid) || tasks.reap(frames)!=1
                                || frames.remaining()!=free || !storage.async_active() {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            }
                            let Some(new)=tasks.spawn_io_probe(frames,false) else {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            };
                            if new!=pid+1 || frames.remaining()!=free-6 {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            }
                            replacement=Some((pid,new));
                            serial::line("");serial::write("ZEROOS_P3_IO_CANCEL_REAP PID=");serial::number(pid);
                            serial::write(" TOKEN=");serial::number(token);
                            serial::write(" CID=");serial::number(start as u64);
                            serial::write(" FREE=");serial::number(free);
                            serial::write(" NEXT=");serial::number(new);serial::line("");
                        }
                    },
                    Err(_)=>{
                        if error {serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();}
                        let _=tasks.finish_io_wait(pid,token,-5i64 as u64);
                    },
                }
            }
        }
        let file_serviced=if storage.async_active() || smp_probe.active(){false}
        else if let Some((reader,ui,reads,writes))=mixed_reader.as_mut(){
            let Some((writer,_))=file_mutation else{crate::halt();};
            if *reads>=1 && *writes>=1 && !*ui {false}
            else if *reads<55 && (*reads<=*writes || *writes==17){
                if tasks.service_file_probe_for(storage,Some(*reader)){
                    *reads+=1;
                    if *reads==1 && *writes==1{serial::line("ZEROOS_P3_MIX_WAIT_UI");}
                    true
                }else{false}
            }else if *writes<17{
                if tasks.service_file_probe_for(storage,Some(writer)){
                    *writes+=1;
                    if *reads==1 && *writes==1{serial::line("ZEROOS_P3_MIX_WAIT_UI");}
                    if *writes==16{
                        // The qualified writer has stopped/quiesced the
                        // controller before returning success. Reopen for
                        // the independent reader, discarding the old cache.
                        if storage.resume_storage().is_err(){serial::line("EXT2_MIX_SELF_TEST_FAILED");crate::halt();}
                        serial::line("ZEROOS_P3_MIX_READER_RESUMED");
                    }
                    true
                }else{false}
            }else{false}
        }else if let Some((reader,ui,reads,writes))=workspace_peer.as_mut(){
            let Some((writer,_))=file_mutation else{crate::halt();};
            if *reads>=1 && *writes>=1 && !*ui{false}
            else {
                let serviced=if *writes<40 && (*writes<=*reads || *reads==10){
                    if tasks.service_file_probe_for(storage,Some(writer)){*writes+=1;true}else{false}
                }else if *reads<10{
                    if tasks.service_file_probe_for(storage,Some(*reader)){*reads+=1;true}else{false}
                }else{false};
                if serviced && *reads==1 && *writes==1{serial::line("ZEROOS_P3_WORKSPACE_WAIT_UI");}
                serviced
            }
        }else{
            // Regular admitted file clients share the same controller path;
            // diagnostic command state is not a prerequisite for servicing.
            tasks.service_file_probe(storage)
        };
        let scheduled=scheduled || file_serviced;
        if let Some((pid,free))=file_mutation {
            let writer_done=tasks.file_probe_done(pid);
            let reader_done=mixed_reader.or(workspace_peer).map_or(Some(true),|(reader,_,_,_)|tasks.file_probe_done(reader));
            if writer_done==Some(false) || reader_done==Some(false){serial::line("EXT2_USER_MUTATION_SELF_TEST_FAILED");crate::halt();}
            if writer_done==Some(true) && reader_done==Some(true) {
                // The batch API itself is path-general. The fixed oracle
                // belongs only to this diagnostic cold-read qualification.
                if batch_persist && !storage.ext2_binary_read_cold(){serial::line("EXT2_BATCH_REOPEN_SELF_TEST_FAILED");crate::halt();}
                if workspace_persist && !storage.ext2_workspace_readback(){serial::line("WORKSPACE_USER_REOPEN_SELF_TEST_FAILED");crate::halt();}
                let expected_tasks=if let Some((reader,ui,reads,writes))=mixed_reader {
                    if !ui || reads!=55 || writes!=17 || storage.quiesce_mixed_reader().is_err(){
                        serial::line("EXT2_MIX_SELF_TEST_FAILED");crate::halt();
                    }
                    serial::write("ZEROOS_P3_MIX_DONE READER=");serial::number(reader);serial::line(" READS=55 WRITES=17");
                    2
                }else if let Some((reader,ui,reads,writes))=workspace_peer{
                    if !ui || reads!=10 || writes!=40{serial::line("WORKSPACE_PEER_SELF_TEST_FAILED");crate::halt();}
                    serial::write("ZEROOS_P3_WORKSPACE_PEER_DONE PID=");serial::number(reader);serial::line(" READS=10 WRITES=40");
                    2
                }else{1};
                if tasks.reap(frames)!=expected_tasks || frames.remaining()!=free || tasks.list().next().is_some() {
                    serial::line("EXT2_USER_MUTATION_SELF_TEST_FAILED");crate::halt();
                }
                serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_CLEAN PID=");serial::number(pid);
                serial::write(" FREE=");serial::number(free);serial::line("");
                serial::line("ZEROOS_P3_EXT2_PERSIST_WRITE_OK");crate::halt();
            }
        }
        if let Some((pid,free))=file_probe {
            if let Some(ok)=tasks.file_probe_done(pid) {
                if !ok || tasks.reap(frames)!=1 || frames.remaining()!=free || tasks.list().next().is_some() {
                    serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();
                }
                file_probe=None;
                serial::line("");serial::write("ZEROOS_P3_USER_FILE_CLEAN PID=");serial::number(pid);
                serial::write(" FREE=");serial::number(free);serial::line("");
                let Some((a,b))=tasks.spawn_file_pair(frames) else {serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();};
                if a==b || frames.remaining()!=free-12 {serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();}
                file_pair=Some((a,b,free));
                serial::line("");serial::write("ZEROOS_P3_FILE_PAIR_BEGIN A=");serial::number(a);
                serial::write(" B=");serial::number(b);serial::write(" FREE=");serial::number(free);serial::line("");
            }
        }
        if let Some((a,b,free))=file_pair {
            let first=tasks.file_probe_done(a);let second=tasks.file_probe_done(b);
            if first==Some(false) || second==Some(false) {serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();}
            if first==Some(true) && second==Some(true) {
                if tasks.reap(frames)!=2 || frames.remaining()!=free || tasks.list().next().is_some() {
                    serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();
                }
                file_pair=None;
                serial::line("");serial::write("ZEROOS_P3_FILE_PAIR_CLEAN A=");serial::number(a);
                serial::write(" B=");serial::number(b);serial::write(" FREE=");serial::number(free);serial::line("");
                if !crate::ext2::self_test() || !storage.ext2_nvme_probe() || !storage.ext2_growth_probe() || !storage.ext2_lifecycle_probe(){serial::line("EXT2_ADMISSION_SELF_TEST_FAILED");crate::halt();}
            }
        }
        let mut incoming=None;
        let raw_input=events.pump(ps2,mouse_ready);
        match events.next() {
            Some(crate::input::Event::Key(byte,_))=>{if byte<128 || alpha.is_some(){incoming=Some(byte);}},
            Some(crate::input::Event::Pointer(p))=>{
            let old = (pointer.x,pointer.y,pointer.buttons);
            if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
            pointer.apply_scaled(p,config.speed);
            if let (Some(a),Some(f))=(alpha.as_mut(),console.frame){
                a.pointer(f,&mut tasks,frames,pointer.x,pointer.y,old.2&1!=0,pointer.buttons&1!=0);
            } else if gfx_active { /* cursor only */ } else if settings_active {
                if old.2&1==0 && pointer.buttons&1!=0 {
                    if let (Some(f),Some(l))=(console.frame,settings_layout){
                        let action=l.hit(pointer.x,pointer.y);
                        if action!=settings::Action::None {let status=settings::input(&mut config,action,storage);if !l.draw(f,config,status){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}}
                    }
                }
            } else if files_active {
                if old.2&1==0 && pointer.buttons&1!=0 {
                    if let (Some(f),Some(l))=(console.frame,files_layout) {
                        if let Some(i)=l.hit(pointer.x,pointer.y,catalog.entries().len()) {
                            if !l.draw(f,catalog,Some(i)){serial::line("FILES_SELF_TEST_FAILED");crate::halt();}
                            serial::line(catalog.entries()[i].marker());
                        }
                    }
                }
            } else if apps_active {
                if old.2&1==0 && pointer.buttons&1!=0 {
                    if let (Some(f),Some(l))=(console.frame,apps_layout) {
                        match l.hit(pointer.x,pointer.y) {
                            applications::Action::Run=>{
                                if !registry.launch(frames,app) || !l.draw(f,&registry) {serial::line("APPS_SELF_TEST_FAILED");crate::halt();}
                                serial::line("APPS_LIVE_GUI_OK");
                            }
                            applications::Action::Back=>{apps_active=false;apps_resumed=true;console.restore();serial::line("APPS_LIVE_RETURN_OK");}
                            applications::Action::None=>{},
                        }
                    }
                }
            } else if let Some(manager) = wm.as_mut() {
                let before=*manager;
                let event=manager.input(pointer.x,pointer.y,old.2&1!=0,pointer.buttons&1!=0);
                if let (Some(f),Some(damage))=(console.frame,manager.damage(&before)) {
                    if !manager.draw(f.clipped(damage),frames.remaining()/256) {
                        serial::line("COMPOSITOR_SELF_TEST_FAILED");crate::halt();
                    }
                    if gpu.compositor_active(){
                        if gpu.update_compositor(manager,damage,frames.remaining()/256){
                            gpu_cursor(&pointer);serial::line("VIRTIO_GPU_COMPOSITOR_UPDATE_OK");
                        }else{serial::line("VIRTIO GPU COMPOSITOR UPDATE FAILED; GOP remains active");}
                    }
                    let exposed=manager.exposed_probe(&before,f,damage);
                    if exposed==Some(false) {serial::line("COMPOSITOR_SELF_TEST_FAILED");crate::halt();}
                    if !compositor_reported && event==windows::Event::Changed && exposed==Some(true) {
                        let full=width*height;
                        if damage.area()==0 || damage.area()>=full {serial::line("COMPOSITOR_SELF_TEST_FAILED");crate::halt();}
                        serial::write("COMPOSITOR DAMAGE PIXELS: ");serial::number(damage.area() as u64);serial::line("");
                        serial::write("COMPOSITOR SCREEN PIXELS: ");serial::number(full as u64);serial::line("");
                        serial::line("COMPOSITOR_LIVE_PARTIAL_SELF_TEST_OK");
                        compositor_reported=true;
                    }
                }
                if let Some(marker)=event.marker() {serial::line(marker);}
            } else if desktop_active && old.2 & 1 == 0 && pointer.buttons & 1 != 0 {
                if let (Some(f),Some(l)) = (console.frame,layout) {
                    match l.hit(pointer.x,pointer.y) {
                        desktop::Action::Info => {
                            if !l.draw(f,true,frames.remaining()/256) { serial::line("DESKTOP_SELF_TEST_FAILED"); crate::halt(); }
                            serial::line("DESKTOP_LIVE_INFO_OK");
                        }
                        desktop::Action::Terminal => {
                            desktop_active = false; resumed = true; console.restore();
                            serial::line("DESKTOP_LIVE_TERMINAL_OK");
                        }
                        desktop::Action::None => {},
                    }
                }
            }
            if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
            if !moved && (old.0,old.1) != (pointer.x,pointer.y) {
                moved = true; serial::line("MOUSE_LIVE_MOVE_OK");
            }
            if !pressed && old.2 & 1 == 0 && pointer.buttons & 1 != 0 {
                pressed = true; serial::line("MOUSE_LIVE_PRESS_OK");
            }
            if pressed && !released && old.2 & 1 != 0 && pointer.buttons & 1 == 0 {
                released = true; serial::line("MOUSE_LIVE_RELEASE_OK");
            }
            },
            None=>{},
        }
        if alpha.is_some(){
            if let Some(byte)=incoming{
                let paired_lf=editor.after_cr && byte==b'\n';editor.after_cr=byte==b'\r';
                if paired_lf{continue;}
                if let Some(c)=cursor{c.toggle_cursor(pointer.x,pointer.y);}
                let exit=if let (Some(a),Some(f))=(alpha.as_mut(),console.frame){a.key(f,&mut tasks,frames,byte)}else{false};
                if exit{alpha.take().unwrap().stop(&mut tasks,frames);console.restore();alpha_discard=true;serial::line("ZEROOS_P6_ALPHA_RETURN");}
                if let Some(c)=cursor{c.toggle_cursor(pointer.x,pointer.y);}
            }else if !raw_input && !scheduled{idle.wait();}
            continue;
        }
        if alpha_discard{
            if !raw_input && incoming.is_none(){alpha_discard=false;serial::line("ZEROOS_P6_ALPHA_PROMPT_READY");console.write(PROMPT);}
            continue;
        }
        // Never replay foreground type-ahead into the privileged console.
        if discard_input {
            if !raw_input && incoming.is_none(){discard_input=false;console.line("ZEROOS_P4_FOREGROUND_READY");console.write(PROMPT);}
            continue;
        }
        if let Some(pid)=foreground {
            if let Some(byte)=incoming {
                let paired_lf=editor.after_cr && byte==b'\n';editor.after_cr=false;
                if paired_lf {continue;}
                if byte==27 {let _=tasks.cancel(pid);}
                else if !tasks.console_input(pid,byte){serial::write_byte(7);}
            } else if !raw_input && !scheduled {idle.wait();}
            continue;
        }
        if let Some((mut phase,mut last,period,mut paused,mut count))=live {
            let now=unsafe{crate::timer::tsc()};
            let mut ok=true;
            match incoming.map(|b|b.to_ascii_lowercase()) {
                Some(27)=>{
                    live=None;
                    if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}
                    if gpu.stop(){console.line("3D scene closed");serial::line("GPU3D_LIVE_RETURN_OK");}
                    else{console.line("3D stop failed");}
                    console.write(PROMPT);
                    if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}
                    continue;
                },
                Some(b'r')=>{phase=0;paused=true;ok=gpu.live_3d_frame(phase,material,asset);if ok{serial::line("GPU3D_LIVE_RESET_OK");}},
                Some(b'n') if paused=>{phase=(phase+1)%crate::render3d::LIVE_FRAMES;ok=gpu.live_3d_frame(phase,material,asset);if ok{serial::line("GPU3D_LIVE_STEP_OK");}},
                Some(b'm')=>{asset=false;material=!material;paused=true;ok=gpu.live_3d_frame(phase,material,asset);if ok{serial::line(if material{"GPU3D_MATERIAL_ON_OK"}else{"GPU3D_MATERIAL_OFF_OK"});}},
                Some(b'o')=>{asset=!asset;material=false;paused=true;ok=(!asset||crate::render3d::asset_self_test())&&gpu.live_3d_frame(phase,material,asset);if ok{serial::line(if asset{"GPU3D_ASSET_LOAD_OK"}else{"GPU3D_ASSET_RETURN_OK"});}},
                Some(b' ')=>{paused=!paused;last=now;if !paused{serial::line("GPU3D_LIVE_RESUME_OK");}},
                _=>{},
            }
            if ok&&!paused&&now.wrapping_sub(last)>=period {
                phase=(phase+1)%crate::render3d::LIVE_FRAMES;
                ok=gpu.live_3d_frame(phase,material,asset);last=now;
                if ok {count=count.saturating_add(1);if count==crate::render3d::LIVE_FRAMES as u64{serial::line("GPU3D_LIVE_CYCLE_OK");}}
            }
            if ok{live=Some((phase,last,period,paused,count));}
            else{
                let _=gpu.stop();live=None;serial::line("GPU3D LIVE UPDATE FAILED");
                if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}
                console.line("3D update failed");console.write(PROMPT);
                if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}
            }
            if !raw_input && !scheduled && incoming.is_none() { idle.wait(); }
            continue;
        }
        let Some(byte) = incoming else { if !raw_input && !scheduled { idle.wait(); } continue; };
        if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
        if gfx_active {
            if byte==27 {gfx_active=false;console.restore();serial::line("GFX_RETURN_OK");}
            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            continue;
        }
        if settings_active {
            if byte==27 {settings_active=false;console.restore();
                if let Some(f)=console.frame{if f.rgb_at(0,45)!=Some(crate::screen::terminal_bg()){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}}
                serial::line("SETTINGS_TERMINAL_THEME_OK");serial::line("SETTINGS_RETURN_OK");
            }else if let (Some(f),Some(l))=(console.frame,settings_layout){
                let action=match byte.to_ascii_lowercase(){b'1'=>settings::Action::Theme,b'2'=>settings::Action::Speed,b's'=>settings::Action::Save,b'r'=>settings::Action::Reset,b'l'=>settings::Action::Load,_=>settings::Action::None};
                if action!=settings::Action::None{let status=settings::input(&mut config,action,storage);if !l.draw(f,config,status){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}}
            }
            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            continue;
        }
        if files_active {
            if byte==27 {files_active=false;files_resumed=true;console.restore();serial::line("FILES_LIVE_RETURN_OK");}
            else if (b'1'..=b'8').contains(&byte) {
                let i=(byte-b'1') as usize;
                if let (Some(f),Some(l),Some(e))=(console.frame,files_layout,catalog.entries().get(i)) {
                    if !l.draw(f,catalog,Some(i)){serial::line("FILES_SELF_TEST_FAILED");crate::halt();}
                    serial::line(e.marker());
                }
            }
            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            continue;
        }
        if apps_active {
            if byte==27 {apps_active=false;apps_resumed=true;console.restore();serial::line("APPS_LIVE_RETURN_OK");}
            else if byte==b'\r' || byte==b'\n' {
                if let (Some(f),Some(l))=(console.frame,apps_layout) {
                    if !registry.launch(frames,app) || !l.draw(f,&registry) {serial::line("APPS_SELF_TEST_FAILED");crate::halt();}
                    serial::line("APPS_LIVE_GUI_OK");
                }
            }
            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            continue;
        }
        if wm.is_some() {
            if byte == 27 { if gpu.compositor_active(){let _=gpu.stop();} wm=None; wm_resumed=true; console.restore(); serial::line("WM_LIVE_RETURN_OK"); tasks.report_gui_workers("CLOSE"); }
            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
            continue;
        }
        if desktop_active {
            if byte.eq_ignore_ascii_case(&b's') {
                if let (Some(f),Some(l))=(console.frame,settings_layout){if !l.draw(f,config,b"READY"){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}settings_active=true;desktop_active=false;serial::line("SETTINGS_OPEN_OK");}
            } else if byte.eq_ignore_ascii_case(&b'f') {
                if let (Some(f),Some(l))=(console.frame,files_layout) {
                    if !l.draw(f,catalog,None){serial::line("FILES_SELF_TEST_FAILED");crate::halt();}
                    files_active=true;desktop_active=false;serial::line("FILES_LIVE_OPEN_OK");
                }
            } else if byte.eq_ignore_ascii_case(&b'a') {
                if let (Some(f),Some(l))=(console.frame,apps_layout) {
                    if !l.draw(f,&registry) {serial::line("APPS_SELF_TEST_FAILED");crate::halt();}
                    apps_active=true;desktop_active=false;serial::line("APPS_LIVE_OPEN_OK");
                }
            } else if byte.eq_ignore_ascii_case(&b'w') {
                if let (Some(f),Some(manager))=(console.frame,windows::Manager::new(width,height)) {
                    if !manager.draw(f,frames.remaining()/256) {serial::line("WM_SELF_TEST_FAILED");crate::halt();}
                    if gpu.begin_compositor(&manager,width,height,frames.remaining()/256){gpu_cursor(&pointer);serial::line("VIRTIO_GPU_COMPOSITOR_READY_OK");}
                    wm=Some(manager); desktop_active=false; serial::line("WM_LIVE_OPEN_OK");
                }
            } else if byte == 27 {
                desktop_active = false; resumed = true; console.restore();
                serial::line("DESKTOP_LIVE_TERMINAL_OK");
            }
            if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
            continue;
        }
        let submitted_len=editor.len;
        match editor.feed(byte) {
            Edit::None => {},
            Edit::Echo(b) => console.byte(b),
            Edit::Erase => console.erase(),
            Edit::Submit(cmd) => {
                console.write("\r\n");
                match cmd {
                    Command::Empty => {},
                    Command::Help => { serial::line("TERMINAL_LIVE_HELP_OK"); if resumed { serial::line("DESKTOP_LIVE_RESUME_OK"); resumed=false; } console.line("HELP VERSION MEM IDLE PERF SMP CLEAR RUN APPS HALT"); if files_resumed {serial::line("FILES_LIVE_RESUME_OK");files_resumed=false;} console.line("FILES / LS - browse catalog / REFRESH - reread disk"); console.line("CAT /mount/name - read file (HEX + FNV32)"); console.line("WRITECHECK - disposable NVMe sector test"); console.line("SAVE text - overwrite SAVE.TXT (VM snapshot)"); if apps_resumed {serial::line("APPS_LIVE_RESUME_OK");apps_resumed=false;} if wm_resumed {serial::line("WM_LIVE_RESUME_OK");wm_resumed=false;} console.line("DESKTOP - open graphical workspace"); console.line("ALPHA - independent GUI client session"); console.line("ALPHA DATA - document editor on marked QEMU data image"); console.line("ALPHA CUT - disposable crash qualification only"); console.line("ALPHA FILES - scoped user file operations on marked QEMU image"); console.line("ALPHA FILES CUT - disposable namespace recovery qualification only"); console.line("ALPHA HOME - shared private document and files volume"); console.line("WINDOWS - open window manager (GPU mirror)"); console.line("SETTINGS - open settings panel"); console.line("GFX - run Ring 3 graphics demo"); console.line("GPU / GPUSTOP - secondary display test"); console.line("GPUBENCH - compare full and partial transfers"); console.line("GPU3D - software cube / GPUSTOP - close"); console.line("GPU3DSPIN - 8 perspective frames and benchmark"); console.line("GPU3DLIVE - rotating cube / R N M O SPACE ESC"); console.line("APPS - open application launcher"); console.line("RUN DISKAPP.ELF - run cached disk app"); console.line("SPAWN / SPAWNR / SPAWNP - finite / cooperative / timed"); console.line("SPAWNS - sleep / SPAWNW pid - wait for task"); console.line("EXEC path - native ELF, least-loaded compatible CPU"); console.line("EXECB path - force BSP"); console.line("EXECF path - admit read-only BSP file client"); console.line("EXECW /apps/name - diagnostic workspace writer"); console.line("EXECI path - grant BSP IPC mailbox"); console.line("SHELL / EXECS path - foreground user console (ESC cancels)"); console.line("PKG SHELL / CAT / SERVICE - verified disk package"); console.line("SVC PING / STOP / STATUS - background service"); console.line("EXECAP path - pin one-segment ELF to least-loaded AP"); console.line("NVREAD / IOWAIT / IOWAITAP / IOCANCEL / IOERROR / IOCACHE - diagnostic disk I/O"); console.line("PS DISPATCH KILL pid REAP - process table"); }
                    Command::Version => {
                        console.line("ZeroOS 0.30.7 / Rust x86-64 / UEFI");
                        if let Some((_,ui,reads,writes))=mixed_reader.as_mut(){
                            if !*ui && *reads==1 && *writes==1{
                                *ui=true;serial::line("ZEROOS_P3_MIX_UI_VERSION_OK");
                            }
                        }
                        if let Some((_,ui,reads,writes))=workspace_peer.as_mut(){
                            if !*ui && *reads==1 && *writes==1{*ui=true;serial::line("ZEROOS_P3_WORKSPACE_UI_VERSION_OK");}
                        }
                    },
                    Command::Memory => { console.write("FREE MIB: "); console.number(frames.remaining()/256); console.line(""); }
                    Command::Idle => {
                        console.write("IDLE TIMER WAKES: "); console.number(idle.wakes); console.line("");
                        console.write("IDLE WAIT TSC: "); console.number(idle.elapsed_tsc); console.line("");
                        if idle.wakes > 0 && idle.elapsed_tsc > 0 { serial::line("IDLE_STATS_OK"); }
                    }
                    Command::PersistCut | Command::PersistCutOne | Command::PersistCutTen | Command::PersistCutSparse | Command::PersistRecut | Command::PersistReject | Command::PersistRecover => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some() {
                            console.line("Recovery probe requires diagnostic boot and idle storage/tasks.");
                        }else if cmd==Command::PersistRecut{
                            if !storage.ext2_recovery_recut(){serial::line("EXT2_RECUT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_ROLLBACK_CUT_READY");crate::halt();
                        }else if cmd==Command::PersistReject{
                            if !storage.ext2_recovery_rollback(true){serial::line("EXT2_REJECT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY");crate::halt();
                        }else if cmd!=Command::PersistRecover{
                            let count=match cmd{Command::PersistCutOne=>1,Command::PersistCutSparse=>3,Command::PersistCut=>5,Command::PersistCutTen=>10,_=>unreachable!()};
                            if !storage.ext2_recovery_cut(count){serial::line("EXT2_CUT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_CUT_READY");crate::halt();
                        }else{
                            if !storage.ext2_recovery_rollback(false){serial::line("EXT2_ROLLBACK_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_ROLLBACK_READY");crate::halt();
                        }
                    }
                    Command::PersistIntentCut | Command::PersistIntentOld | Command::PersistIntentNew | Command::PersistIntentRecover | Command::PersistIntentReject => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Intent probe requires diagnostic boot and idle storage/tasks.");
                        }else if matches!(cmd,Command::PersistIntentCut|Command::PersistIntentOld|Command::PersistIntentNew){
                            let count=match cmd{Command::PersistIntentOld=>0,Command::PersistIntentNew=>11,_=>5};
                            if !storage.ext2_intent_cut(count){serial::line("EXT2_INTENT_CUT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_INTENT_CUT_READY");crate::halt();
                        }else{
                            let reject=cmd==Command::PersistIntentReject;
                            if !storage.ext2_intent_rollback(reject){serial::line("EXT2_INTENT_ROLLBACK_SELF_TEST_FAILED");crate::halt();}
                            serial::line(if reject{"ZEROOS_P3_EXT2_INTENT_REJECT_READY"}else{"ZEROOS_P3_EXT2_INTENT_ROLLBACK_READY"});crate::halt();
                        }
                    }
                    Command::PersistWorkUser | Command::PersistWorkRead => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Workspace user capability requires diagnostic boot and idle storage/tasks.");
                        }else if cmd==Command::PersistWorkRead{
                            if !storage.ext2_workspace_attach() || !storage.ext2_workspace_readback(){serial::line("WORKSPACE_USER_READ_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_PERSIST_READ_OK");crate::halt();
                        }else{
                            if !storage.ext2_workspace_attach(){serial::line("WORKSPACE_USER_ATTACH_SELF_TEST_FAILED");crate::halt();}
                            let free=frames.remaining();
                            // Same boot-app VFS and generic ELF admission as EXECW/EXECF.
                            let Ok(n)=crate::vfs::read_boot_app("/apps/workspace.elf",&mut read_buffer) else{serial::line("WORKSPACE_USER_SELF_TEST_FAILED");crate::halt();};
                            let Some(pid)=tasks.spawn_workspace_elf(frames,&read_buffer[..n]) else{serial::line("WORKSPACE_USER_SELF_TEST_FAILED");crate::halt();};
                            let Ok(n)=crate::vfs::read_boot_app("/apps/workspace-reader.elf",&mut read_buffer) else{serial::line("WORKSPACE_PEER_SELF_TEST_FAILED");crate::halt();};
                            let Some(reader)=tasks.spawn_readonly_file_elf(frames,&read_buffer[..n]) else{serial::line("WORKSPACE_PEER_SELF_TEST_FAILED");crate::halt();};
                            if pid==reader || frames.remaining()!=free-12{serial::line("WORKSPACE_PEER_SELF_TEST_FAILED");crate::halt();}
                            workspace_persist=true;file_mutation=Some((pid,free));workspace_peer=Some((reader,false,0,0));
                            serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_BEGIN PID=");serial::number(pid);
                            serial::write(" FREE=");serial::number(free);serial::line("");
                            serial::write("ZEROOS_P3_WORKSPACE_PEER_BEGIN PID=");serial::number(reader);serial::line("");
                        }
                    }
                    Command::PersistWorkOld | Command::PersistWorkCut | Command::PersistWorkNew | Command::PersistWorkRecover | Command::PersistWorkReject => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Workspace journal probe requires diagnostic boot and idle storage/tasks.");
                        }else if matches!(cmd,Command::PersistWorkOld|Command::PersistWorkCut|Command::PersistWorkNew){
                            let count=match cmd{Command::PersistWorkOld=>0,Command::PersistWorkNew=>3,_=>1};
                            if !storage.ext2_workspace_cut(count){serial::line("WORKSPACE_CUT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_WORKSPACE_CUT_READY");crate::halt();
                        }else{
                            let reject=cmd==Command::PersistWorkReject;
                            if !storage.ext2_workspace_recover(reject){serial::line("WORKSPACE_RECOVERY_SELF_TEST_FAILED");crate::halt();}
                            serial::line(if reject{"ZEROOS_P3_WORKSPACE_REJECT_READY"}else{"ZEROOS_P3_WORKSPACE_RECOVER_READY"});crate::halt();
                        }
                    }
                    Command::PersistSectorOld | Command::PersistSectorCut | Command::PersistSectorNew | Command::PersistSectorRecover | Command::PersistSectorReject => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Sector journal probe requires diagnostic boot and idle storage/tasks.");
                        }else if matches!(cmd,Command::PersistSectorOld|Command::PersistSectorCut|Command::PersistSectorNew){
                            let count=match cmd{Command::PersistSectorOld=>0,Command::PersistSectorNew=>11,_=>5};
                            if !storage.ext2_sector_cold_cut(count){serial::line("SECTOR_COLD_CUT_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_SECTOR_COLD_CUT_READY");crate::halt();
                        }else{
                            let reject=cmd==Command::PersistSectorReject;
                            if !storage.ext2_sector_cold_recover(reject){serial::line("SECTOR_COLD_RECOVERY_SELF_TEST_FAILED");crate::halt();}
                            serial::line(if reject{"ZEROOS_P3_SECTOR_COLD_REJECT_READY"}else{"ZEROOS_P3_SECTOR_COLD_RECOVER_READY"});crate::halt();
                        }
                    }
                    Command::PersistBatchUpdate => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Repeat persistence requires diagnostic boot and idle storage/tasks.");
                        }else{
                            if !storage.ext2_repeat_admit(){serial::line("EXT2_REPEAT_ADMIT_SELF_TEST_FAILED");crate::halt();}
                            let free=frames.remaining();
                            let Some(pid)=tasks.spawn_file_mutation_repeat(frames) else{serial::line("EXT2_REPEAT_SELF_TEST_FAILED");crate::halt();};
                            if frames.remaining()!=free-6{serial::line("EXT2_REPEAT_SELF_TEST_FAILED");crate::halt();}
                            batch_persist=true;file_mutation=Some((pid,free));
                            serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_BEGIN PID=");serial::number(pid);
                            serial::write(" FREE=");serial::number(free);serial::line("");
                        }
                    }
                    Command::PersistBatchWrite => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Batch persistence requires diagnostic boot and idle storage/tasks.");
                        }else{
                            let free=frames.remaining();
                            let Some(pid)=tasks.spawn_file_mutation_batch(frames) else{serial::line("EXT2_BATCH_SELF_TEST_FAILED");crate::halt();};
                            if frames.remaining()!=free-6{serial::line("EXT2_BATCH_SELF_TEST_FAILED");crate::halt();}
                            batch_persist=true;file_mutation=Some((pid,free));
                            serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_BEGIN PID=");serial::number(pid);
                            serial::write(" FREE=");serial::number(free);serial::line("");
                        }
                    }
                    Command::PersistBinaryWrite | Command::PersistBinaryRead => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some(){
                            console.line("Binary persistence requires diagnostic boot and idle storage/tasks.");
                        }else if cmd==Command::PersistBinaryWrite{
                            let free=frames.remaining();
                            let Some(pid)=tasks.spawn_file_mutation_binary(frames) else {serial::line("EXT2_BINARY_SELF_TEST_FAILED");crate::halt();};
                            if frames.remaining()!=free-6{serial::line("EXT2_BINARY_SELF_TEST_FAILED");crate::halt();}
                            let Some(reader)=tasks.spawn_mixed_file_reader(frames,pid) else{serial::line("EXT2_MIX_SELF_TEST_FAILED");crate::halt();};
                            if reader==pid || frames.remaining()!=free-12{serial::line("EXT2_MIX_SELF_TEST_FAILED");crate::halt();}
                            file_mutation=Some((pid,free));mixed_reader=Some((reader,false,0,0));
                            serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_BEGIN PID=");serial::number(pid);
                            serial::write(" FREE=");serial::number(free);serial::line("");
                            serial::write("ZEROOS_P3_MIX_BEGIN READER=");serial::number(reader);serial::write(" WRITER=");serial::number(pid);serial::line("");
                        }else{
                            // Reopen actual committed contents. The host
                            // independently verifies the expected full disk hash.
                            if !storage.ext2_binary_read_cold(){serial::line("EXT2_BINARY_SELF_TEST_FAILED");crate::halt();}
                            serial::line("ZEROOS_P3_EXT2_PERSIST_READ_OK");crate::halt();
                        }
                    }
                    Command::PersistWrite | Command::PersistRead => {
                        if !diagnostic || storage.async_active() || smp_probe.active() || tasks.ap_runtime_busy() || tasks.list().next().is_some() {
                            console.line("Persistence probe requires diagnostic boot and idle storage/tasks.");
                        } else {
                            let write=cmd==Command::PersistWrite;
                            if write {
                                let free=frames.remaining();
                                let Some(pid)=tasks.spawn_file_mutation(frames) else {serial::line("EXT2_USER_MUTATION_SELF_TEST_FAILED");crate::halt();};
                                if frames.remaining()!=free-6 {serial::line("EXT2_USER_MUTATION_SELF_TEST_FAILED");crate::halt();}
                                file_mutation=Some((pid,free));
                                serial::line("");serial::write("ZEROOS_P3_USER_MUTATION_BEGIN PID=");serial::number(pid);
                                serial::write(" FREE=");serial::number(free);serial::line("");
                            } else {
                                if !storage.ext2_persistence_read() {serial::line("EXT2_PERSISTENCE_SELF_TEST_FAILED");crate::halt();}
                                serial::line("ZEROOS_P3_EXT2_PERSIST_READ_OK");crate::halt();
                            }
                        }
                    }
                    Command::IoUserFile => {
                        if file_probe.is_some() || file_pair.is_some() || storage.async_active() || smp_probe.active() || tasks.list().next().is_some() {
                            console.line("User file probe requires idle storage and an empty task table.");
                        } else {
                            let free=frames.remaining();
                            let Some(pid)=tasks.spawn_file_probe(frames) else {serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();};
                            if frames.remaining()!=free-6 {serial::line("VFS_USER_FILE_SELF_TEST_FAILED");crate::halt();}
                            file_probe=Some((pid,free));
                            serial::line("");serial::write("ZEROOS_P3_USER_FILE_BEGIN PID=");serial::number(pid);
                            serial::write(" FREE=");serial::number(free);serial::line("");
                        }
                    }
                    Command::IoFile => {
                        if storage.async_active() || smp_probe.active() || tasks.list().next().is_some() {
                            console.line("File API probe requires idle storage and an empty task table.");
                        } else if !storage.file_api_probe() || !storage.file_api_fat32_probe() || !storage.file_api_ntfs_probe() || !storage.file_api_exfat_probe() {serial::line("VFS_FILE_API_SELF_TEST_FAILED");crate::halt();}
                    }
                    Command::IoQuiesce => {
                        if storage.async_active() || smp_probe.active() || tasks.list().next().is_some() {
                            console.line("Quiesce probe requires idle storage and an empty task table.");
                        } else if !storage.quiesce_probe() {serial::line("NVME_QUIESCE_SELF_TEST_FAILED");crate::halt();}
                    }
                    Command::IoCache => {
                        if storage.async_active() || smp_probe.active() || tasks.list().next().is_some() {
                            console.line("Cache probe requires idle storage and an empty task table.");
                        } else if !storage.cache_probe() || !storage.cache_coherence_probe() {serial::line("NVME_CACHE_SELF_TEST_FAILED");crate::halt();}
                    }
                    Command::IoCheck => {
                        if let Some(free)=cancel_free.take() {
                            if frames.remaining()!=free || storage.async_active() || io_wait.is_some()
                                || cancel_probe.is_some() || replacement.is_some() || tasks.list().next().is_some() {
                                serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();
                            }
                            serial::line("");serial::write("ZEROOS_P3_IO_CANCEL_CLEAN FREE=");serial::number(free);serial::line("");
                        } else if let Some((_,free,true))=error_probe {
                            if frames.remaining()!=free || storage.async_active() || io_wait.is_some()
                                || tasks.list().next().is_some() {
                                serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();
                            }
                            error_probe=None;
                            serial::line("");serial::write("ZEROOS_P3_IO_ERROR_CLEAN FREE=");serial::number(free);serial::line("");
                        } else {console.line("No completed I/O probe.");}
                    }
                    Command::IoError => {
                        if storage.async_active() || smp_probe.active() || tasks.list().next().is_some()
                            || error_probe.is_some() || cancel_free.is_some() {
                            console.line("I/O error probe requires idle storage and an empty task table.");
                        } else {
                            let free=frames.remaining();
                            if let Some(pid)=tasks.spawn_io_probe(frames,false) {
                                if frames.remaining()!=free-6 {serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();}
                                error_probe=Some((pid,free,false));
                                serial::line("");serial::write("ZEROOS_P3_IO_ERROR_BEGIN PID=");serial::number(pid);
                                serial::write(" FREE=");serial::number(free);serial::line("");
                            } else {console.line("I/O error probe unavailable.");}
                        }
                    }
                    Command::IoReset => {
                        if let Some((old,free,false))=error_probe {
                            if frames.remaining()!=free || tasks.list().next().is_some() || io_wait.is_some()
                                || !storage.reset_error_probe() {
                                serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();
                            }
                            let Some(pid)=tasks.spawn_io_probe(frames,false) else {
                                serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();
                            };
                            if pid!=old+1 || frames.remaining()!=free-6 {serial::line("NVME_IO_ERROR_SELF_TEST_FAILED");crate::halt();}
                            error_probe=Some((pid,free,true));
                            serial::line("");serial::write("ZEROOS_P3_IO_ERROR_RESET PID=");serial::number(pid);serial::line("");
                        } else {console.line("No failed I/O probe to reset.");}
                    }
                    Command::IoCancel => {
                        if storage.async_active() || smp_probe.active() || tasks.list().next().is_some() {
                            console.line("I/O cancellation probe requires idle storage and an empty task table.");
                        } else {
                            let free=frames.remaining();
                            if let Some(pid)=tasks.spawn_io_probe(frames,false) {
                                if frames.remaining()!=free-6 {serial::line("NVME_IO_CANCEL_SELF_TEST_FAILED");crate::halt();}
                                cancel_probe=Some((pid,free));cancel_free=Some(free);
                                serial::line("");serial::write("ZEROOS_P3_IO_CANCEL_BEGIN PID=");serial::number(pid);
                                serial::write(" FREE=");serial::number(free);serial::line("");
                            } else {console.line("I/O cancellation probe unavailable.");}
                        }
                    }
                    cmd @ (Command::IoWait | Command::IoWaitAp) => {
                        if storage.async_active() || smp_probe.active() {console.line("NVMe or SMP busy.");}
                        else if cmd==Command::IoWaitAp && !crate::smp::has_runtime_ap() {serial::line("");serial::line("ZEROOS_P3_IO_AP_UNAVAILABLE");}
                        else if let Some(pid)=tasks.spawn_io_probe(frames,cmd==Command::IoWaitAp) {
                            serial::line("");serial::write("ZEROOS_P3_IO_SPAWN PID=");serial::number(pid);serial::line("");
                        } else {console.line("I/O probe unavailable.");}
                    }
                    Command::NvRead => {
                        use crate::block::Error;
                        if storage.async_active() {console.line("NVMe busy.");}
                        else {
                            let mut lbas=[7u64;32];for i in (1..32).step_by(2) {lbas[i]=23;}
                            if storage.start_async(&[])!=Err(Error::Range)
                                || storage.start_async(&[7,crate::nvme::BLOCKS])!=Err(Error::Range)
                                || storage.start_async(&[7;crate::nvme::ASYNC_MAX+1])!=Err(Error::TransferLimit)
                                || storage.async_active() {
                                serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();
                            }
                            if let Ok(start)=storage.start_async(&lbas) {
                                if storage.start_async(&[24])!=Err(Error::Io) || !storage.async_active() {
                                    serial::line("NVME_ASYNC_SELF_TEST_FAILED");crate::halt();
                                }
                                serial::line("");serial::line("ZEROOS_P3_ASYNC_BOUNDS_OK");
                                serial::write("ZEROOS_P3_ASYNC_BEGIN CID=");serial::number(start as u64);serial::line("");
                                io_check=Some((32,0,2166136261));
                                tasks.report_io_workers("START");
                            } else {console.line("NVMe async read unavailable.");}
                        }
                    }
                    Command::Perf => {
                        let elapsed=unsafe {crate::timer::tsc()}.wrapping_sub(idle_epoch);
                        let rate=unsafe {crate::timer::calibrated_tsc_rate()};
                        events.report_latency(rate);
                        tasks.report_perf(crate::timer::pack_idle(idle.hlt_tsc,elapsed,rate));
                    }
                    Command::StressStat => {
                        let (keys,mouse)=events.counts();
                        tasks.report_stress(frames.remaining(),keys,mouse);
                    }
                    Command::Smp => {
                        if smp_probe.active() || tasks.ap_runtime_busy() { console.line("SMP runtime busy."); }
                        else {
                            if !smp_probe.start() { serial::line("SMP_RUNTIME_PROBE_FAILED"); crate::halt(); }
                            console.line("SMP runtime probe queued; results on COM1.");
                        }
                    }
                    Command::Clear => console.clear(),
                    Command::Run => {
                        console.line("Running cached DISKAPP.ELF in Ring 3...");
                        // The existing trusted disk payload prints to COM1. Its exit and reclaim are checked.
                        if registry.launch(frames,app) {
                            serial::line("APPS_LIVE_TERMINAL_OK");
                            console.line("DISKAPP.ELF exited 73. Memory reclaimed.");
                        } else { console.line("Run failed. Console stopped for safety."); crate::halt(); }
                    }
                    Command::Spawn => {
                        if let Some(pid)=tasks.spawn(frames) {console.write("TASK SPAWN: ");console.number(pid);console.line("");}
                        else {console.line("TASK SPAWN: FULL OR NO MEMORY");}
                    }
                    Command::SpawnResume => {
                        if let Some(pid)=tasks.spawn_resume(frames) {console.write("TASK RESUME SPAWN: ");console.number(pid);console.line("");}
                        else {console.line("TASK SPAWN: FULL OR NO MEMORY");}
                    }
                    Command::SpawnTimed => {
                        if let Some(pid)=tasks.spawn_timed(frames) {console.write("TASK TIMER SPAWN: ");console.number(pid);console.line("");}
                        else {console.line("TASK SPAWN: FULL OR NO MEMORY");}
                    }
                    Command::SpawnSleep | Command::SpawnWait => {
                        let target = if cmd == Command::SpawnSleep { Some(0) } else {
                            core::str::from_utf8(&editor.data[..submitted_len]).ok().and_then(|s|s.trim().get(7..)).and_then(|s|s.trim().parse::<u64>().ok()).filter(|&p|p!=0)
                        };
                        if let Some(pid)=target.and_then(|target|tasks.spawn_blocking(frames,target)) {console.write("TASK BLOCK SPAWN: ");console.number(pid);console.line("");}
                        else {console.line("TASK BLOCK SPAWN: INVALID OR FULL");}
                    }
                    cmd @ (Command::Exec | Command::ExecBsp) => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let path=line.get(if cmd==Command::ExecBsp {6} else {5}..).unwrap_or("");
                        // Bounded input; only explicitly selected local files, no graphics capability.
                        let read = if path.starts_with("/apps/") { crate::vfs::read_boot_app(path, &mut read_buffer) }
                            else { storage.read(path, &mut read_buffer) };
                        if let Some(pid)=read.ok().and_then(|n| {
                            if cmd==Command::ExecBsp {tasks.spawn_runtime_elf(frames,&read_buffer[..n])}
                            else {tasks.spawn_scheduled_elf(frames,&read_buffer[..n],!smp_probe.active())}
                        }) {
                            console.write("TASK ELF SPAWN: "); console.number(pid); console.line("");
                        } else { console.line("TASK ELF SPAWN: INVALID OR FULL"); }
                    }
                    cmd @ (Command::PackageShell | Command::PackageCat | Command::PackageService | Command::PackageBad) => {
                        use crate::package::Role;
                        let role=match cmd{Command::PackageCat=>Role::Cat,Command::PackageService=>Role::Service,_=>Role::Shell};
                        let path=if cmd==Command::PackageBad{"/fat32/BAD.ZPK"}else{role.path()};
                        if smp_probe.active() || storage.async_active() || file_probe.is_some() || file_pair.is_some() || file_mutation.is_some() || (role==Role::Service && service.is_some()){
                            console.line("PACKAGE: BUSY");
                        }else if cmd==Command::PackageBad{
                            match crate::package::load(storage,&mut read_buffer,path,role){
                                Err(crate::vfs::Error::Format)=>console.line("ZEROOS_P4_PACKAGE_REJECTED"),
                                _=>console.line("PACKAGE: CORRUPTION CHECK UNAVAILABLE"),
                            }
                        }else if let Ok(image)=crate::package::load(storage,&mut read_buffer,path,role){
                            if let Some(pid)=tasks.spawn_package(frames,image,role){
                                console.write("ZEROOS_P4_PACKAGE_ADMITTED ROLE=");console.write(role.name());console.line("");
                                console.write("PACKAGE UID: ");console.number(tasks.task_uid(pid).unwrap_or_else(||crate::halt()));console.line("");
                                if role==Role::Service{service=Some(pid);}
                                else{
                                    foreground=Some(pid);console.line("ZEROOS_P4_FOREGROUND_START (ESC cancels)");
                                    if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                                    continue;
                                }
                            }else{console.line("PACKAGE: INVALID OR FULL");}
                        }else{console.line("ZEROOS_P4_PACKAGE_REJECTED");}
                    }
                    cmd @ (Command::ServicePing | Command::ServiceStop) => {
                        if service.is_some_and(|pid|tasks.service_signal(pid,if cmd==Command::ServicePing{1}else{2})){console.line("SERVICE: SIGNAL QUEUED");}
                        else{console.line("SERVICE: NOT RUNNING OR BUSY");}
                    }
                    Command::ServiceStatus => {
                        if let Some(pid)=service{
                            console.write("SERVICE PID: ");console.number(pid);console.line("");
                            if tasks.service_stopping(pid){console.line("SERVICE: STOPPING");}
                            else if tasks.service_waiting(pid){console.line("ZEROOS_P4_SERVICE_WAITING");}
                            else{console.line("SERVICE: ACTIVE");}
                        }
                        else{console.line("SERVICE: STOPPED");}
                    }
                    cmd @ (Command::Shell | Command::ExecStdio) => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let path=if cmd==Command::Shell{"/apps/shell.elf"}else{line.get(6..).unwrap_or("")};
                        if smp_probe.active() || storage.async_active() || file_probe.is_some() || file_pair.is_some() || file_mutation.is_some(){console.line("FOREGROUND: BUSY");}
                        else{
                            let read=if path.starts_with("/apps/"){crate::vfs::read_boot_app(path,&mut read_buffer)}else{storage.read(path,&mut read_buffer)};
                            if let Some(pid)=read.ok().and_then(|n|tasks.spawn_console_elf(frames,&read_buffer[..n])){
                                foreground=Some(pid);console.line("ZEROOS_P4_FOREGROUND_START (ESC cancels)");
                                if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                                continue;
                            }else{console.line("FOREGROUND: INVALID OR FULL");}
                        }
                    }
                    Command::ExecIpc => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let path=line.get(6..).unwrap_or("");
                        if smp_probe.active() || storage.async_active(){console.line("IPC ELF: BUSY");}
                        else{
                            let read=if path.starts_with("/apps/"){crate::vfs::read_boot_app(path,&mut read_buffer)}
                                else{storage.read(path,&mut read_buffer)};
                            if let Some(pid)=read.ok().and_then(|n|tasks.spawn_ipc_elf(frames,&read_buffer[..n])){
                                console.write("IPC ELF SPAWN: ");console.number(pid);console.line("");
                            }else{console.line("IPC ELF: INVALID OR FULL");}
                        }
                    }
                    cmd @ (Command::ExecFile | Command::ExecWorkspace) => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let path=line.get(6..).unwrap_or("");
                        if file_probe.is_some() || file_pair.is_some() || file_mutation.is_some() || storage.async_active() || smp_probe.active() {
                            console.line("FILE ELF: BUSY");
                        }else if cmd==Command::ExecWorkspace && (!diagnostic || !path.starts_with("/apps/") || tasks.ap_runtime_busy() || tasks.list().next().is_some()){
                            console.line("WORKSPACE ELF: requires diagnostic boot, boot app and empty task table");
                        }else{
                            let read=if path.starts_with("/apps/"){crate::vfs::read_boot_app(path,&mut read_buffer)}
                                else{storage.read(path,&mut read_buffer)};
                            if let Some(pid)=read.ok().and_then(|n|{
                                if cmd==Command::ExecWorkspace{
                                    if !storage.ext2_workspace_attach(){return None;}
                                    tasks.spawn_workspace_elf(frames,&read_buffer[..n])
                                }else{tasks.spawn_readonly_file_elf(frames,&read_buffer[..n])}
                            }){
                                console.write("FILE ELF SPAWN: ");console.number(pid);console.line("");
                            }else{console.line("FILE ELF: INVALID OR ADMISSION FAILED");}
                        }
                    }
                    Command::ExecAp => {
                        if !crate::smp::has_runtime_ap() {serial::line("");serial::line("ZEROOS_P2_AP_ELF_UNAVAILABLE");}
                        else if smp_probe.active() {console.line("AP ELF: SMP busy");}
                        else {
                            let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                            let path=line.get(7..).unwrap_or("");
                            let read=if path.starts_with("/apps/") {crate::vfs::read_boot_app(path,&mut read_buffer)}
                                else {storage.read(path,&mut read_buffer)};
                            if let Ok(n)=read {
                                if let Some(pid)=tasks.spawn_ap_runtime(frames,&read_buffer[..n]) {
                                    console.write("TASK AP SPAWN: ");console.number(pid);console.line("");
                                } else {console.line("TASK AP SPAWN: INVALID OR FULL");}
                            } else {console.line("TASK AP SPAWN: VFS READ FAILED");}
                        }
                    }
                    Command::Ps => {
                        if tasks.list().next().is_none() {console.line("TASK TABLE EMPTY");}
                        for (pid,state) in tasks.list() {console.write("TASK ");console.number(pid);console.write(" ");console.line(state);}
                    }
                    Command::Dispatch => {
                        if let Some((pid,state))=tasks.dispatch() {console.write("TASK ");console.number(pid);console.write(" ");console.line(state);}
                        else {console.line("NO READY TASK");}
                    }
                    Command::Kill => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let pid=line.get(5..).and_then(|s|s.trim().parse::<u64>().ok());
                        if let Some(id)=pid.filter(|&id|tasks.request_ap_cancel(id)) {console.write("TASK ");console.number(id);console.line(" CANCEL PENDING");}
                        else if let Some(pid)=pid.filter(|&pid|tasks.cancel(pid)) {console.write("TASK ");console.number(pid);console.line(" CANCELLED");}
                        else {console.line("TASK CANCEL: NOT ACTIVE OR INVALID PID");}
                    }
                    Command::Reap => {let count=tasks.reap(frames);console.write("TASK REAPED: ");console.number(count as u64);console.line("");}
                    Command::Cat => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        let path=line.get(4..).unwrap_or("");
                        read_buffer.fill(0);
                        match storage.read(path,&mut read_buffer[..8192]) {
                            Ok(n) => {
                                let checksum=read_buffer[..n].iter().fold(2166136261u32,|h,&b|(h^u32::from(b)).wrapping_mul(16777619));
                                console.write("STORAGE LIVE READ: ");console.write(path);console.write(" BYTES: ");console.number(n as u64);console.write(" FNV32: ");console.number(checksum as u64);console.line("");
                                let hex=b"0123456789ABCDEF";console.write("HEX: ");for &b in &read_buffer[..n.min(16)]{console.byte(hex[(b>>4) as usize]);console.byte(hex[(b&15) as usize]);console.byte(b' ');}console.line("");
                                if path.eq_ignore_ascii_case("/nvme/save.txt") {console.write("NOTE TEXT: ");for &b in &read_buffer[..n]{console.byte(b);}console.line("");}
                            }
                            Err(e) => { use crate::vfs::Error::*;console.line(match e {Missing=>"STORAGE LIVE ERROR: MISSING",Path=>"STORAGE LIVE ERROR: PATH",Mount=>"STORAGE LIVE ERROR: MOUNT",Buffer=>"STORAGE LIVE ERROR: BUFFER",Chain=>"STORAGE LIVE ERROR: CHAIN",Format=>"STORAGE LIVE ERROR: FORMAT",Io=>"STORAGE LIVE ERROR: IO",Full=>"STORAGE LIVE ERROR: FULL",Handle=>"STORAGE LIVE ERROR: HANDLE",ReadOnly=>"STORAGE LIVE ERROR: READ ONLY",Unsupported=>"STORAGE LIVE ERROR: UNSUPPORTED"}); }
                        }
                    }
                    Command::Save => {
                        let line=core::str::from_utf8(&editor.data[..submitted_len]).unwrap_or("").trim();
                        match storage.save_note(line.get(5..).unwrap_or("").as_bytes()){
                            Ok(sum)=>{console.write("FILE SAVE BYTES: 64 FNV32: ");console.number(sum as u64);console.line("");console.line("FILE_SAVE_SELF_TEST_OK");},
                            Err(_)=>console.line("FILE_SAVE_SELF_TEST_FAILED")
                        }
                    }
                    Command::WriteCheck => {
                        match storage.write_check(){
                            Ok(sum)=>{console.write("STORAGE WRITE LBA: 8190 BYTES: 512 FNV32: ");console.number(sum as u64);console.line("");console.line("STORAGE_WRITE_SELF_TEST_OK");},
                            Err(_)=>console.line("STORAGE_WRITE_SELF_TEST_FAILED")
                        }
                    }
                    Command::Refresh => {
                        match storage.refresh() {Ok(new)=>{*catalog=new;console.line("STORAGE_LIVE_REFRESH_OK");},Err(_)=>console.line("STORAGE LIVE REFRESH FAILED")}
                    }
                    Command::List => {
                        for e in catalog.entries(){for b in e.display(){console.byte(b);}console.write(" ");console.number(e.size as u64);console.write(" ");for &b in e.label(){console.byte(b);}console.line("");}
                    }
                    Command::Files => {
                        if let (Some(f),Some(l))=(console.frame,files_layout) {
                            console.write(PROMPT);
                            if !l.draw(f,catalog,None){serial::line("FILES_SELF_TEST_FAILED");crate::halt();}
                            files_active=true;serial::line("FILES_LIVE_OPEN_OK");
                            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                            continue;
                        }else {for e in catalog.entries(){for b in e.display(){console.byte(b);}console.write(" ");console.number(e.size as u64);console.line("");}}
                    }
                    Command::Apps => {
                        if let (Some(f),Some(l))=(console.frame,apps_layout) {
                            console.write(PROMPT);
                            if !l.draw(f,&registry) {serial::line("APPS_SELF_TEST_FAILED");crate::halt();}
                            apps_active=true;serial::line("APPS_LIVE_OPEN_OK");
                            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                            continue;
                        } else {console.line(applications::NAME);console.write("COMPLETED: ");console.number(registry.completed());console.line("");}
                    }
                    cmd @ (Command::Alpha | Command::AlphaData | Command::AlphaCut | Command::AlphaFiles | Command::AlphaFilesCut | Command::AlphaHome) => {
                        if storage.async_active() || smp_probe.active() || file_probe.is_some() || file_pair.is_some() || file_mutation.is_some(){console.line("ALPHA: BUSY");}
                        else if let Some(f)=console.frame{
                            if let Some(a)=crate::alpha::Session::start(f,&mut tasks,frames,matches!(cmd,Command::AlphaData|Command::AlphaCut|Command::AlphaHome),cmd==Command::AlphaCut,matches!(cmd,Command::AlphaFiles|Command::AlphaFilesCut|Command::AlphaHome),cmd==Command::AlphaFilesCut){alpha=Some(a);if let Some(c)=cursor{c.toggle_cursor(pointer.x,pointer.y);}continue;}
                        }
                        console.line("ALPHA: needs free task table and 640x480 framebuffer");
                    }
                    Command::Desktop => {
                        if let (Some(f),Some(l)) = (console.frame,layout) {
                            console.write(PROMPT);
                            if !l.draw(f,false,frames.remaining()/256) { serial::line("DESKTOP_SELF_TEST_FAILED"); crate::halt(); }
                            desktop_active = true;
                            serial::line("DESKTOP_FRAMEBUFFER_SELF_TEST_OK");
                            serial::line("DESKTOP_LIVE_OPEN_OK");
                            if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
                            continue;
                        } else { console.line("Desktop requires a 640x480 framebuffer."); }
                    }
                    Command::Windows => {
                        if let (Some(f),Some(manager))=(console.frame,windows::Manager::new(width,height)) {
                            console.write(PROMPT);
                            if !manager.draw(f,frames.remaining()/256) {serial::line("WM_SELF_TEST_FAILED");crate::halt();}
                            if gpu.begin_compositor(&manager,width,height,frames.remaining()/256){gpu_cursor(&pointer);serial::line("VIRTIO_GPU_COMPOSITOR_READY_OK");}
                    wm=Some(manager); serial::line("WM_LIVE_OPEN_OK"); tasks.report_gui_workers("OPEN");
                            if let Some(f)=cursor {f.toggle_cursor(pointer.x,pointer.y);}
                            continue;
                        } else {console.line("Windows requires a 640x480 framebuffer.");}
                    }
                    Command::Settings => {
                        if let (Some(f),Some(l))=(console.frame,settings_layout){console.write(PROMPT);if !l.draw(f,config,b"READY"){serial::line("SETTINGS_SELF_TEST_FAILED");crate::halt();}settings_active=true;serial::line("SETTINGS_OPEN_OK");if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}continue;}else{console.line("Settings requires a 640x480 framebuffer.");}
                    }
                    Command::Graphics => {
                        if let Some(f)=console.frame.filter(|f|{let(w,h)=f.dimensions();w>=640&&h>=480}){
                            console.write(PROMPT);
                            let Some(batch)=(unsafe{crate::user::graphics_demo(frames)})else{serial::line("GFX_SELF_TEST_FAILED");crate::halt();};
                            if !batch.present(f){serial::line("GFX_SELF_TEST_FAILED");crate::halt();}
                            gfx_active=true;serial::line("GFX_LIVE_OPEN_OK");
                            if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}continue;
                        }else{console.line("Graphics requires a 640x480 framebuffer.");}
                    }
                    Command::Gpu => { if gpu.show() {console.line("GPU pattern ready on secondary display");} else {console.line("GPU show rejected or failed");} }
                    Command::Gpu3d => { if gpu.show_3d() {console.line("3D cube ready on secondary display");} else {console.line("3D demo rejected or failed");} }
                    Command::Gpu3dLive => {
                        let hz=unsafe{crate::timer::calibrated_tsc_rate()};
                        if hz>=crate::render3d::LIVE_FPS&&gpu.begin_live_3d(){
                            material=false;asset=false;
                            live=Some((0,unsafe{crate::timer::tsc()},hz/crate::render3d::LIVE_FPS,false,0));
                            console.line("3D LIVE 256x256 (secondary GPU): R reset/pause, N step, M material/pause, O model/pause, SPACE toggle, ESC exit");
                            if let Some(f)=cursor{f.toggle_cursor(pointer.x,pointer.y);}continue;
                        }else{console.line("3D live rejected or failed");}
                    }
                    Command::Gpu3dSpin => {
                        if let Some(fps)=gpu.spin_3d(){console.write("3D THROUGHPUT FPS x1000: ");console.number(fps);console.line("");}
                        else{console.line("3D spin rejected or failed");}
                    }
                    Command::GpuBench => {
                        if let Some(t)=gpu.benchmark(){
                            console.write("FULL MEAN TSC: ");console.number(t[0]/8);console.line("");
                            console.write("PARTIAL MEAN TSC: ");console.number(t[1]/8);console.line("");
                        }else{console.line("GPU benchmark rejected or failed");}
                    }
                    Command::GpuStop => { if gpu.stop() {console.line("GPU stopped");} else {console.line("GPU stop rejected or failed");} }
                    Command::Halt => { if storage.quiesce().is_err() {console.line("NVMe busy or unable to stop safely.");} else {console.line("CPU halted. Close the VM."); crate::halt();} }
                    Command::Unknown => console.line("Unknown command. Type HELP."),
                }
                console.write(PROMPT);
            }
        }
        if let Some(f) = cursor { f.toggle_cursor(pointer.x,pointer.y); }
    }
}
