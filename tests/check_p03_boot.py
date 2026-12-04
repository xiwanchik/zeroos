"""Static guard for GPU boot teardown and Windows qualification wiring, not QEMU execution."""
from pathlib import Path
r=Path(__file__).resolve().parents[1]
s=(r/'src/virtio_gpu.rs').read_text(); reset=s.split('unsafe fn reset(')[1].split('unsafe fn addr')[0]
assert reset.index('if status==0') < reset.index('VIRTIO GPU RESET WRITE BEGIN') < reset.index('c.write8(20,0)') < reset.index('VIRTIO GPU RESET WRITE DONE') < reset.index('c.read8(20)==Some(0)') < reset.index('VIRTIO GPU RESET ACK')
assert 'rate.saturating_mul(3)' in reset
boot=s.split('pub unsafe fn self_test(')[1].split('// Five serialized')[0]
assert boot.index('let dma_off_before=pci::virtio_gpu_dma(false') < boot.index('let stopped=reset(c)') < boot.index('let dma_off=pci::virtio_gpu_dma(false')
assert 'ran&&stopped&&dma_off_before&&dma_off' in boot and 'if stopped&&dma_off_before&&dma_off' in boot
assert 'if !ok || !off {return None;}' in boot
q=(r/'p03-qualify.ps1').read_text();smoke=(r/'smoke.ps1').read_text()
assert q.count('Ram=')==3 and '$round -le 10' in q and '$watch.Elapsed.TotalSeconds -lt 30' in q
assert 'New-ZeroFlash -Pair $pair' in q and 'Check-Protected' in q and '$meta[$key] -ne $baseline.$key' in q
assert '$baseline.candidate.SHA' not in q and '$protected[\'esp/EFI/BOOT/BOOTX64.EFI\']' in q
assert 'IDLE_TIMER_WAKE_OK' in q and 'VIRTIO_GPU_DMA_STOP_OK' in q and 'VIRTIO GPU BOOT DMA QUIESCE RESULT: 1' in q
assert q.index('Export-Csv') < q.index("if ($state -ne 'BOOT_PASS')")
assert smoke.index('p03-qualify.ps1') < smoke.index('foreach ($case in $cases)')
assert "if ($RepeatP03 -and $effectiveMode -eq 'FULL')" in smoke[:smoke.index('p03-qualify.ps1')]
assert '-qmp tcp:127.0.0.1:${tracePort},server=on,wait=off' in q and '-d cpu_reset -D $name.reset.log' in q
assert 'ConnectAsync' in q and '$connect.Wait(1500)' in q and '$pending.Wait($Remaining)' in q
assert "if ($state -ne 'BOOT_PASS' -and -not $proc.HasExited)" in q and "if ($Trace) { Save-BootFailure" in q
assert q.index('Save-BootFailure -Port') < q.index('$proc.Kill()') < q.index('Export-Csv')
for command in ('query-status','query-cpus-fast','info registers','screendump','info block'):
    assert command in q
assert 'qmp_connect_on_failure_only=[bool]$Trace' in q and 'original no-QMP symptom not proven fixed' in q
assert "display='sdl,gl=off'" in q and '-display sdl,gl=off -serial' in q
assert ' -display help' in q and 'no automatic display fallback' in q
assert q.index('no automatic display fallback') < q.index('foreach ($profile')
run=(r/'run.ps1').read_text()
assert "else { $argv += @('-display','sdl,gl=off') }" in run
assert "if ($Headless) { $argv += @('-display','none') }" in run
print('PASS: GPU reset trace, verified DMA quiesce, pinned visible boot qualification before FULL (static)')

# Normal qualification uses same device/launch configuration as manual run, without instrumentation.
assert '[switch]$Trace' in q and 'qmp=[bool]$Trace' in q and 'cpu_reset_trace=[bool]$Trace' in q
base_args=q.split('$argsLine="-machine',1)[1].split('"',1)[0]
assert '-qmp' not in base_args and '-d cpu_reset' not in base_args
assert 'if ($Trace) {\n                    $tracePort=Get-TracePort' in q
assert 'DIAGNOSTIC SDL VISIBLE BOOTS 30/30 PASS' in q
call=next(line for line in smoke.splitlines() if 'p03-qualify.ps1' in line)
assert '-Trace' not in call
