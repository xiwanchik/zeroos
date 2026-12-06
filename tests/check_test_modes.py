"""Static and policy-model tests; PowerShell/QEMU execution is not emulated."""
from pathlib import Path
import hashlib, json, re
r=Path(__file__).resolve().parents[1]
s=(r/'smoke.ps1').read_text(); p=(r/'test-policy.ps1').read_text(); q=(r/'qmp-input.ps1').read_text()
markers=re.findall(r"'([^']+)'",s.split('$markers = @(')[1].split(')\n')[0]); skip=(r/'tests/fast-skip-markers.txt').read_text().splitlines()
assert len(markers)==420 and len(set(markers))==420
assert len(skip)==100 and len(set(skip))==100 and set(skip)<set(markers)
fast=set(markers)-set(skip); assert len(fast)==320
for m in ('ZEROOS_KERNEL_READY','SMP_SELF_TEST_OK','PMM_SELF_TEST_OK','VIRTIO_GPU_SELF_TEST_OK','VIRTIO_GPU_BENCHMARK_OK'):
    assert m in fast
for m in ('WM_LIVE_DRAG_OK','GFX_LIVE_OPEN_OK','SETTINGS_SAVE_OK','STORAGE_WRITE_SELF_TEST_OK'):
    assert m in skip
assert '$skip -cnotcontains $_' in s and "if ($effectiveMode -eq 'FAST')" in s
assert "if ($effectiveMode -ne 'FULL') { $cases = @(@{Ram=512;Cpu=2}) }" in s
assert '@{Ram=256;Cpu=1},@{Ram=512;Cpu=2},@{Ram=2048;Cpu=4}' in s
assert '-BenchmarkOnly:($effectiveMode' in s
assert q.index('if ($BenchmarkOnly)') < q.index("foreach ($key in @('h','e','l','x'")
assert "Wait-Guest 'VIRTIO_GPU_BENCHMARK_OK'" in q.split('if ($BenchmarkOnly)')[1].split('return')[0]
assert '$benchOk -and $blockOk' in s and '$writeOk -and $storageOk -and $appsOk -and $compositorOk' in s
assert 'NVMe backing image was modified' in s and 'logs/test-mode.txt' in s
assert 'logs/test-timing.txt' in s and 'logs/stage-timing.txt' in (r/'start.ps1').read_text()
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
assert set(actual)-set(manifest)=={"apps/tasktable_c.S","apps/tasktable_c_ap.elf","apps/tasktable_c_bsp.elf","src/tasktable_migration.rs","src/tasktable_pair.rs","src/xstate_probe.rs"}
assert not set(manifest)-set(actual)
assert {k for k in manifest if manifest[k]!=actual[k]}=={"src/smp.rs","src/terminal.rs","firmware.ps1","src/ap_ring3.rs","src/cpu.rs","src/paging.rs","src/user.rs","src/runtime_context.rs"}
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
print('PASS: mode policy model, 420 full / 320 fast markers, fail-closed core inventory, benchmark route and timings (static checks only)')
