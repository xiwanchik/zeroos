$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not (Get-Command rustup -ErrorAction SilentlyContinue)) {
    throw 'Install Rust from https://rustup.rs/ and restart PowerShell.'
}
$installedTargets = & rustup target list --installed
if ($LASTEXITCODE -ne 0) { throw 'rustup target list failed' }
if ($installedTargets -notcontains 'x86_64-unknown-uefi') {
    & rustup target add x86_64-unknown-uefi
    if ($LASTEXITCODE -ne 0) { throw 'rustup target add failed' }
}
# Build the independent freestanding Rust ELF before the UEFI kernel embeds it.
if ($installedTargets -notcontains 'x86_64-unknown-none') {
    & rustup target add x86_64-unknown-none
    if ($LASTEXITCODE -ne 0) { throw 'Native app target install failed' }
}
& rustc --edition=2021 --crate-name zeroos_native --target x86_64-unknown-none -C panic=abort -C opt-level=s -C relocation-model=static -C code-model=large -C no-redzone=yes -C link-arg=-Tapps/native.ld -C link-arg=-no-pie -C link-arg=-static -C link-arg=--build-id=none -C link-arg=-z -C link-arg=max-page-size=4096 apps/native.rs -o apps/native.elf
if ($LASTEXITCODE -ne 0 -or -not (Test-Path 'apps/native.elf')) { throw 'Native Rust ELF build failed' }
New-Item -ItemType Directory -Force 'logs' | Out-Null
Copy-Item -LiteralPath 'apps/native.elf' -Destination 'logs/native.elf' -Force
Write-Host 'Native Rust ELF built: apps/native.elf (copy in logs/native.elf)'
Write-Host ('Native ELF SHA256: ' + (Get-FileHash -LiteralPath 'apps/native.elf' -Algorithm SHA256).Hash)
& cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
$efi = Join-Path $PSScriptRoot 'target/x86_64-unknown-uefi/release/zeroos.efi'
if (-not (Test-Path $efi)) { throw "Missing EFI binary: $efi" }
$dest = Join-Path $PSScriptRoot 'esp/EFI/BOOT'
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $efi (Join-Path $dest 'BOOTX64.EFI') -Force
Write-Host 'Build complete: esp/EFI/BOOT/BOOTX64.EFI'
