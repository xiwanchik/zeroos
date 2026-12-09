# Windows x64 only. Installs missing tools with explicit user launch.
param([switch]$RuntimeOnly)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Use x64 PowerShell on x64 Windows.' }
function Refresh-ToolPath {
    $paths = @("$env:USERPROFILE\.cargo\bin", "$env:ProgramFiles\qemu")
    # Explicit CARGO_HOME takes priority over the standard default cargo bin.
    if ($env:CARGO_HOME) { $paths = ,(Join-Path $env:CARGO_HOME 'bin') + $paths }
    $paths += [Environment]::GetEnvironmentVariable('Path','Machine')
    $paths += [Environment]::GetEnvironmentVariable('Path','User')
    $env:Path = (($paths + @($env:Path)) | Where-Object { $_ } | Select-Object -Unique) -join ';'
}
Refresh-ToolPath
. "$PSScriptRoot/firmware.ps1"
# A verified prepared EFI needs QEMU, not a second Rust installation.
if (-not $RuntimeOnly) {
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    $url = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-gnu/rustup-init.exe'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('zeroos-rustup-' + [guid]::NewGuid().ToString())
    New-Item -ItemType Directory $tmp | Out-Null
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $installer = Join-Path $tmp 'rustup-init.exe'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $installer
        Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256" -OutFile "$installer.sha256"
        $expected = ((Get-Content "$installer.sha256" -Raw).Trim() -split '\s+')[0]
        if ($expected -notmatch '^[0-9a-fA-F]{64}$' -or (Get-FileHash $installer -Algorithm SHA256).Hash -ne $expected) { throw 'Rustup checksum mismatch' }
        & $installer -y --profile minimal --default-host x86_64-pc-windows-gnu --default-toolchain stable --no-modify-path
        if ($LASTEXITCODE -ne 0) { throw 'Rustup installer failed' }
    } finally { Remove-Item -LiteralPath $tmp -Recurse -Force }
    Refresh-ToolPath
}
& rustup show active-toolchain
if ($LASTEXITCODE -ne 0) {
    # Reuse the installed GNU toolchain; never implicitly select the MSVC host.
    $gnu = 'stable-x86_64-pc-windows-gnu'
    $toolchains = & rustup toolchain list
    if ($LASTEXITCODE -ne 0) { throw 'Unable to list installed Rust toolchains' }
    if (-not ($toolchains | Where-Object { ($_ -split '\s+')[0] -eq $gnu })) {
        throw 'No active toolchain and GNU stable is not installed. Run: rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal'
    }
    & rustup default $gnu
    if ($LASTEXITCODE -ne 0) { throw 'Unable to configure Rust stable' }
}
$installedTargets = & rustup target list --installed
if ($LASTEXITCODE -ne 0) { throw 'rustup target list failed' }
foreach ($target in @('x86_64-unknown-uefi','x86_64-unknown-none')) {
    if ($installedTargets -notcontains $target) {
        & rustup target add $target
        if ($LASTEXITCODE -ne 0) { throw "Rust target install failed: $target" }
    }
}
}
if (-not (Find-ZeroQemu)) {
    # Fixed release and digest published by the Windows QEMU maintainer.
    # No WinGet, Microsoft Store or App Installer required.
    $url = 'https://qemu.weilnetz.de/w64/2026/qemu-w64-setup-20260811.exe'
    $expected = '5bcf9eed634e8575a37b74f445af41a2fe4106da512d0c30c368301d4c105037fdfab40a5287367a28a957624cddebbc8c07e16c88ab6634f554cdf3d16bf543'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('zeroos-qemu-' + [guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $installer = Join-Path $tmp 'qemu-w64-setup-20260811.exe'
        $cached = $null
        if ($RuntimeOnly -and $env:ZEROOS_CI_SHARD -and $env:ZEROOS_QEMU_INSTALLER_CACHE) {
            $cached = Join-Path $env:ZEROOS_QEMU_INSTALLER_CACHE 'qemu-w64-setup-20260811.exe'
        }
        if ($cached -and (Test-Path -LiteralPath $cached -PathType Leaf)) {
            # Never execute directly out of a restored cache; verify the
            # private copy with the exact existing installer digest.
            Copy-Item -LiteralPath $cached -Destination $installer -ErrorAction Stop
            Write-Output 'QEMU pinned installer cache hit (verification follows).'
        } else {
            Write-Output 'Downloading QEMU 11.1.0 x64 (about 197 MiB)...'
            $ProgressPreference = 'SilentlyContinue'
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $installer
        }
        $actual = (Get-FileHash -LiteralPath $installer -Algorithm SHA512).Hash
        if ($actual -ne $expected) { throw 'QEMU SHA-512 mismatch. Installer will not be executed.' }
        if ($cached -and -not (Test-Path -LiteralPath $cached -PathType Leaf)) {
            New-Item -ItemType Directory -Force (Split-Path -Parent $cached) | Out-Null
            Copy-Item -LiteralPath $installer -Destination $cached -ErrorAction Stop
        }
        Write-Output 'QEMU SHA-512 verified. Starting installer; approve Windows UAC if prompted.'
        $destination = Join-Path $env:ProgramFiles 'qemu'
        # NSIS /D must be the final argument and must not be quoted.
        $p = Start-Process -FilePath $installer -ArgumentList "/S /D=$destination" -Wait -PassThru -ErrorAction Stop
        if ($p.ExitCode -ne 0) { throw "QEMU installer failed, exit code $($p.ExitCode)." }
    } finally { Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue }
    Refresh-ToolPath
}
$qemu = Find-ZeroQemu
if (-not $qemu) { throw 'QEMU not on PATH. Open a new PowerShell or add its installation directory.' }
if (-not $RuntimeOnly){
    & rustc --version
    if ($LASTEXITCODE -ne 0) { throw 'rustc check failed' }
    & cargo --version
    if ($LASTEXITCODE -ne 0) { throw 'cargo check failed' }
}else{Write-Host 'Prepared EFI runtime-only setup: Rust toolchain not required.'}
Write-Host "QEMU setup executable: $qemu"
Write-Host "QEMU setup SHA256: $((Get-FileHash -LiteralPath $qemu -Algorithm SHA256).Hash)"
& $qemu --version
$qemuExit = $LASTEXITCODE
if ($qemuExit -ne 0) { throw ('QEMU check failed: {0}; exit={1} (0x{1:X8}). No automatic fallback or reinstall.' -f $qemu, [int]$qemuExit) }
Write-Host 'ZeroOS tools ready.'
