# Shared UEFI launcher for Windows PowerShell 5.1 and later.
# Setup and launch must resolve the same executable, preferring the qualified pin.
function Find-ZeroQemu {
    $pinFile = Join-Path $PSScriptRoot 'tests/p03-baseline.json'
    if (Test-Path -LiteralPath $pinFile -PathType Leaf) {
        $pin = Get-Content -LiteralPath $pinFile -Raw | ConvertFrom-Json
        if ($pin.qemu -and (Test-Path -LiteralPath $pin.qemu -PathType Leaf)) {
            return (Resolve-Path -LiteralPath $pin.qemu -ErrorAction Stop).Path
        }
        Write-Host 'Qualified QEMU pin is absent; checking installed QEMU on PATH.'
    }
    $cmd = Get-Command qemu-system-x86_64 -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { return $cmd.Source }
    $candidate = Join-Path $env:ProgramFiles 'qemu/qemu-system-x86_64.exe'
    if (Test-Path -LiteralPath $candidate -PathType Leaf) { return $candidate }
}
function Get-ZeroFirmware {
    param([string]$QemuPath = '', [string]$Firmware = '', [string]$FirmwareVars = '')
    if (-not $QemuPath) { $QemuPath = Find-ZeroQemu }
    if (-not $QemuPath) { throw 'QEMU not installed or not on PATH. Run setup.ps1.' }
    $QemuPath = (Resolve-Path -LiteralPath $QemuPath -ErrorAction Stop).Path
    $dir = Split-Path -Parent $QemuPath
    if (-not $Firmware) {
        foreach ($candidate in @('share/edk2-x86_64-code.fd','share/qemu/edk2-x86_64-code.fd','share/OVMF_CODE_4M.fd','share/OVMF_CODE.fd','OVMF_CODE.fd')) {
            $p = Join-Path $dir $candidate
            if (Test-Path -LiteralPath $p -PathType Leaf) { $Firmware = $p; break }
        }
    }
    if (-not $Firmware) { throw 'UEFI CODE not found. Specify -Firmware and -FirmwareVars.' }
    $code = Get-Item -LiteralPath $Firmware -ErrorAction Stop
    if (-not $FirmwareVars) {
        $varsName = switch ($code.Name) {
            'edk2-x86_64-code.fd' { 'edk2-i386-vars.fd' }
            'OVMF_CODE_4M.fd' { 'OVMF_VARS_4M.fd' }
            'OVMF_CODE.fd' { 'OVMF_VARS.fd' }
            default { throw 'Unknown firmware pair. Specify -FirmwareVars explicitly.' }
        }
        $FirmwareVars = Join-Path $code.DirectoryName $varsName
    }
    $vars = Get-Item -LiteralPath $FirmwareVars -ErrorAction Stop
    foreach ($f in @($code,$vars)) {
        if ($f.PSIsContainer -or $f.Length -le 0 -or ($f.Length % 4096) -ne 0) { throw "Invalid pflash image: $($f.FullName) ($($f.Length) bytes)" }
    }
    if ($code.FullName -eq $vars.FullName) { throw 'CODE and VARS must be different files.' }
    Write-Host "QEMU executable: $QemuPath"
    Write-Host "UEFI CODE: $($code.FullName) ($($code.Length) bytes)"
    Write-Host "UEFI VARS: $($vars.FullName) ($($vars.Length) bytes)"
    Write-Host 'UEFI mode: separate pflash CODE (read-only), private VARS and private writable ESP'
    [pscustomobject]@{ Qemu = $QemuPath; Code = $code.FullName; Vars = $vars.FullName }
}
function New-ZeroFlash {
    param($Pair)
    # Relative paths prevent native command-line quoting issues; never write into Program Files.
    $folder = '.vm/' + [guid]::NewGuid().ToString('N')
    New-Item -ItemType Directory -Force -Path $folder | Out-Null
    try {
        Copy-Item -LiteralPath $Pair.Code -Destination "$folder/code.fd" -Force
        Copy-Item -LiteralPath $Pair.Vars -Destination "$folder/vars.fd" -Force
        (Get-Item -LiteralPath "$folder/vars.fd").IsReadOnly = $false
        $bootDir = "$folder/esp/EFI/BOOT"
        New-Item -ItemType Directory -Force -Path $bootDir | Out-Null
        Copy-Item -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Destination "$bootDir/BOOTX64.EFI" -Force
        (Get-Item -LiteralPath "$bootDir/BOOTX64.EFI").IsReadOnly = $false
        Copy-Item -LiteralPath 'fixtures/read-test.img' -Destination "$folder/read-test.img" -Force
        (Get-Item -LiteralPath "$folder/read-test.img").IsReadOnly = $false
        Copy-Item -LiteralPath 'fixtures/nvme-test.img' -Destination "$folder/nvme-test.img" -Force
        (Get-Item -LiteralPath "$folder/nvme-test.img").IsReadOnly = $false
        [pscustomobject]@{ Nvme = "if=none,id=zero_nvme,format=raw,snapshot=on,file=$folder/nvme-test.img"; Fixture = "if=none,id=zero_fixture,format=raw,snapshot=on,file=$folder/read-test.img"; Esp = "format=raw,file=fat:rw:$folder/esp"; Folder = $folder; Code = "if=pflash,unit=0,format=raw,readonly=on,file=$folder/code.fd"; Vars = "if=pflash,unit=1,format=raw,file=$folder/vars.fd" }
    } catch {
        Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
        throw
    }
}
