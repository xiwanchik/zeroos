param([string]$QemuPath = '', [string]$Firmware = '', [switch]$Headless, [switch]$SkipBuild, [ValidateRange(128,32768)][int]$Ram = 512, [ValidateRange(1,32)][int]$Cpu = 2, [string]$SerialLog = "", [string]$FirmwareVars = "", [ValidateSet("tcg","whpx")][string]$Accelerator = "tcg", [switch]$Diagnostic)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not $SkipBuild) { & "$PSScriptRoot/build.ps1" }
if (-not (Test-Path -LiteralPath "esp/EFI/BOOT/BOOTX64.EFI")) { throw "Build first." }
. "$PSScriptRoot/firmware.ps1"
$pair = Get-ZeroFirmware -QemuPath $QemuPath -Firmware $Firmware -FirmwareVars $FirmwareVars
$serial = 'stdio'
if ($SerialLog) {
    $parent = Split-Path -Parent $SerialLog
    if ($parent) { New-Item -ItemType Directory -Force $parent | Out-Null }
    Remove-Item -LiteralPath $SerialLog -ErrorAction SilentlyContinue
    $serial = "file:$SerialLog"
}
$flash = New-ZeroFlash -Pair $pair
try {
    $argv = @('-machine','q35','-accel',$Accelerator,'-m',"${Ram}M",'-smp',"$Cpu",'-drive',$flash.Code,'-drive',$flash.Vars,'-drive',$flash.Esp,'-drive',$flash.Fixture,'-device','ide-hd,drive=zero_fixture,bus=ide.1','-drive',$flash.Nvme,'-device','nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0','-vga','std','-device','virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu','-net','none','-serial',$serial,'-monitor','none','-no-reboot','-no-shutdown')
    if ($Headless) { $argv += @('-display','none') }
    else { $argv += @('-display','sdl,gl=off') }
    if ($Diagnostic) { $argv += @('-fw_cfg','name=opt/zeroos/boot-mode,string=diagnostic') }
    Write-Host ('QEMU arguments: ' + ($argv -join ' '))
    & $pair.Qemu @argv
    if ($LASTEXITCODE -ne 0) { throw "QEMU failed with exit code $LASTEXITCODE" }
} finally {
    Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue
}
