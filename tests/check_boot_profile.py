"""Static source contract and independent validation model, not an actual VM."""
from pathlib import Path
import re
root=Path(__file__).resolve().parents[1]
main=(root/'src/main.rs').read_text(); term=(root/'src/terminal.rs').read_text()
ps=(root/'smoke.ps1').read_text(); py=(root/'smoke.py').read_text()
qps=(root/'qmp-input.ps1').read_text(); qpy=(root/'tests/qmp_input.py').read_text()
phases=('PCI_GPU','STORAGE','SMP','PROCESSES','TERMINAL')
for phase in phases[:-1]: assert main.count(f'boot_phase("{phase}", profile_start)')==1
assert term.count('boot_phase("TERMINAL", profile_start)')==1
assert main.index('timer::self_test()') < main.index('BOOT PROFILE TSC HZ:') < main.index('pci::self_test()')
assert main.index('boot_phase("STORAGE"') < main.index('smp::self_test') < main.index('boot_phase("SMP"')
assert term.index('boot_phase("TERMINAL"') < term.index('ZEROOS_KERNEL_READY')
assert 'end.wrapping_sub(start)' in main and 'timer::calibrated_tsc_rate()' in main
assert ps.count('-and $profileOk -and')==2
assert 'missing or invalid post-calibration boot timings' in py
assert '$keyHold = 30; $keyGap = 60' in qps and '$keyHold = 50; $keyGap = 120' in qps
assert '(50, .12)' in qpy and '(30, .06)' in qpy
assert 'ZEROOS_QMP_SLOW_KEYS' in qpy and 'ZEROOS_QMP_SLOW_KEYS' in qps
assert "'hold-time'=50" not in qps and 'Start-Sleep -Milliseconds 120' not in qps
assert "'hold-time':50" not in qpy and 'time.sleep(.12)' not in qpy
assert qps.count("'hold-time'=$keyHold")==1 and qps.count("execute='send-key'")==1 and qpy.count("'hold-time':hold")==6
run=(root/'run.ps1').read_text();assert 'ValidateSet("tcg","whpx")' in run and '$Accelerator = "tcg"' in run and "'-accel',$Accelerator" in run
assert '-accel tcg' in ps and 'accelerator=tcg' in ps and 'input_pacing=$pacing' in ps
# Values must be positive, unique and complete; no arbitrary speed threshold.
def valid(log):
 return all(len(re.findall(rf'(?m)^BOOT PROFILE {phase} TSC: [1-9][0-9]*\r?$',log))==1 for phase in phases) and len(re.findall(r'(?m)^BOOT PROFILE TSC HZ: [1-9][0-9]*\r?$',log))==1
sample='BOOT PROFILE TSC HZ: 2000000000\n'+''.join(f'BOOT PROFILE {phase} TSC: 12345\n' for phase in phases)
assert valid(sample) and valid(sample.replace('\n','\r\n'))
assert not valid(sample.replace('SMP TSC: 12345','SMP TSC: 0'))
assert not valid(sample+'BOOT PROFILE SMP TSC: 12345\n')
assert not valid(sample.replace('TERMINAL TSC: 12345\n',''))
print('PASS: boot phase instrumentation, mandatory positive counters, real QMP pacing, opt-in manual accelerator (static/model)')
