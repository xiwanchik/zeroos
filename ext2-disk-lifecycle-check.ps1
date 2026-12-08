param([string]$LogZip='')
$ErrorActionPreference='Stop'
$report=Join-Path $PSScriptRoot 'ext2-disk-lifecycle-fsck.txt'
try {
    if (-not $LogZip) {$LogZip=(Read-Host 'Path to FULL logs ZIP').Trim('"')}
    $LogZip=(Resolve-Path -LiteralPath $LogZip).Path
    if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) {throw 'WSL unavailable'}
    $linuxRoot=(& wsl.exe --exec wslpath -a $PSScriptRoot | Out-String).Trim().Replace([string][char]0,'')
    if ($LASTEXITCODE -ne 0 -or -not $linuxRoot.StartsWith('/')) {throw 'WSL project path conversion failed'}
    $linuxLog=(& wsl.exe --exec wslpath -a $LogZip | Out-String).Trim().Replace([string][char]0,'')
    if ($LASTEXITCODE -ne 0 -or -not $linuxLog.StartsWith('/')) {throw 'WSL logs path conversion failed'}
    $old=$ErrorActionPreference
    try {
        $ErrorActionPreference='Continue'
        & wsl.exe --exec python3 "$linuxRoot/tests/check_ext2_disk_lifecycle.py" $linuxLog 2>&1 | ForEach-Object {"$_"} | Tee-Object -FilePath $report
        $code=$LASTEXITCODE
    } finally {$ErrorActionPreference=$old}
    Write-Host "Report: $report"
    exit $code
} catch {"BLOCKED: $($_.Exception.Message)" | Tee-Object -FilePath $report;exit 2}
