# Run offline checks in an already installed WSL distribution. Never install software automatically.
$ErrorActionPreference = 'Stop'
$report = Join-Path $PSScriptRoot 'ext2-offline-fsck.txt'
try {
    if (-not (Get-Command wsl.exe -ErrorAction SilentlyContinue)) { throw 'WSL unavailable. Use Linux and sh tests/check_ext2_all_fsck.sh instead.' }
    $linuxRoot = (& wsl.exe --exec wslpath -a $PSScriptRoot | Out-String).Trim().Replace([string][char]0,'')
    if ($LASTEXITCODE -ne 0 -or -not $linuxRoot.StartsWith('/')) { throw 'WSL path conversion failed. An installed Linux distribution is required.' }
    # cmd.exe redirection is not used; capture native stdout and stderr together.
    $old = $ErrorActionPreference
    try {
        $ErrorActionPreference = 'Continue'
        & wsl.exe --exec sh "$linuxRoot/tests/check_ext2_all_fsck.sh" 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $report
        $code = $LASTEXITCODE
    } finally { $ErrorActionPreference = $old }
    Write-Host "Report: $report"
    exit $code
} catch {
    "BLOCKED: $($_.Exception.Message)" | Tee-Object -FilePath $report
    exit 2
}
