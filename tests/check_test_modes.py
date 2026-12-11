"""Static and policy-model tests; PowerShell/QEMU execution is not emulated."""
from pathlib import Path
import hashlib, json, re
r=Path(__file__).resolve().parents[1]
from prepare_ext2_nvme_fixture import prepare
prepare(r)
s=(r/'smoke.ps1').read_text(); p=(r/'test-policy.ps1').read_text(); q=(r/'qmp-input.ps1').read_text()
markers=re.findall(r"'([^']+)'",s.split('$markers = @(')[1].split(')\n')[0]); skip=(r/'tests/fast-skip-markers.txt').read_text().splitlines()
assert len(markers)==425 and len(set(markers))==425
assert len(skip)==100 and len(set(skip))==100 and set(skip)<set(markers)
fast=set(markers)-set(skip); assert len(fast)==325
for m in ('ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK','ZEROOS_P4_PRINCIPAL_SERVICE_LIFECYCLE_OK','ZEROOS_P4_PACKAGE_INTEGRITY_OK','ZEROOS_P4_STDIO_SHELL_ISOLATION_OK','ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK','ZEROOS_KERNEL_READY','SMP_SELF_TEST_OK','PMM_SELF_TEST_OK','VIRTIO_GPU_SELF_TEST_OK','VIRTIO_GPU_BENCHMARK_OK'):
    assert m in fast
for m in ('WM_LIVE_DRAG_OK','GFX_LIVE_OPEN_OK','SETTINGS_SAVE_OK','STORAGE_WRITE_SELF_TEST_OK'):
    assert m in skip
assert '$skip -cnotcontains $_' in s and "if ($effectiveMode -eq 'FAST')" in s
assert "if ($effectiveMode -ne 'FULL') { $cases = @(@{Ram=512;Cpu=2}) }" in s
assert '@{Ram=256;Cpu=1},@{Ram=512;Cpu=2},@{Ram=2048;Cpu=4}' in s
assert '-BenchmarkOnly:($effectiveMode' in s
assert q.index('if ($BenchmarkOnly)') < q.index("Send-Keys @('h','e','l','x'")
assert "Wait-Guest 'VIRTIO_GPU_BENCHMARK_OK'" in q.split('if ($BenchmarkOnly)')[1].split('return')[0]
assert '$benchOk -and $blockOk' in s and '$writeOk -and $storageOk -and $appsOk -and $compositorOk' in s
assert 'NVMe backing image was modified' in s and 'logs/test-mode.txt' in s
assert 'logs/test-timing.txt' in s and 'logs/stage-timing.txt' in (r/'start.ps1').read_text()
# Host-only input pacing: no guest shortcut, preserve explicit baseline.
assert '$keyHold = 7; $keyGap = 10' in q and 'ZEROOS_QMP_SPEED1_KEYS' in q and '$keyHold = 7; $keyGap = 12' in q and '$keyHold = 7; $keyGap = 15' in q and 'ZEROOS_QMP_PREVIOUS_KEYS' in q and '$keyHold = 15; $keyGap = 30' in q
assert '$Endurance -or $env:ZEROOS_QMP_BASELINE_KEYS' in q
assert '$keyHold = 30; $keyGap = 60' in q and '$keyHold = 50; $keyGap = 120' in q
assert '$client.NoDelay = $true' in q and q.count("execute='send-key'")==1
assert 'key_calls={1} key_rpc_ms={2:F2} key_sleep_ms={3:F2}' in q
# Host-only high-resolution wait: preserve bounded 10/12/15ms pacing, no global timer changes.
assert 'CreateWaitableTimerExW' in q and '2u, 0x00100002u' in q
assert 'SetWaitableTimer(timer, ref due, 0,' in q and 'WaitForSingleObject(timer, 5000u)' in q
assert 'while (remaining > 0)' in q and 'Stopwatch.GetTimestamp() - start' in q
assert '$keyWait.Wait($keyGap)' in q and 'else { Start-Sleep -Milliseconds $keyGap }' in q
assert 'if ($null -ne $keyWait) { $keyWait.Dispose() }' in q
assert '($keyGap -eq 10 -or $keyGap -eq 12 -or $keyGap -eq 15) -and -not $BenchmarkOnly -and -not $VerifyWhpx' in q
assert 'ZEROOS_QMP_LEGACY_TIMER' in q and 'ZEROOS_QMP_LEGACY_TIMER' in s
assert 'key_timer={6}' in q and 'key_timer_policy=$keyTimerPolicy' in s
assert 'legacy_unavailable' in q and 'Write-Warning "QMP high-resolution key timer unavailable:' in q
assert "'fast_10ms'" in s and 'ZEROOS_QMP_SPEED1_KEYS' in s and "'fast_12ms'" in s and 'ZEROOS_QMP_PREVIOUS_KEYS' in s and "'fast_15ms'" in s and "'fast_30ms'" in s and "'baseline_60ms'" in s
assert 'socket.TCP_NODELAY' in (r/'tests/qmp_input.py').read_text()
version=re.search(r'^version = "(.*?)"$',(r/'Cargo.toml').read_text(),re.M).group(1)
allowed=set(re.findall(r"'([^']+)'",p.split('$allowed = @(')[1].split(')')[0]))
paths={'Cargo.toml','Cargo.lock','build.ps1','build.sh','firmware.ps1','run.ps1','run.sh'}
paths.update(f.relative_to(r).as_posix() for d in ('src','apps','fixtures','.cargo') for f in (r/d).rglob('*') if f.is_file())
paths-=allowed|{'apps/native.elf'}
def digest(path,blob):
    if re.search(r'\.(rs|toml|lock)$',path):blob=blob.decode('utf-8-sig').replace(version,'@ZEROOS_VERSION@').encode()
    return hashlib.sha256(blob).hexdigest().upper()
manifest=json.loads((r/'tests/smart-baseline.json').read_text())
actual={path:digest(path,(r/path).read_bytes()) for path in paths}
# The accepted 0.30.6 baseline remains immutable; this candidate requires FULL.
# Explicit reviewed additions; do not rebase the immutable SMART baseline.
expected_added = {
    "apps/tasktable_c.S",
    "apps/tasktable_c_ap.elf",
    "apps/tasktable_c_bsp.elf",
    "src/tasktable_migration.rs",
    "src/tasktable_pair.rs",
    "src/xstate_probe.rs",
    "src/input.rs",
    "apps/file_probe.S",
    "apps/file_probe.elf",
    "apps/file_mutation.S",
    "apps/file_mutation.elf",
    "apps/file_mutation_binary.S",
    "apps/file_mutation_binary.elf",
    "apps/file_mutation_batch.S",
    "apps/file_mutation_batch.bin",
    "apps/file_mutation_repeat.S",
    "apps/file_mutation_repeat.bin",
    "apps/file_mutation_workspace.S",
    "apps/file_mutation_workspace.bin",
    "src/ext2.rs",
    "src/ext2_lifecycle.rs",
    "src/ext2_journal.rs",
    "fixtures/ext2-admission.img",
    "fixtures/nvme-ext2-test.img",
    "fixtures/ext2-indirect.img",
    "fixtures/ext2-groups.img",
    "fixtures/ext2-nested.img",
    "fixtures/ext2-nvme-nested.img",
    "fixtures/ext2-nvme-bulk.img",
    "fixtures/ext2-nvme-sparse.img",
    "fixtures/ext2-nvme-double.img",
    "apps/workspace_reader.S",
    "apps/workspace_reader.bin",
    "apps/abi.rs",
    "apps/sdk.rs",
    "apps/ipc_probe.S",
    "apps/ipc_sender.bin",
    "apps/ipc_receiver.bin",
    "src/user_stdio.rs",
    "src/package.rs",
    "apps/package_cat.S",
    "apps/package_cat.bin",
    "apps/package_service.S",
    "apps/package_service.bin",
    "apps/principal_probe.S",
    "apps/principal_probe.bin",
    "src/user_principal.rs",
    "src/user_surface.rs",
    "src/alpha.rs",
    "apps/alpha_client.S",
    "apps/alpha_a.bin",
    "apps/alpha_b.bin",
    "apps/alpha_c.bin",
    "apps/alpha_note.S",
    "apps/alpha_note.bin",
    "apps/alpha_files.S",
    "apps/alpha_files.bin",
    "apps/alpha_document.S",
    "apps/alpha_document.bin",
    "apps/alpha_file_data.S",
    "apps/alpha_file_data.bin",
    "apps/shell.S",
    "apps/shell.bin",
    "apps/stdio_probe.S",
    "apps/stdio_probe.bin",
}
added = set(actual) - set(manifest)
missing = set(manifest) - set(actual)
assert added == expected_added, f"Core additions differ: unexpected={sorted(added-expected_added)}, absent={sorted(expected_added-added)}"
assert not missing, f"Missing SMART baseline files: {sorted(missing)}"
# Both reader artifacts are core inputs, never a SMART exception.
for path in ("apps/workspace_reader.S", "apps/workspace_reader.bin", "apps/abi.rs", "apps/sdk.rs"):
    assert path in added and path not in allowed and path not in manifest
assert {k for k in manifest if manifest[k]!=actual[k]}=={"src/smp_preempt.rs","src/smp.rs","src/terminal.rs","firmware.ps1","src/ap_ring3.rs","src/cpu.rs","src/paging.rs","src/user.rs","src/runtime_context.rs","src/thread.rs","src/keyboard.rs","src/timer.rs","src/main.rs","src/vfs.rs","src/nvme.rs","src/fat16.rs","src/fat32.rs","src/ntfs.rs","src/exfat.rs","src/gpt.rs","run.sh","apps/native.rs","apps/abi_probe.S","apps/abi_probe.elf"}
# P2-RUNTIME-4b: both test runners must reject legacy fallback in AVX diagnostics.
assert "-cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg" in s
assert "$ExpectedXstateMode -and $xsMode -cne $ExpectedXstateMode" in s
assert "$expectedXstateMode = if ($case.Whpx) { '' } elseif ($case.Normal) { '1' } else { '2' }" in s
assert s.count("Test-RuntimeSmp $data $case.Cpu $expectedXstateMode)")==3
linux=(r/'smoke.py').read_text()
assert "'-cpu', 'qemu64,+xsave,+avx,+xgetbv1,enforce=on'" in linux and "any(b!='2' for a,b in xs)" in linux
# CPU-owned probe buffers and diagnostic trace are not PASS evidence.
xs_source=(r/'src/xstate_probe.rs').read_text()
assert 'static WORK:' in xs_source and 'write_bytes(ptr,0,1)' in xs_source
assert 'let mut p=Probe' not in xs_source
assert xs_source.index('"xsave64 [r10]"') < xs_source.index('"xrstor64 [r10]"')
assert xs_source.index('"xrstor64 [r10]"') < xs_source.index('"mov eax, r8d", "xor edx, edx", "xor ecx, ecx", "xsetbv"')
assert '-debugcon file:logs/$name.xstate.log' in s and 'isa-debugcon.iobase=0xe9' in linux
# Real switch contract: keep fallback, require upper YMM across the actual stack switch.
thread=(r/'src/thread.rs').read_text()
runtime=(r/'src/runtime_context.rs').read_text()
assert 'xsave64 [rcx + 640]' in thread and 'xrstor64 [r10 + 640]' in thread
assert 'fxsave64 [rcx + 80]' in thread and 'fxrstor64 [rdx + 80]' in thread
# All 64 qwords are assigned unique values, compared after the real switch,
# and the caller's full register file is restored before returning.
for i in range(16):
    assert f'vmovdqu [rsp + {80+32*i}], ymm{i}' in thread
    assert f'vmovdqu ymm{i}, [rsp + {592+32*i}]' in thread
    assert f'vmovdqu [rsp + {592+32*i}], ymm{i}' in thread
    assert f'vmovdqu ymm{i}, [rsp + {80+32*i}]' in thread
assert 'cmp [rsp + 592 + r9 * 8], rax' in thread and thread.count('"cmp r9, 64"')==2
assert 'ZEROOS_P2_XSTATE_ALL_YMM CPU=' in s and 'ZEROOS_P2_XSTATE_ALL_YMM CPU=' in linux
for tag in (0x51ac000000000001,0xd1ac000000000001):
    assert len({tag^i^24 for i in range(64)})==64
    assert tag^24^24==tag
assert 80+512==592 and 592+512<=1128 and 1128%16==8
assert 'xstate_probe::with_extended(index,switch_round)' in runtime
assert 'tag^phase as u64^0x8000_0000_0000_0000' in runtime
assert all((tag+phase)!=(tag^phase^0x8000000000000000) for tag in (0x51ac000000000000,0x51ac000000010100) for phase in (1,2))
assert 'ZEROOS_P2_XSTATE_SWITCH CPU=' in s and 'ZEROOS_P2_XSTATE_SWITCH CPU=' in linux
# Scoped BSP Ring-3 probe is separate from timer/AP migration.
user=(r/'src/user.rs').read_text()
assert 'xrstor64 [rsi + 704]' in user and 'xsave64 [rdi + 704]' in user
assert 'vxorps ymm15, ymm15, ymm15' in user and 'xrstor64 [rsp + 32]' in user
assert 'c.extended.0[816..824]' in user and 'with_user_extended' in runtime
assert 'ZEROOS_P2_USER_XSTATE_OK' in s and 'ZEROOS_P2_USER_XSTATE_OK' in linux
# Timed BSP probe uses existing real IRQ gate, not voluntary yield.
assert 'use_xsave: bool' in user and 'ResumeContext::timed(a.entry,a.space.stack_top)' in user
assert 'read_volatile(addr_of!(CONTEXT_YIELDED))!=2' in user
assert 'counts[0]<4 || counts[1]<4' in user
assert 'ZEROOS_P2_USER_XSTATE_TIMER_OK' in s and 'ZEROOS_P2_USER_XSTATE_TIMER_OK' in linux
# Extended migration retains original legacy pass and exact ownership ACK.
migration=(r/'src/tasktable_migration.rs').read_text()
ap=(r/'src/ap_ring3.rs').read_text()
assert 'start_migration_kind(frames,false)' in migration and 'start_migration_kind(frames,true)' in migration
assert 'ack.extended!=(pid==EXTENDED_PID)' in migration
assert 'ack.extended_slices!=(if pid==EXTENDED_PID {4} else {0})' in migration
assert 'start_ap_user_slice(index,extended_slice_irq)' in ap and 'slices!=4' in ap
assert 'ZEROOS_P2_XSTATE_AP_TIMER' in s and 'ZEROOS_P2_XSTATE_AP_TIMER' in linux
assert 'xrstor64 [r8]' in ap and 'with_ap_extended(index' in ap
assert 'ZEROOS_P2_XSTATE_MIGRATION_OK' in s and 'ZEROOS_P2_XSTATE_MIGRATION_OK' in linux
# Migration records must start on a fresh line even during keyboard echo.
event_body=migration.split('fn event(name:&str, lease:ExecutionLease, progress:u64) {',1)[1].split('impl TaskTable',1)[0]
assert event_body.index('serial::line("");')<event_body.index('serial::write(if lease.pid==EXTENDED_PID')
assert 'XSAVE migration evidence mismatch' in s
# Mixed TaskTable dispatch owns the mode scope and legacy tasks cannot enter it.
assert 'if extended != context.as_ref().is_some_and(|c| c.use_xsave)' in user
assert 'let executed = if c.use_xsave' in user
assert 'with_user_extended(|| t.process.execute_inner(Some(c)))' in user
assert 'context.select_xsave(extended)' in migration
assert 'self.extended.0[512]=7' in user and 'self.extended.0.fill(0)' in user
assert 'with_user_extended' not in migration
assert 'ZEROOS_P2_XSTATE_TASKTABLE_OK' in s and 'ZEROOS_P2_XSTATE_TASKTABLE_OK' in linux
# Disk/terminal ELF admission uses qualified CPU policy; legacy fixtures stay explicit.
assert 'self.spawn_elf_mode(frames,raw,false)' in user
assert 'self.spawn_elf_mode(frames,raw,use_xsave)' in user
assert 'tasks.spawn_runtime_elf(frames,&read_buffer[..n])' in (r/'src/terminal.rs').read_text()
assert 'f[0]!=6 || f[2]!=t.process.entry+RUNTIME_XSTATE_EXIT_GATE' in user
assert 'ZEROOS_P2_XSTATE_RUNTIME_ELF_OK' in s and 'ZEROOS_P2_XSTATE_RUNTIME_ELF_OK' in linux
# Scope admission happens before touching the live CPU workspace; all
# incoming user and migrated images use the same local-mask validation.
scope=xs_source.split('fn with_extended(')[1]
assert scope.index('supported_mode(index)!=Some(2)')<scope.index('write_bytes(area,0,1)')
assert 'current_lo!=7 || current_hi!=0' in scope and 'state.ebx!=BYTES as u32' in scope
assert 'owns_runtime_idt(index)' in xs_source
assert 'image[512]&!7!=0' in xs_source and 'image[513..576]' in xs_source
assert 'valid_xsave_image(&self.extended.0)' in user
assert 'valid_xsave_image(&xs.0)' in ap and 'valid_xsave_image(&image.0)' in ap
assert 'ZEROOS_P2_XSTATE_AUDIT_OK' in s and 'ZEROOS_P2_XSTATE_AUDIT_OK' in linux
# Both hardware IRQ paths have a single consumer and no live port polling.
keyboard=(r/'src/keyboard.rs').read_text()
assert 'prepare_route(1,IRQ_VECTOR,keyboard_irq,destination)' in keyboard
assert 'prepare_route(12,MOUSE_VECTOR,mouse_irq,destination)' in keyboard
assert 'io_write(reg,io_read(reg)|(1<<16))' in keyboard
assert 'io_write(reg+1,destination)' in keyboard
assert keyboard.count('test byte ptr [rsp + 56],3')==2
assert 'input(' not in keyboard.split('pub(crate) fn dequeue_byte()')[1].split('pub struct Decoder')[0]
assert keyboard.count('head=sym HEAD,tail=sym TAIL,raw=sym RAW,drops=sym DROPS')==2
assert '"or ecx,0x200"' in keyboard
assert keyboard.count('"cmp r9,256","jae 3f","and eax,255"')==2
assert 'keyboard::enable_irq(mouse_ready)' in (r/'src/terminal.rs').read_text()
for device in ('KEYBOARD','MOUSE'):
    prefix='ZEROOS_P2_'+device+'_IRQ_'
    assert prefix+'USER_OK' in q and prefix+'USER_OK' in (r/'tests/qmp_input.py').read_text()
    for suffix in ('READY','LIVE_OK','OVERFLOW'):
        assert prefix+suffix in s and prefix+suffix in linux
# Markers emitted while the terminal prompt is open must have their own line.
assert 'fn irq_marker(marker:&str)' in keyboard
assert 'crate::serial::line("");\n    crate::serial::line(marker);' in keyboard
for device in ('KEYBOARD','MOUSE'):
    for suffix in ('LIVE_OK','USER_OK','OVERFLOW'):
        assert f'irq_marker("ZEROOS_P2_{device}_IRQ_{suffix}");' in keyboard
assert "IRQ qualification missing or duplicate: $marker" in s
assert all('ZEROOS_P2_'+device+'_IRQ_USER_OK' in s for device in ('KEYBOARD','MOUSE'))
# One ordered raw FIFO and a bounded decoded event queue; no silent overwrite.
inp=(r/'src/input.rs').read_text()
assert 'if self.len==CAPACITY {return false;}' in inp
assert 'keyboard::Raw::Reset' in inp and 'serial::try_read()' in inp
assert 'events.pump(ps2,mouse_ready)' in (r/'src/terminal.rs').read_text()
assert 'TICKS.load(Ordering::Relaxed)==before' in (r/'src/timer.rs').read_text()
for marker in ('ZEROOS_P2_INPUT_QUEUE_SELF_TEST_OK','ZEROOS_P2_INPUT_KEY_OK','ZEROOS_P2_INPUT_MOUSE_OK','ZEROOS_P2_INPUT_IRQ_WAKE_OK'):
    assert marker in s and marker in linux
# Runtime AP execution uses an immutable lease/ACK, not diagnostic PID matching.
assert 'if job.runtime {return run_runtime_job(index,id,job);}' in ap
assert 'runtime:Some(RuntimeAck' in ap and 'set_ap_fault_gate' in ap
assert 'if !crate::ap_ring3::consume_elf_ack(key) {return Err(Self::ap_runtime_failure(32,index,key.pid,key.generation));}' in user
assert 'self.ap_flight[index]=Some(RuntimeFlight' in user and 'request_ap_cancel' in user
assert 'elf_ack_for(index)' in user and 'runtime_elf_target(index)' in user
assert 'static ELF_STATE:[AtomicUsize;MAX_CPUS]' in ap
assert 'RUNTIME_ACTIVE.fetch_or(bit,Ordering::AcqRel)' in ap and 'RUNTIME_ACTIVE.fetch_and(!bit,Ordering::AcqRel)' in ap
assert 'ZEROOS_P2_AP_PARALLEL_OK' in user and 'ZEROOS_P2_AP_PARALLEL_OK' in s
assert 'tasks.spawn_ap_runtime(frames' in (r/'src/terminal.rs').read_text()
assert 'TASK AP PREEMPT: $pidValue' in s and 'TASK AP PREEMPT: 1012' in linux
assert "Wait-Guest 'TASK AP PREEMPT: 1012'" in q
# Idle-lane migration requires an exact consumed ACK and no live owner.
assert 'worked |= self.rebalance_ap_runtime()?' in user
assert 't.last_ap_ack=Some(f.lease)' in user and 't.ap_move=Some(old)' in user
assert 'loads[src]<2' in user and 't.owner.is_some()' in user
assert 'old.generation>=key.generation' in user and 'old.root!=key.root' in user
assert 'ZEROOS_P2_AP_REBALANCE' in user and 'ZEROOS_P2_AP_REBALANCE' in s and 'ZEROOS_P2_AP_REBALANCE' in linux
assert "Wait-Guest 'TASK AP PREEMPT: 1015'" in q and "Wait-Guest 'ZEROOS_P2_AP_REBALANCE PID='" in q
# AP blocking syscalls preserve the frame and share BSP's blocking policy.
assert '24=>2,35=>5,61=>6' in ap
assert 'frame.0.0[78]=0' in ap
assert '1|2|5|6|7 if f.cancel=>ProcessState::Cancelled' in user
assert user.count('resolve_block(')==3
assert 'let states:[Option<(u64,ProcessState)>;TASK_CAPACITY]' in user
assert 'TASK BLOCK: $sleepPid' in q and 'TASK WAKE: $sleepPid' in q
assert 'TASK BLOCK: 1014' in linux and 'TASK WAKE: 1014' in linux
# Actual VFS waitpid/UD fixtures and strict lifecycle ordering in both hosts.
assert 'ZEROOS_P2_AP_WAIT PID=' in user and 'ZEROOS_P2_AP_FAULT PID=' in user
assert 'fault_rip:if reason==4 && cs==0x33' in ap
assert 'TASK AP EXIT: $waitPid STATUS: 77' in q and 'TASK AP EXIT: 1016 STATUS: 77' in linux
assert 'VECTOR=6 RIP=70368744177664' in s and 'VECTOR=6 RIP=70368744177664' in linux
assert '("wait.elf", &WAIT_ELF)' in (r/'src/vfs.rs').read_text()
# Unified automatic admission on compatible BSP/AP, preserving explicit control.
assert 'fn spawn_placed_elf(' in user and 'spawn_placed_elf(frames,raw,allow_ap,false)' in user
assert 'spawn_placed_elf(frames,raw,true,true)' in user
assert 'xstate_mode(index)!=mode' in user and 'candidate<old' in user
assert 'if allow_ap && single' in user
assert 'tasks.spawn_scheduled_elf(frames' in (r/'src/terminal.rs').read_text()
assert 'Command::ExecBsp' in (r/'src/terminal.rs').read_text()
assert 'ZEROOS_P2_EXEC_ADMIT PID=' in user and 'ZEROOS_P2_EXEC_ADMIT PID=' in s and 'ZEROOS_P2_EXEC_ADMIT PID=' in linux
assert q.count('Test-AutoRuntime')==3
# Measurement contracts: real successful dispatches and coherent local HLT snapshots.
assert 'const PERF_SAMPLES:usize=64' in user
assert 'self.perf[0].add(ready_since,dispatch_tsc)' in user
assert 'self.perf[index].add(t.ready_since,dispatch_tsc)' in user
assert 'ticks[..n].sort_unstable()' in user and '(n*p+99)/100-1' in user
assert 'ZEROOS_P2_PERF_CPU CPU=' in user and 'ZEROOS_P2_PERF_CPU CPU=' in s and 'ZEROOS_P2_PERF_CPU CPU=' in linux
assert 'RUNTIME_IDLE[index].store(timer::pack_idle' in (r/'src/smp.rs').read_text()
assert 'self.hlt_tsc=self.hlt_tsc.saturating_add' in (r/'src/timer.rs').read_text()
assert "Wait-Guest 'ZEROOS_P2_PERF_END'" in q
# Endurance is opt-in and requires Windows normal FULL, not FAST/WHPX.
assert 'stress_progress=unsafe {t.process.data()}' in user
assert user.index('t.last_ap_ack=Some(f.lease)')<user.index('t.stress_progress=unsafe {t.process.data()}',user.index('t.last_ap_ack=Some(f.lease)'))
assert 'ZEROOS_P2_STRESS_TASK PID=' in user and 'ZEROOS_P2_STRESS_END' in user
assert 'key_count=self.key_count.saturating_add(1)' in (r/'src/input.rs').read_text()
assert 'mouse_count=self.mouse_count.saturating_add(1)' in (r/'src/input.rs').read_text()
assert 'while ($clock.Elapsed.TotalSeconds -lt 1800 -or $guestSeconds -lt 1800 -or $cycles -lt 30)' in q
assert 'ZEROOS_HOST_ENDURANCE_OK' in q and '$final.Free -ne $base.Free' in q
assert '-Endurance:$runEndurance' in s and '$guestSeconds -ge 1800' in s
assert 'if ($Endurance -and $effectiveMode -ne \'FULL\')' in s
assert 'if ($runEndurance -and -not $case.Whpx)' in s
assert '$runEndurance = [bool]$Endurance' in s
assert 'endurance=$($runEndurance.ToString().ToLowerInvariant())' in s
assert '-Endurance:$Endurance' in (r/'start.ps1').read_text()
assert '-TestMode FULL -Endurance' in (r/'FULL-ENDURANCE.cmd').read_text()
assert '-Endurance' not in (r/'FULL.cmd').read_text()
# Final P2 audit supplement: IRQ timestamps survive FIFO/decoder delivery;
# both host gates require latency, and endurance validates GUI worker progress.
assert keyboard.count('raw_time=sym RAW_TIME')==2
assert keyboard.count('"lfence","rdtsc"')==2
assert 'self.key_latency.add(start,now)' in inp and 'self.mouse_latency.add(start,now)' in inp
assert 'ZEROOS_P2_INPUT_LATENCY TYPE=' in inp and 'ZEROOS_P2_INPUT_LATENCY TYPE=' in s and 'ZEROOS_P2_INPUT_LATENCY TYPE=' in linux
assert 'ZEROOS_P2_GUI_WORKER PHASE=' in user and 'ZEROOS_P2_GUI_WORKER PHASE=' in q and 'ZEROOS_P2_GUI_WORKER PHASE=' in s
assert 'Stress GUI worker stalled' in q and 'Stress GUI coverage incomplete' in q
# P3.1: actual saved queue continuity across scoped read sessions.
nvme=(r/'src/nvme.rs').read_text()
assert 'read_queue:Option<Queue>' in nvme and 'self.read_queue.take()' in nvme
assert 'self.read_queue=next_queue' in nvme and 'io.quiescent()' in nvme
assert 'persistent && target!=u64::MAX' in nvme
assert nvme.count('self.with_read_device(|disk|')==2
assert 'ZEROOS_P3_NVME_READ_QUEUE REUSED=' in nvme and 'ZEROOS_P3_NVME_READ_QUEUE REUSED=' in s and 'ZEROOS_P3_NVME_READ_QUEUE REUSED=' in linux
assert 'Test-PersistentNvme $data $true' in s and 'Test-PersistentNvme $data $false' in s
assert "Wait-Guest 'ZEROOS_P3_NVME_READ_QUIESCENT'" in q
# P3.2: bounded single-command completion state machine; real split read.
assert 'pending:Option<Pending>' in nvme
assert 'unsafe fn begin(' in nvme and 'unsafe fn poll(' in nvme
assert 'if !self.quiescent() {return false;}' in nvme
assert 'self.pending=None;' in nvme and 'self.failed=true;serial::line("NVME COMMAND TIMEOUT")' in nvme
assert nvme.index('self.pending=Some(Pending')<nvme.index('if !db.write32(self.id as usize*8,self.tail)')
assert 'self.begin(regs,db,cmd) && self.wait(regs,db)' in nvme
assert 'ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1' in nvme and 'ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1' in s and 'ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1' in linux
# P3.3: real read-only controller error + intentional expiry, both reset
# before the fresh normal read. Do not equate deadline injection with hang.
assert 'unsafe fn recovery_test(' in nvme and 'if !recovery_test(regs,db,p)' in nvme
assert 'command(2,1,backend.data,BLOCKS as u32' in nvme
assert '(status>>17)&0x7ff!=0x80' in nvme
assert 'while timer::tsc().wrapping_sub(token.start)<token.timeout' in nvme
assert 'backend.io.pending!=Some(token)' in nvme
assert nvme.count('let stopped=stop_controller(regs);')==3
for marker in ('ZEROOS_P3_NVME_ERROR SC=128 CID=1','ZEROOS_P3_NVME_RECOVERY_STOP ERROR','ZEROOS_P3_NVME_AFTER_ERROR_READ_OK CID=1','ZEROOS_P3_NVME_DEADLINE_MS: ','ZEROOS_P3_NVME_RECOVERY_STOP DEADLINE'):
    assert marker in nvme and marker in s and marker in linux
assert s.count('-and $splitOk -and $recoveryOk')==2
# P3.4a: actual pending DMA survives one scheduler iteration; mappings do not.
assert 'async_read:Option<AsyncRead>' in nvme and 'fn poll_async(' in nvme
assert 'self.async_read=Some(state);return Ok(completed)' in nvme
assert 'self.failed || self.async_active() || !self.owns_controller()' in nvme
assert 'const ASYNC_MAX:usize=32' in nvme and 'pub bytes:[u8;512]' in nvme
assert 'lbas.iter().any(|&lba|lba>=BLOCKS)' in nvme and 'list[..lbas.len()].copy_from_slice(lbas)' in nvme
assert 'let mut bytes=[0u8;512]' in nvme and '86269381' not in nvme
terminal=(r/'src/terminal.rs').read_text()
assert terminal.index('let scheduled=scheduled || ap_scheduled;')<terminal.index('storage.poll_async()')<terminal.index('events.pump(ps2,mouse_ready)')
assert 'ZEROOS_P3_ASYNC_DONE COUNT=32' in terminal and 'ZEROOS_P3_ASYNC_DONE COUNT=32' in s and 'ZEROOS_P3_ASYNC_DONE COUNT=32' in linux
for marker in ('ZEROOS_P3_ASYNC_BOUNDS_OK','ZEROOS_P3_ASYNC_LIST_BEGIN','ZEROOS_P3_ASYNC_LIST_DONE COUNT=3'):
    assert marker in terminal and marker in s and marker in linux
assert "Wait-Guest 'ZEROOS_P3_ASYNC_LIST_DONE COUNT=3'" in q
assert "Wait-Guest 'ZEROOS_P3_ASYNC_WORKERS_END'" in q
# P3.5a: exact acknowledged BSP wait token, no raw DMA/user pointer.
assert 'IoRead(u64)' in user and 'Some(Block::IoRead(_)) | None => false' in user
assert 'Some(Block::IoRead(lease.generation))' in user and 't.io_probe && !t.ap_runtime && arg==0' in user
assert 't.blocked!=Some(Block::IoRead(token))' in user and 'c.frame[14]=result' in user
assert 'fn io_wait_request(' in user and 'fn finish_io_wait(' in user
assert '"cmp rax, 0x5b01"' in user and '"mov qword ptr [rip + {yielded}], 5"' in user
assert 'tasks.finish_io_wait(pid,token,hash as u64)' in terminal
assert 'tasks.finish_io_wait(pid,token,-5i64 as u64)' in terminal
for marker in ('ZEROOS_P3_IO_SPAWN PID=','ZEROOS_P3_IO_BLOCK PID=','ZEROOS_P3_IO_SUBMIT PID=','ZEROOS_P3_IO_COMPLETE PID=','ZEROOS_P3_IO_WAKE PID=','ZEROOS_P3_IO_PEER PHASE='):
    assert (marker in user or marker in terminal) and marker in s and marker in linux
# P3.5b: AP saved syscall -> exact ACK -> BSP-owned blocked token.
assert '61=>6,0x5b01=>7' in ap and '"cmp rax,0x5b01"' in ap
assert 'Some(Block::IoRead(f.lease.generation))' in user
assert user.index('self.ap_flight[index]=None;')<user.index('Some(Block::IoRead(f.lease.generation))')
assert 'spawn_io_probe(frames,cmd==Command::IoWaitAp)' in terminal
assert 'ZEROOS_P3_IO_AP_BLOCK PID=' in user and 'ZEROOS_P3_IO_AP_EXIT PID=' in user
for marker in ('ZEROOS_P3_IO_AP_BLOCK PID=','ZEROOS_P3_IO_AP_EXIT PID=','ZEROOS_P3_IO_AP_UNAVAILABLE'):
    assert marker in s and marker in linux
# P3.5c: cancel after actual submission, reclaim, reuse slot, reject stale completion.
assert 'tasks.cancel(pid) || tasks.reap(frames)!=1' in terminal
assert 'tasks.finish_io_wait(old,token,hash as u64)' in terminal
assert 'tasks.finish_io_wait(new,token,hash as u64)' in terminal
assert 'tasks.io_wait_request()!=Some((new,next_token))' in terminal
assert 'frames.remaining()!=free || storage.async_active()' in terminal
for marker in ('ZEROOS_P3_IO_CANCEL_BEGIN PID=','ZEROOS_P3_IO_CANCEL_REAP PID=','ZEROOS_P3_IO_STALE_REJECT PID=','ZEROOS_P3_IO_CANCEL_CLEAN FREE='):
    assert marker in terminal and marker in s and marker in linux
# P3.5d: actual CQ error, safe stop, EIO delivery and explicit fresh reset.
assert 'self.start_async_inner(&[BLOCKS])' in nvme
assert 'self.error_probe_stopped=verified_error && stop_ok && disabled' in nvme
assert 'state.count==1 && state.done==0 && state.lba()==BLOCKS' in nvme
assert 'storage.reset_error_probe()' in terminal and 'storage.start_async_error_probe()' in terminal
for marker in ('ZEROOS_P3_IO_ERROR_BEGIN PID=','ZEROOS_P3_IO_ERROR_CQ SC=128 CID=','ZEROOS_P3_IO_ERROR PID=','ZEROOS_P3_IO_ERROR_RESET PID=','ZEROOS_P3_IO_ERROR_CLEAN FREE='):
    assert (marker in nvme or marker in terminal) and marker in s and marker in linux
# P3.6a clean read-through cache. All misses use real scoped DMA;
# hits return before any MMIO, reset/write sessions invalidate.
assert 'const CACHE_SLOTS:usize=8' in nvme and 'cache:[CacheEntry;CACHE_SLOTS]' in nvme
assert 'if !persistent {self.invalidate_cache();}' in nvme
assert 'if self.cache[slot].lba==lba' in nvme and 'self.with_session(u64::MAX,true,false' in nvme
assert nvme.index('return Ok(true);',nvme.index('fn read_cached_sector'))<nvme.index('self.with_session(u64::MAX,true,false')
assert 'self.cache[slot]=CacheEntry{lba,bytes}' in nvme
assert 'storage.cache_probe()' in terminal
for marker in ('ZEROOS_P3_CACHE_BEGIN CID=','ZEROOS_P3_CACHE_READ INDEX=','ZEROOS_P3_CACHE_DMA_CMDS: ','ZEROOS_P3_CACHE_INVALIDATE CID=','ZEROOS_P3_CACHE_BOUNDS_OK','ZEROOS_P3_CACHE_DONE CID='):
    assert marker in nvme and marker in s and marker in linux
# P3.6b: ordinary VFS sessions share the clean sector cache.
assert "cache:Option<&'a mut [CacheEntry;CACHE_SLOTS]>" in nvme
assert 'let cached=persistent && trace;' in nvme and 'if cached {backend.cache=Some(&mut self.cache);}' in nvme
assert 'backend.logical_reads==backend.commands+backend.cache_hits' in nvme
assert 'if self.cache.is_some() || !permitted' in nvme
assert 'ZEROOS_P3_VFS_CACHE REQUESTS=' in nvme and 'ZEROOS_P3_VFS_CACHE REQUESTS=' in s and 'ZEROOS_P3_VFS_CACHE REQUESTS=' in linux
# P3.6c actual scratch write/flush/stop, cold miss and warm hit.
assert 'self.with_session(SCRATCH_LBA,false,false' in nvme
assert 'self.cache.iter().any(|e|e.lba!=u64::MAX)' in nvme
assert 'storage.cache_coherence_probe()' in terminal
for marker in ('ZEROOS_P3_COHERENCE_BEGIN CID=','ZEROOS_P3_COHERENCE_WARM FNV32=','ZEROOS_P3_COHERENCE_FLUSH_OK','ZEROOS_P3_COHERENCE_DMA_CMDS: ','ZEROOS_P3_COHERENCE_STOP_OK','ZEROOS_P3_COHERENCE_READ INDEX=','ZEROOS_P3_COHERENCE_RESTORED'):
    assert marker in nvme and marker in s and marker in linux
# P3.6d: quiesce rejects active I/O, flushes exact saved queue, stops and
# disables DMA before publishing paused state. Fresh lazy reopen only.
assert 'pub(crate) fn quiesce(' in nvme and 'pub(crate) fn resume_storage(' in nvme
assert 'q.submit(regs,db,command(0,1,0,0,0,0))' in nvme
assert 'if !mapped || !clean || !disabled {self.failed=true;return Err(Error::Io);}' in nvme
assert 'storage.quiesce().is_err()' in terminal and 'storage.quiesce_probe()' in terminal
for marker in ('ZEROOS_P3_QUIESCE_BUSY_OK','ZEROOS_P3_QUIESCE_DRAIN CID=2','ZEROOS_P3_QUIESCE_FLUSH CID=','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_QUIESCE_BLOCKED_OK','ZEROOS_P3_QUIESCE_REOPEN CID=1'):
    assert marker in nvme and marker in s and marker in linux
# P3.7a: scoped file handles, real FAT16 range reads and explicit read-only mode.
vfs=(r/'src/vfs.rs').read_text();fat16=(r/'src/fat16.rs').read_text()
assert 'const HANDLES:usize=4' in vfs and 'id.checked_add(1)' in vfs
assert 'fn read_handle(' in vfs and 'fn seek(' in vfs and 'fn close(' in vfs
assert 'if write {return Err(Error::ReadOnly);}' in vfs
assert 'fn read_range(' in fat16 and 'self.data+u64::from(c-2)*512+start-pos' in fat16
assert 'storage.file_api_probe()' in terminal
for marker in ('ZEROOS_P3_FILE_API_BEGIN','ZEROOS_P3_FILE_API_OPEN_OK SIZE=700 SLOTS=4','ZEROOS_P3_FILE_API_RANGE_OK OFFSET=500 BYTES=200','ZEROOS_P3_FILE_API_EOF_OK OFFSET=4294967296','ZEROOS_P3_FILE_API_CHAIN_OK','ZEROOS_P3_FILE_API_HANDLES_OK','ZEROOS_P3_FILE_API_DONE'):
    assert marker in nvme and marker in s and marker in linux
# P3.7b: FAT32 scoped read API and directory traversal, preserving FAT16.
fat32=(r/'src/fat32.rs').read_text()
assert 'fn stat_file(' in fat32 and 'fn read_range(' in fat32
assert 'disk_offset+start-pos' in fat32 and 'if c<EOC{return Err(Error::Chain);}' in fat32
assert 'storage.file_api_fat32_probe()' in terminal
for marker in ('ZEROOS_P3_FAT32_API_BEGIN','ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3','ZEROOS_P3_FAT32_API_RANGE_OK OFFSET=500 BYTES=256','ZEROOS_P3_FAT32_API_TAIL_OK OFFSET=756 BYTES=144','ZEROOS_P3_FAT32_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_FAT32_API_CHAIN_OK','ZEROOS_P3_FAT32_API_HANDLES_OK','ZEROOS_P3_FAT32_API_DONE'):
    assert marker in nvme and marker in s and marker in linux
# P3.7c: NTFS scoped read API; validate MFT reference, attributes,
# resident data and full run map before any nonresident range transfer.
ntfs=(r/'src/ntfs.rs').read_text()
assert 'fn file_record(' in ntfs and 'fn stat_file(' in ntfs and 'fn read_range(' in ntfs
assert 'self.read_runs(&r,offset,&mut out[..n])' in ntfs
assert 'storage.file_api_ntfs_probe()' in terminal
for marker in ('ZEROOS_P3_NTFS_API_BEGIN','ZEROOS_P3_NTFS_API_DIRECTORY_OK ENTRIES=2','ZEROOS_P3_NTFS_API_RESIDENT_OK OFFSET=6 BYTES=12','ZEROOS_P3_NTFS_API_RANGE_OK OFFSET=4080 BYTES=256','ZEROOS_P3_NTFS_API_TAIL_OK OFFSET=4900 BYTES=100','ZEROOS_P3_NTFS_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_NTFS_API_HANDLES_OK','ZEROOS_P3_NTFS_API_DONE'):
    assert marker in nvme and marker in s and marker in linux
# P3.7d: shared exFAT chain validation before any ranged transfer.
exfat=(r/'src/exfat.rs').read_text()
assert 'fn stat_file(' in exfat and 'fn read_range(' in exfat and 'fn load_range(' in exfat
assert exfat.index('chain[..i].contains(&c)')<exfat.index('self.layout.offset(c)?+start-pos')
assert 'storage.file_api_exfat_probe()' in terminal
for marker in ('ZEROOS_P3_EXFAT_API_BEGIN', 'ZEROOS_P3_EXFAT_API_DIRECTORY_OK ENTRIES=5', 'ZEROOS_P3_EXFAT_API_FRAGMENTED_OK OFFSET=4080 BYTES=256', 'ZEROOS_P3_EXFAT_API_CONTIGUOUS_OK OFFSET=4080 BYTES=120', 'ZEROOS_P3_EXFAT_API_TAIL_OK OFFSET=4900 BYTES=100', 'ZEROOS_P3_EXFAT_API_EOF_OK OFFSET=18446744073709551615', 'ZEROOS_P3_EXFAT_API_CHAIN_OK', 'ZEROOS_P3_EXFAT_API_HANDLES_OK', 'ZEROOS_P3_EXFAT_API_DONE'):
    assert marker in nvme and marker in s and marker in linux
# P3.8a: actual CPL3 file request, acknowledged BSP context and private stack.
assert 'Some(Block::FileRead(lease.generation))' in user and 't.file_probe && !t.ap_runtime' in user
assert 'fn file_stack_alias(' in user and 'offset.checked_add(len)?>4096' in user
assert 'storage.user_file_at(path,op==1,offset,&mut bounce[..len as usize])' in user
assert 'fn user_file_at(' in nvme and 'tasks.service_file_probe(storage)' in terminal
assert 'file_stack_alias(space,ptr,40+path_len)' in user and 'path_len>40' in user
assert 'matches!(mount,"nvme"|"fat32"|"ntfs"|"exfat"|"ext2")' in user
assert 'i<5 or 10<=i<19' in linux and '$i -ge 10 -and $i -lt 19' in s
for marker in ('ZEROOS_P3_USER_FILE_BEGIN','ZEROOS_P3_USER_FILE_RET','ZEROOS_P3_USER_FILE_CLEAN'):
    assert marker in user+terminal and marker in s and marker in linux
assert 'file_handles:UserFiles' in user and 'file_handles:UserFiles::new()' in user
assert 'ZEROOS_P3_USER_FILE_REAP PID=' in user and 'ZEROOS_P3_USER_FILE_REAP PID=' in s and 'ZEROOS_P3_USER_FILE_REAP PID=' in linux
# P3.8d: two isolated live file tasks, both fully exercised and reaped.
assert 'spawn_file_pair' in user and 'tasks.spawn_file_pair(frames)' in terminal
assert 'first.process.space.root==second.process.space.root' in user
assert '$cacheDma.Count -ne 101' in s and 'len(dma)==101' in linux
for marker in ('ZEROOS_P3_FILE_PAIR_BEGIN','ZEROOS_P3_FILE_PAIR_RET','ZEROOS_P3_FILE_PAIR_REAP','ZEROOS_P3_FILE_PAIR_CLEAN'):
    assert marker in user+terminal and marker in s and marker in linux
# Ordinary ELF jobs must remain admissible after the two live SMP probe rounds.
smp=(r/'src/smp.rs').read_text()
assert 'fn runtime_completed_command(seq:u64)->u64' in smp
assert 'if seq==RUNTIME_TAG {STOP} else {seq}' in smp
assert 'runtime_completed_command(RUNTIME_SEQ.load(Ordering::Acquire))' in smp
assert 'cmd!=completed || slot.completed.load(Ordering::Acquire)!=completed' in smp
assert 'RUNTIME_SEQ.load(Ordering::Acquire)!=seq' in smp
assert 'let id=first_runtime_ap()?' in smp
assert 'slot.command.load(Ordering::Acquire)!=completed' in smp
assert q.index("Wait-Guest 'SMP_RUNTIME_PROBE_OK'")<q.index("            Test-ApRuntime")
# Model exact two-round evidence; reject fallback, mixed, missing or wrong CPU rows.
def xstate_valid(rows, cpus, mode):
    return rows==[(i,mode) for _ in range(2) for i in range(cpus)]
for cpus in (1,2,4):
    valid=[(i,2) for _ in range(2) for i in range(cpus)]
    assert xstate_valid(valid,cpus,2)
    assert not xstate_valid([(i,1) for i,_ in valid],cpus,2)
    assert not xstate_valid(valid[:-1],cpus,2)
    assert not xstate_valid([(cpus,2)]+valid[1:],cpus,2)
    assert not xstate_valid([(0,1)]+valid[1:],cpus,2)
# Model of the policy's fail-closed matching rules.
def choose(request,inventory):return request if request!='SMART' else ('SMART' if inventory==manifest else 'FULL')
assert choose('SMART',manifest)=='SMART'
assert choose('SMART',actual)=='FULL'
assert choose('FULL',actual)=='FULL' and choose('FAST',actual)=='FAST'
for core in ('src/smp.rs','src/paging.rs','src/nvme.rs','apps/native.rs','fixtures/nvme-test.img'):
    changed=dict(actual);changed[core]='0'*64;assert choose('SMART',changed)=='FULL'
changed=dict(actual);changed['src/new_driver.rs']='0'*64;assert choose('SMART',changed)=='FULL'
changed=dict(actual);changed.pop('src/smp.rs');assert choose('SMART',changed)=='FULL'
assert "return 'FULL'" in p and 'Core file inventory changed' in p
for m in ('FAST','SMART','FULL'):assert f'-TestMode {m}' in (r/(m+'.cmd')).read_text()
print('PASS: mode policy model, 425 full / 325 fast markers, fail-closed core inventory, benchmark route and timings (static checks only)')

assert "else {lba==self.write_target}" in nvme and "crate::ext2::fixture_write_allowed(lba)" in nvme

# FULL must not publish a success artifact when a required Linux job fails.
ci=(r/'.github/workflows/ci.yml').read_text()
offline=ci.split('  offline:\n',1)[1].split('  windows-prepare:',1)[0]
aggregate=ci.split('  windows-full:\n',1)[1]
assert 'runs-on: ubuntu-24.04' in offline and 'runs-on: ubuntu-latest' not in offline
assert 'command -v ld.lld || packages+=(lld)' in offline
assert 'sudo apt-get install -y --no-install-recommends "${packages[@]}"' in offline
assert 'for tool in e2fsck clang ld.lld objcopy readelf python3; do' in offline
assert 'set -euo pipefail' in offline and 'git rev-parse HEAD | tee evidence/SOURCE_COMMIT.txt' in offline
assert 'python3 tests/check_desktop_document.py | tee evidence/native-desktop-document-model.txt' in offline
def check_full_gate(aggregate):
    assert 'needs: [build, offline, windows-prepare, windows-shards]' in aggregate
    for job,env in [('build','BUILD_RESULT'),('offline','OFFLINE_RESULT'),('windows-prepare','PREPARE_RESULT'),('windows-shards','SHARDS_RESULT')]:
        assert f'{env}: ${{{{ needs.{job}.result }}}}' in aggregate
    assert aggregate.index("GetEnvironmentVariable($name) -cne 'success'") < aggregate.index('actions/download-artifact@v4')
    assert "@('BUILD_RESULT','OFFLINE_RESULT','PREPARE_RESULT','SHARDS_RESULT')" in aggregate
    assert 'name: zeroos-offline-${{ github.sha }}' in aggregate
    assert "'full-offline/SOURCE_COMMIT.txt' -Raw).Trim() -cne $env:GITHUB_SHA" in aggregate
    assert "'offline-toolchain.txt','native-desktop-document-model.txt','e2fsck-version.txt','e2fsck.txt'" in aggregate
    assert 'Copy-Item -LiteralPath full-offline -Destination logs/offline -Recurse -Force' in aggregate
    assert "if: success()" in aggregate.split('actions/upload-artifact@v4',1)[1]
check_full_gate(aggregate)
# The historical two-job contract and bypasses must fail, even if the rest
# of the workflow still contains all the original recovery markers.
for broken in (
    aggregate.replace('needs: [build, offline, windows-prepare, windows-shards]', 'needs: [windows-prepare, windows-shards]',1),
    aggregate.replace("@('BUILD_RESULT','OFFLINE_RESULT','PREPARE_RESULT','SHARDS_RESULT')", "@('BUILD_RESULT','PREPARE_RESULT','SHARDS_RESULT')",1),
    aggregate.replace("GetEnvironmentVariable($name) -cne 'success'", "GetEnvironmentVariable($name) -ceq 'success'",1),
    aggregate.replace('if: success()', 'if: always()',1),
    aggregate.replace("'full-offline/SOURCE_COMMIT.txt' -Raw).Trim() -cne $env:GITHUB_SHA", "'full-offline/SOURCE_COMMIT.txt' -Raw).Trim() -ceq $env:GITHUB_SHA",1),
):
    try:check_full_gate(broken)
    except (AssertionError,ValueError):continue
    raise AssertionError('unsafe FULL gate accepted')
print('PASS: explicit independent LTS/toolchain, all-job qualification and exact-source offline evidence contracts')

# Windows PowerShell variables are case-insensitive; do not shadow read-only HOME.
# Require the actual VM route planner to be exercised before building Windows EFI.
def check_desktop_host_plan(host):
    assert not re.search(r'(?i)\$(?:\{home\}|home\b)',host), 'automatic HOME variable collision'
    assert 'function Get-ZeroDesktopPersistencePlan(' in host
    assert '$plan=Get-ZeroDesktopPersistencePlan -Cut $Cut' in host
    assert '$bootMode=$plan.BootMode; $phases=$plan.Phases' in host
host=(r/'desktop-persistence.ps1').read_text()
check_desktop_host_plan(host)
for bad in (host.replace('$isHome','$home'),host.replace('$isHome','$HoMe'),host.replace('$isHome','${HOME}')):
    try:check_desktop_host_plan(bad)
    except AssertionError:continue
    raise AssertionError('automatic variable collision accepted')
prepare_ci=ci.split('  windows-prepare:\n',1)[1].split('  windows-shards:',1)[0]
assert prepare_ci.index(r'& .\tests\check_desktop_persistence_plan.ps1')<prepare_ci.index(r'& .\build.ps1')
plan_test=(r/'tests/check_desktop_persistence_plan.ps1').read_text()
assert plan_test.count("|two_separate_qemu_processes'")==7 and plan_test.count("|single_qemu_seeded_recovery'")==3
assert '$plan=Get-ZeroDesktopPersistencePlan -Cut $mode' in plan_test
assert '$invalidRejected' in plan_test and 'Get-Variable -Name HOME -ValueOnly' in plan_test
print('PASS: early Windows route preflight contract and 3 case-insensitive HOME collision regressions (static)')
