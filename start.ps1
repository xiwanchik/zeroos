param([switch]$SkipSetup, [switch]$ShowWindow, [ValidateSet('FAST','SMART','FULL')][string]$TestMode = 'SMART', [switch]$Endurance)
$ErrorActionPreference = 'Stop'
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
    if (-not $SkipSetup) { Invoke-TimedStage 'setup' { & "$PSScriptRoot/setup.ps1" } }
    Invoke-TimedStage 'build' { & "$PSScriptRoot/build.ps1" }
    Invoke-TimedStage 'smoke' { & "$PSScriptRoot/smoke.ps1" -TestMode $TestMode -Endurance:$Endurance }
} finally {
    ('total={0:F2}s' -f $total.Elapsed.TotalSeconds) | Add-Content 'logs/stage-timing.txt'
}
if ($ShowWindow) { & "$PSScriptRoot/run.ps1" -SkipBuild }
