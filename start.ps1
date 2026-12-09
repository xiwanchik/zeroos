param([switch]$SkipSetup, [switch]$ShowWindow, [ValidateSet('FAST','SMART','FULL')][string]$TestMode = 'SMART', [switch]$Endurance, [ValidateSet("All","Matrix","Recovery1","Recovery2")][string]$QualificationShard="All", [switch]$PreparedEfi)
$ErrorActionPreference = 'Stop'
if ($PreparedEfi -and ($QualificationShard -eq 'All' -or $TestMode -ne 'FULL' -or $ShowWindow)){throw 'Prepared EFI is restricted to explicit CI FULL shards'}
Set-Location $PSScriptRoot
New-Item -ItemType Directory -Force 'logs' | Out-Null
Remove-Item -LiteralPath 'logs/results.txt','logs/test-mode.txt','logs/test-timing.txt','logs/stage-timing.txt' -ErrorAction SilentlyContinue
$total = [Diagnostics.Stopwatch]::StartNew()
function Invoke-TimedStage([string]$Name,[scriptblock]$Action) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    try { & $Action } finally {
        $line = ('{0}={1:F2}s' -f $Name,$watch.Elapsed.TotalSeconds)
        $line | Add-Content 'logs/stage-timing.txt'
        Write-Host "TIMING $line"
    }
}
try {
    if (-not $SkipSetup) { Invoke-TimedStage 'setup' { & "$PSScriptRoot/setup.ps1" -RuntimeOnly:$PreparedEfi } }
    if ($PreparedEfi){
        if (-not (Test-Path 'esp/EFI/BOOT/BOOTX64.EFI') -or -not (Test-Path 'apps/native.elf')){throw 'Prepared artifact missing'}
        'build=shared_prepared_efi' | Add-Content 'logs/stage-timing.txt'
        Copy-Item -LiteralPath 'apps/native.elf' -Destination 'logs/native.elf' -Force
    }else{Invoke-TimedStage 'build' { & "$PSScriptRoot/build.ps1" }}
    Invoke-TimedStage 'smoke' { & "$PSScriptRoot/smoke.ps1" -TestMode $TestMode -Endurance:$Endurance -QualificationShard $QualificationShard }
} finally {
    ('total={0:F2}s' -f $total.Elapsed.TotalSeconds) | Add-Content 'logs/stage-timing.txt'
}
if ($ShowWindow) { & "$PSScriptRoot/run.ps1" -SkipBuild }
