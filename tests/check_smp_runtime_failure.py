"""Static diagnostic contract. Does not execute a guest or claim FULL."""
from pathlib import Path
import re
root = Path(__file__).resolve().parents[1]
src = (root / "src/smp.rs").read_text()
probe = src.split("impl RuntimeProbe {",1)[1].split("// Each directed IPI",1)[0]
codes = [int(x) for x in re.findall(r"self\.failure\((\d+),",probe)]
expected = {1,2,10,11,12,20,21,22,23,24,25,30,31,40,41,42,43,44,45,46,47,48,49,50,51,52,53,99}
assert len(codes) == len(expected) and set(codes) == expected
assert 'wrapping_sub(self.since)>=self.rate.saturating_mul(2)' in probe
assert 'if !self.step(frames) { self.phase=ProbePhase::Failed; return false; }' in probe
helper = probe.split("fn failure(",1)[1].split("fn publish(",1)[0]
assert 'SMP_RUNTIME_PROBE_ERROR ROUND=' in helper
for field in (' PHASE=', ' SEQ=', ' CODE=', ' LANE=', ' JOB='):
    assert field in helper
assert 'serial::line("");' in helper
assert 'ProbePhase::Prepare => 1' in helper and 'ProbePhase::Arrive => 2' in helper and 'ProbePhase::Drain => 3' in helper
step = probe.split("fn step(",1)[1]
assert step.count("return false;") == 2  # both propagate already logged publish failures
assert step.count('serial::line("SMP_RUNTIME_PROBE_OK");') == 1
assert step.index("self.round=1;") < step.index('serial::line("SMP_RUNTIME_PROBE_OK");')
assert 'if self.round==0 { DEPTH } else { 1 }' in step
assert 'RUNTIME_RELEASE.store(self.seq,Ordering::Release)' in step
assert 'RUNTIME_SEQ.store(seq,Ordering::Release)' in step
smoke = (root / "smoke.ps1").read_text()
trace = smoke.split('if (Test-Path -LiteralPath "logs/$name.xstate.log") {',1)[1].split('$proc.Dispose()',1)[0]
assert '[string]::IsNullOrEmpty($trace)' in trace and "$trace = '<empty>'" in trace
assert trace.index("IsNullOrEmpty") < trace.index("$trace.Trim()")
assert '$pass = $false' in trace and 'if ($pass) { $reason =' in trace
assert "Test-RuntimeSmp $data $case.Cpu $expectedXstateMode" in smoke
assert "SMP_RUNTIME_.*FAILED" in smoke
assert "PERSISTENCE $persistenceStatus" in smoke
print("SMP diagnostic contract: 28 unique failure codes; existing gates retained; no VM claim")

# AP scheduler and worker failure reporting is static, not VM execution.
user = (root / "src/user.rs").read_text()
runtime = user.split("fn ap_runtime_failure(",1)[1].split("\n}\n",1)[0]
bsp_codes = [int(x) for x in re.findall(r"Self::ap_runtime_failure\((\d+),", runtime)]
assert len(bsp_codes) == 23 and set(bsp_codes) == {10,11,12,*range(20,36),40,41,42,43}
assert "AP_RUNTIME_ERROR CODE=" in runtime and " AP_CODE=" in runtime
assert "let limit=f.rate.saturating_mul(2);" in runtime
assert "observed.wrapping_sub(f.since)>=limit" in runtime
assert "completed.checked_sub(f.since).is_none_or(|elapsed|elapsed>=limit)" in runtime
assert "now.checked_sub(completed).is_none()" in runtime
assert "since:dispatch_tsc,rate,before,cancel:false" in runtime
assert "consume_elf_ack(key)" in runtime and "self.ap_flight[index]=None" in runtime
assert runtime.index("consume_elf_ack(key)") < runtime.index("self.ap_flight[index]=None")
ap = (root / "src/ap_ring3.rs").read_text()
assert "compare_exchange(0,code,Ordering::Release,Ordering::Relaxed)" in ap
assert "ELF_ERROR[index].load(Ordering::Acquire)" in ap
assert "record_elf_error(index,120)" in src
assert set(map(int,re.findall(r"(?:record_elf_error|runtime_job_failure)\(index,(\d+)\)", ap))) == {100,101,*range(110,118)}
print("AP runtime diagnostic contract: 23 BSP codes, 11 AP codes; no VM claim")

# Completion is timed, not the subsequent observation; invalid clock order
# and late/pending operations still fail. This is a policy model, not TCG.
def outcome(start,rate,observed,done,now):
    if done is None:
        return "pending" if start <= observed < start+rate*2 else "fail"
    return "accept" if done != 0 and start <= done < start+rate*2 and done <= now else "fail"
assert outcome(100,10,110,None,110) == "pending"
assert outcome(100,10,120,None,120) == "fail"
assert outcome(100,10,150,119,150) == "accept"
assert outcome(100,10,150,120,150) == "fail"
assert outcome(100,10,150,121,150) == "fail"
assert outcome(100,10,150,99,150) == "fail"
assert outcome(100,10,150,0,150) == "fail"
assert outcome(100,10,110,115,114) == "fail"
assert outcome(100,10,110,110,111) == "accept"
assert outcome(100,10,99,None,99) == "fail"
assert ap.index("ELF_FINISHED_TSC[index].store(0,Ordering::Relaxed)") < ap.index("ELF_STATE[index].store(ELF_READY,Ordering::Release)")
assert ap.index("ELF_FINISHED_TSC[index].store(crate::timer::tsc(),Ordering::Release)") < ap.index("ELF_STATE[index].store(if ok {ELF_DONE} else {ELF_FAILED},Ordering::Release)")
assert runtime.index("let completed=crate::ap_ring3::elf_completion_tsc(index)") < runtime.index("consume_elf_ack(key)")
assert runtime.index("consume_elf_ack(key)") < runtime.index("AP_RUNTIME_ON_TIME_LATE_POLL PID=")
preempt=(root/"src/smp_preempt.rs").read_text()
assert "let mut mask=0x1000u64" in preempt
assert set(map(int,re.findall(r"mask\|=(\d+);",preempt)))=={1,2,4,8,16,32,64,128}
assert "SMP_UNIFIED_ERROR CODE=" in src and "SMP_UNIFIED_LANE_ERROR LANE=" in src
assert set(map(int,re.findall(r"return unified_failure\((\d+),",src)))==set(range(1,10))
print("AP completion deadline policy: 10 model cases, publication order and unified failure diagnostics; no VM claim")

# AP phase and timer snapshots are diagnostic only. Both interrupt handlers
# save r10/rdx before the counter and restore the old context as before.
assert "static AP_USER_TIMER_HITS:[AtomicU64;256]" in ap
for name in ("slice_irq","extended_slice_irq"):
    irq=ap.split('unsafe extern "efiapi" fn '+name+'() {',1)[1].split("\n}\n",1)[0]
    assert irq.index('"push r10"') < irq.index('"lock inc qword ptr [r10 + rdx*8]"')
    assert irq.index('"shr edx, 24"') < irq.index('"lock inc qword ptr [r10 + rdx*8]"') < irq.index('"shl rdx, 6"')
    assert "timer_hits = sym AP_USER_TIMER_HITS" in irq
assert set(map(int,re.findall(r"elf_phase\(index,(\d+)\)",ap)))==set(range(1,10))
assert ap.index("ELF_PHASE[index].store(0,Ordering::Relaxed)") < ap.index("ELF_STATE[index].store(ELF_READY,Ordering::Release)")
assert ap.index("elf_phase(index,9)") < ap.index("ELF_STATE[index].store(if ok {ELF_DONE} else {ELF_FAILED},Ordering::Release)")
assert "AP_RUNTIME_PROGRESS PHASE=" in runtime and " TIMER_HITS=" in runtime
assert "AP_RUNTIME_PENDING START=" in runtime
assert set(map(int,re.findall(r"return preempt_failure\((\d+),",src)))==set(range(1,9))
assert set(map(int,re.findall(r"detail\|=(\d+);",preempt)))=={1,2,4,8,16,32,64,128}
assert "SMP_PREEMPT_LANE_ERROR LANE=" in src
print("AP phase/IRQ and SMP preempt failure reporting contracts; no VM claim")

# Weighted migration uses hardware one-shot; the independent periodic LVT
# remains periodic, but its countdown is rephased at every context switch.
irq=preempt.split('unsafe extern "efiapi" fn irq() {',1)[1].split("\n}\n",1)[0]
interval=preempt.split("unsafe fn interval(",1)[1].split("/// Prime all pairs",1)[0]
periodic=preempt.split("pub unsafe fn run(index: usize, id: u8)",1)[1].split("pub(crate) fn preempt_error",1)[0]
assert "timer::start_smp_preempt(index, irq,quantum)" in periodic and "timer::CAL_RELOAD.checked_mul(2)" in periodic
assert "timer::start_user_slice(irq)" in interval and "timer::start_ap_user_slice(index,irq)" in interval
assert "start_smp_preempt" not in interval
rearm='"mov dword ptr [r10 + 0x380], eax"'
assert irq.count(rearm)==1
assert irq.index('"fxrstor64 [rax + rcx]"') < irq.index('"mov rsp, [rax + rbx*8]"') < irq.index(rearm) < irq.index('"pop r15"')
stop='"mov dword ptr [rax + 0x380], 0"'
eoi='"mov dword ptr [r10 + 0xb0], 0"'
assert irq.count(stop)==1 and irq.count(eoi)==2
assert irq.index(stop)<irq.index('"inc qword ptr [r15 + {count}]"')<irq.index('"fxsave64 [rax + rcx]"')
assert irq.index('"mov rsp, [rax + rbx*8]"')<irq.index(eoi)<irq.index('"test rbx, rbx", "jz 16f"')<irq.index(rearm)
assert '"9:", "mov r10, qword ptr [rip + {base}]", "mov dword ptr [r10 + 0xb0], 0"' in irq
assert '"mov dword ptr [rax + 0xb0], 0"' not in irq
assert '"mov [r15 + {stall}], r8"' in irq and 'stall = const offset_of!(Lane, first_stall)' in irq
assert '" STALL_IRQ="' in src and '" STALL_WORKER="' in src
assert 'lane.first_stall.load(Ordering::Acquire)' in preempt
timer=(root/"src/timer.rs").read_text()
assert 'PERIODIC | VECTOR as u32' in timer.split('fn start_smp_preempt(',1)[1].split('fn start_ap_user_slice(',1)[0]
assert 'PERIODIC | VECTOR as u32' in timer.split('fn start_preempt(',1)[1].split('fn start_user_slice(',1)[0]
assert 'quantum = const offset_of!(Lane, quantum)' in irq
assert 'lane.quantum.store(u64::from(timer::CAL_RELOAD),Ordering::Relaxed)' in interval
assert '"mov eax, [r10 + 0x220]"' in irq and '"mov [r15 + {stall_elapsed}], rax"' in irq
assert '" STALL_ELAPSED_TSC="' in src and '" STALL_PENDING_BEFORE_ARM="' in src
assert '"lock or qword ptr [r15 + {failed}], 1"' in irq
assert '"lock or qword ptr [rax + {failed}], 2"' in preempt
assert "lane.failed.load(Ordering::Acquire)==0" in periodic and "lane.failed.load(Ordering::Acquire)==0" in interval
assert "lane.count.load(Ordering::Acquire)==9" in periodic
assert "let (irqs,slices)=if mode==1 {(3,[0,1,1])} else {(7,[0,4,2])};" in interval
# Independent schedule model: initial dispatcher tick plus one IRQ per worker
# slice and fresh reload per selected worker; no rearm after final return.
def schedule(mode):
    current=0
    switches=[]
    rearms=0
    for count in range(1, {0:9,1:3,2:7}[mode]+1):
        if count=={0:9,1:3,2:7}[mode]:
            current=0
        elif mode==2:
            current=2 if count in (3,6) else 1
        else:
            current=2 if current==1 else 1
        switches.append(current)
        if current:
            rearms+=1
    return switches,rearms
assert schedule(0)==([1,2,1,2,1,2,1,2,0],8)
assert schedule(1)==([1,2,0],2)
assert schedule(2)==([1,1,2,1,1,2,0],6)
# A periodic timer can queue another IRQ if a context switch outlasts
# one interval. Pausing its countdown during the switch prevents that
# source of premature expiry, without counting or retrying failed slices.
def switch_model(handler_ticks, reload, paused):
    assert reload>0 and handler_ticks>=0
    return (0,reload) if paused else (handler_ticks//reload, reload-handler_ticks%reload)
for handler in (0,1,9,10,11,100):
    assert switch_model(handler,10,True)==(0,10)
assert switch_model(11,10,False)==(1,9)
assert '"lock or qword ptr [r15 + {failed}], 1"' in irq
assert "lane.failed.load(Ordering::Acquire)==0" in periodic and "lane.failed.load(Ordering::Acquire)==0" in interval
print("Rephased periodic and one-shot IRQ contracts; exact schedules, fatal no-progress, model only")
