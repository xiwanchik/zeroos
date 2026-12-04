"""Static Windows launcher contract: shared pin-first resolver; no list coercion."""
from pathlib import Path

root = Path(__file__).resolve().parents[1]
lookup = ('Get-Command qemu-system-x86_64 -CommandType Application '
          '-ErrorAction SilentlyContinue | Select-Object -First 1')
firmware = (root / 'firmware.ps1').read_text()
setup = (root / 'setup.ps1').read_text(encoding='utf-8-sig')
assert firmware.count(lookup) == 1
assert 'Get-Command qemu-system-x86_64' not in setup
resolver = firmware.split('function Find-ZeroQemu {')[1].split('function Get-ZeroFirmware {')[0]
assert resolver.index('return (Resolve-Path -LiteralPath $pin.qemu') < resolver.index(lookup)
assert 'Test-Path -LiteralPath $pin.qemu -PathType Leaf' in resolver
assert 'if (-not $QemuPath) { $QemuPath = Find-ZeroQemu }' in firmware
assert 'Resolve-Path -LiteralPath $QemuPath' in firmware
assert '. "$PSScriptRoot/firmware.ps1"' in setup
assert 'if (-not (Find-ZeroQemu)) {' in setup
assert '$qemu = Find-ZeroQemu' in setup
assert '& $qemu --version' in setup and '$qemuExit = $LASTEXITCODE' in setup
assert 'QEMU setup executable: $qemu' in setup and 'QEMU setup SHA256:' in setup
assert 'exit={1} (0x{1:X8})' in setup
assert 'No automatic fallback or reinstall.' in setup
for name in ['run.ps1', 'smoke.ps1']:
    assert 'Get-ZeroFirmware -QemuPath $QemuPath' in (root / name).read_text()
print('QEMU discovery static contract OK (shared pin-first resolver, explicit override preserved)')
