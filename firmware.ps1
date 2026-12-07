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
# Materialize the exact pinned fixture once per imported workspace. The source
# ZIP carries only one raw NVMe image, keeping Developer's 100 MiB limit intact.
function Initialize-ZeroExt2Fixture {
    $dest = Join-Path $PSScriptRoot 'fixtures/nvme-ext2-test.img'
    $packed = Join-Path $PSScriptRoot 'tests/nvme-ext2-test.img.gz'
    $pin = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'tests/p03-baseline.json') -Raw | ConvertFrom-Json
    $expected = $pin.fixtures.'nvme-ext2-test.img'
    $size = 74727936L
    if (Test-Path -LiteralPath $dest) {
        if ((Get-Item -LiteralPath $dest).Length -ne $size -or (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -ne $expected) { throw 'Existing ext2 NVMe fixture differs from pin.' }
        return
    }
    $tmp = $dest + '.' + [Guid]::NewGuid().ToString('N') + '.tmp'
    try {
        $inputStream = [IO.File]::OpenRead($packed)
        try {
            $decoder = [IO.Compression.GZipStream]::new($inputStream,[IO.Compression.CompressionMode]::Decompress)
            try {
                $outputStream = [IO.File]::Open($tmp,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {
                    $buf = New-Object byte[] 65536
                    $total = 0L
                    while (($n = $decoder.Read($buf,0,$buf.Length)) -gt 0) {
                        $total += $n
                        if ($total -gt $size) { throw 'ext2 fixture exceeds expected size.' }
                        $outputStream.Write($buf,0,$n)
                    }
                } finally { $outputStream.Dispose() }
            } finally { $decoder.Dispose() }
        } finally { $inputStream.Dispose() }
        if ($total -ne $size -or (Get-FileHash -LiteralPath $tmp -Algorithm SHA256).Hash -ne $expected) { throw 'Packed ext2 NVMe fixture differs from pin.' }
        [IO.File]::Move($tmp,$dest)
        Write-Host ('EXT2_NVME_FIXTURE_READY SHA256 ' + $expected)
    } finally { if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp -Force } }
}
function Get-ZeroFirmware {
    param([string]$QemuPath = '', [string]$Firmware = '', [string]$FirmwareVars = '')
    Initialize-ZeroExt2Fixture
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
    param($Pair,[switch]$LegacyNvme)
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
        # Legacy is explicit and only for the historical P0.2/P0.3 comparison scripts.
        $nvmeFixture = if ($LegacyNvme) { 'nvme-test.img' } else { 'nvme-ext2-test.img' }
        Copy-Item -LiteralPath "fixtures/$nvmeFixture" -Destination "$folder/$nvmeFixture" -Force
        (Get-Item -LiteralPath "$folder/$nvmeFixture").IsReadOnly = $false
        [pscustomobject]@{ Nvme = "if=none,id=zero_nvme,format=raw,snapshot=on,file=$folder/$nvmeFixture"; Fixture = "if=none,id=zero_fixture,format=raw,snapshot=on,file=$folder/read-test.img"; Esp = "format=raw,file=fat:rw:$folder/esp"; Folder = $folder; Code = "if=pflash,unit=0,format=raw,readonly=on,file=$folder/code.fd"; Vars = "if=pflash,unit=1,format=raw,file=$folder/vars.fd" }
    } catch {
        Remove-Item -LiteralPath $folder -Recurse -Force -ErrorAction SilentlyContinue
        throw
    }
}
