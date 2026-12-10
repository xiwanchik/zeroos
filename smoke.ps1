param([string]$QemuPath = '', [string]$Firmware = '', [int]$Timeout = 90, [string]$FirmwareVars = "", [ValidateSet("FAST","SMART","FULL")][string]$TestMode = "SMART", [switch]$RepeatP03, [switch]$ProbeWhpx, [switch]$Endurance, [ValidateSet("All","Matrix","Recovery1","Recovery2")][string]$QualificationShard="All")
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (-not (Test-Path 'esp/EFI/BOOT/BOOTX64.EFI')) { throw 'Build first.' }
. "$PSScriptRoot/firmware.ps1"
. "$PSScriptRoot/qmp-input.ps1"
. "$PSScriptRoot/persistence.ps1"
. "$PSScriptRoot/desktop-persistence.ps1"
$pair = Get-ZeroFirmware -QemuPath $QemuPath -Firmware $Firmware -FirmwareVars $FirmwareVars
New-Item -ItemType Directory -Force 'logs' | Out-Null
$results = @()
. "$PSScriptRoot/test-policy.ps1"
$effectiveMode = Resolve-ZeroTestMode -Requested $TestMode
# P2 endurance is a separate qualification, not a routine FULL regression.
# A caller must explicitly request it; never run it on a reduced matrix.
if ($Endurance -and $effectiveMode -ne 'FULL') { throw 'Endurance requires FULL matrix.' }
$runEndurance = [bool]$Endurance
if ($QualificationShard -ne 'All' -and ($effectiveMode -ne 'FULL' -or $TestMode -ne 'FULL' -or $runEndurance -or $ProbeWhpx -or $RepeatP03)){throw 'Qualification shards require explicit ordinary FULL; not standalone qualification'}
Write-Host "TEST POLICY: mode=$effectiveMode endurance=$runEndurance"
$cases = @(@{Ram=256;Cpu=1},@{Ram=512;Cpu=2},@{Ram=2048;Cpu=4})
if ($effectiveMode -ne 'FULL') { $cases = @(@{Ram=512;Cpu=2}) }
# FULL validates both modes using the same EFI on all three profiles.
$normalCases = @($cases | ForEach-Object { @{Ram=$_.Ram;Cpu=$_.Cpu;Normal=$true} })
$cases = @($normalCases) + @($cases)
# Remove only this harness's prior outputs. Never mix results across runs.
foreach ($old in @('ram256-cpu1','ram512-cpu2','ram2048-cpu4','ram512-cpu2-fast','ram256-cpu1-normal','ram512-cpu2-normal','ram2048-cpu4-normal')) {
    foreach ($suffix in @('.package-integrity.txt','.serial.log','.stderr.log','.stdout.log','.xstate.log','.serial.log.gpu.ppm','.serial.log.wm-initial.gop.ppm','.serial.log.wm-initial.gpu.ppm','.serial.log.wm-drag.gop.ppm','.serial.log.wm-drag.gpu.ppm')) {
        Remove-Item -LiteralPath ('logs/' + $old + $suffix) -ErrorAction SilentlyContinue
    }
}
Remove-Item -LiteralPath 'logs/results.txt','logs/test-mode.txt','logs/test-timing.txt','logs/boot-environment.json' -ErrorAction SilentlyContinue
$bootPollMs = if ($env:ZEROOS_SLOW_POLL -eq '1') { 250 } else { 50 }
$pacing = if ($env:ZEROOS_QMP_SLOW_KEYS -eq '1') { 'slow_120ms' } elseif ($runEndurance -or $env:ZEROOS_QMP_BASELINE_KEYS -eq '1') { 'baseline_60ms' } elseif ($env:ZEROOS_QMP_SAFE_KEYS -eq '1') { 'fast_30ms' } elseif ($env:ZEROOS_QMP_PREVIOUS_KEYS -eq '1') { 'fast_15ms' } elseif ($env:ZEROOS_QMP_SPEED1_KEYS -eq '1') { 'fast_12ms' } else { 'fast_10ms' }
$keyTimerPolicy = if (($pacing -eq 'fast_10ms' -or $pacing -eq 'fast_12ms' -or $pacing -eq 'fast_15ms') -and $env:ZEROOS_QMP_LEGACY_TIMER -ne '1') { 'high_resolution_preferred' } else { 'legacy_sleep' }
@("requested=$TestMode", "effective=$effectiveMode", "profiles=$($cases.Count)", "endurance=$($runEndurance.ToString().ToLowerInvariant())", "input_pacing=$pacing", "key_timer_policy=$keyTimerPolicy", "boot_poll_ms=$bootPollMs", 'accelerator=tcg', 'full_matrix_required_for_release=true', 'normal_and_diagnostic_same_efi=true') | Set-Content 'logs/test-mode.txt'
"qualification_shard=$QualificationShard" | Add-Content 'logs/test-mode.txt'
Write-Host "ZEROOS TEST MODE: $effectiveMode shard=$QualificationShard ($($cases.Count) matrix VM); only complete FULL evidence is a release acceptance run."
# Preserve the qualified emulator environment and snapshot baseline. No silent fallback.
$pin = Get-Content -LiteralPath 'tests/p03-baseline.json' -Raw | ConvertFrom-Json
$environmentHashes = @{}
foreach ($item in @(@{Key='qemu_sha256';Path=$pair.Qemu},@{Key='firmware_code_sha256';Path=$pair.Code},@{Key='firmware_vars_sha256';Path=$pair.Vars})) {
    $hash = (Get-FileHash -LiteralPath $item.Path -Algorithm SHA256).Hash
    $environmentHashes[$item.Key] = $hash
    if ($effectiveMode -eq 'FULL' -and $hash -ne $pin.($item.Key)) { throw "Qualified P0.3 environment differs: $($item.Key)" }
}
$efiHash = (Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash
$environmentHashes['efi_sha256'] = $efiHash
$environmentHashes | ConvertTo-Json | Set-Content 'logs/boot-environment.json'
foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
    if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $pin.fixtures.$fixture) { throw "Protected fixture differs: $fixture" }
}
$displayHelp = & $pair.Qemu -display help
if ($LASTEXITCODE -ne 0 -or ($displayHelp -join "`n") -notmatch '(?m)^\s*sdl\s*$') { throw 'QEMU SDL backend unavailable; no fallback.' }
# Remove only the new gate's prior evidence, including when FAST skips it.
Remove-Item -LiteralPath 'logs/persistence-result.txt','logs/persistence-write.serial.log','logs/persistence-write.stderr.log','logs/persistence-write.stdout.log','logs/persistence-write.xstate.log','logs/persistence-read.serial.log','logs/persistence-read.stderr.log','logs/persistence-read.stdout.log','logs/persistence-read.xstate.log' -ErrorAction SilentlyContinue
Remove-Item -LiteralPath 'logs/recovery-result.txt','logs/recovery-cut.serial.log','logs/recovery-cut.stderr.log','logs/recovery-cut.stdout.log','logs/recovery-cut.xstate.log','logs/recovery-recover.serial.log','logs/recovery-recover.stderr.log','logs/recovery-recover.stdout.log','logs/recovery-recover.xstate.log' -ErrorAction SilentlyContinue
foreach ($cut in @(1,3,10)) {
    Remove-Item -LiteralPath "logs/recovery-$cut-result.txt" -ErrorAction SilentlyContinue
    foreach ($phase in @('cut','recover')) {
        foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')) {
            Remove-Item -LiteralPath "logs/recovery-$cut-$phase.$suffix" -ErrorAction SilentlyContinue
        }
    }
}
Remove-Item -LiteralPath 'logs/recovery-repeat-result.txt','logs/recovery-reject-result.txt' -ErrorAction SilentlyContinue
foreach ($phase in @('cut','reject')) {
    foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')) {
        Remove-Item -LiteralPath "logs/recovery-reject-$phase.$suffix" -ErrorAction SilentlyContinue
    }
}
foreach ($phase in @('cut','recut','recover')) {
    foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')) {
        Remove-Item -LiteralPath "logs/recovery-repeat-$phase.$suffix" -ErrorAction SilentlyContinue
    }
}
$smokeTimer = [Diagnostics.Stopwatch]::StartNew()
# Independent private disks, recovery lanes of 10 and 11 cases.
# Keep the original serial execution available for diagnosis.
$lane1={
    param($pair,$pin,$efiHash,$Timeout)
    foreach ($cut in @(1,3,5,10)) { Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout $cut }
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -RepeatCut
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -RejectCorruption
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent -RejectCorruption
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 0 -WorkspaceJournal
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 1 -WorkspaceJournal
}
$lane2={
    param($pair,$pin,$efiHash,$Timeout)
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 0 -BinaryIntent
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 11 -BinaryIntent
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent -RejectCorruption -IntentCorruption header
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -BinaryIntent -RejectCorruption -IntentCorruption data
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 0 -SectorJournal
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -SectorJournal
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 11 -SectorJournal
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 5 -SectorJournal -RejectCorruption
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 3 -WorkspaceJournal
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 1 -WorkspaceJournal -RejectCorruption
    Invoke-ZeroRecoveryTest $pair $pin $efiHash $Timeout 1 -WorkspaceJournal -WorkspaceUser
}

$recoveryCases1=@('recovery-1','recovery-3','recovery','recovery-10','recovery-repeat','recovery-reject','recovery-binary','recovery-binary-reject','recovery-workspace-old','recovery-workspace')
$recoveryCases2=@('recovery-binary-old','recovery-binary-new','recovery-binary-header','recovery-binary-data','recovery-sector-old','recovery-sector','recovery-sector-new','recovery-sector-reject','recovery-workspace-new','recovery-workspace-reject','recovery-workspace-user')
if ($QualificationShard -in @('Recovery1','Recovery2')){
    # One VM at a time on an isolated runner. Never count this as a full matrix.
    $lane=if ($QualificationShard -eq 'Recovery1'){$lane1}else{$lane2}
    $names=if ($QualificationShard -eq 'Recovery1'){$recoveryCases1}else{$recoveryCases2}
    foreach($case in $names){
        Remove-Item -LiteralPath "logs/$case-result.txt" -ErrorAction SilentlyContinue
        foreach($phase in @('cut','recover','recut','reject','read')){foreach($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')){Remove-Item -LiteralPath "logs/$case-$phase.$suffix" -ErrorAction SilentlyContinue}}
    }
    'recovery_lanes=1' | Add-Content 'logs/test-mode.txt'
    & $lane $pair $pin $efiHash $Timeout
    foreach($case in $names){
        if ((Get-Content -LiteralPath "logs/$case-result.txt") -notcontains 'final_status=PASS'){throw "Recovery shard $case not PASS"}
    }
    if ($QualificationShard -eq 'Recovery1'){Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout; 'desktop_document=PASS' | Add-Content 'logs/test-mode.txt'; Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout old; 'desktop_document_cut_old=PASS' | Add-Content 'logs/test-mode.txt'; Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-old; 'desktop_files_cut_old=PASS' | Add-Content 'logs/test-mode.txt'; foreach($homeCase in @('home','home-doc','home-files','home-reject')){Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout $homeCase}; 'desktop_home=PASS' | Add-Content 'logs/test-mode.txt'}
    else {Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout new; 'desktop_document_cut_new=PASS' | Add-Content 'logs/test-mode.txt'; Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files; 'desktop_files=PASS' | Add-Content 'logs/test-mode.txt'; Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-new; 'desktop_files_cut_new=PASS' | Add-Content 'logs/test-mode.txt'}
    'recovery=PASS' | Add-Content 'logs/test-mode.txt'
    ("recovery_wall={0:F2}s" -f $smokeTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
    'shard_status=PASS' | Add-Content 'logs/test-mode.txt'
    return
}
function Test-PackageLifecycle([string]$Data) {
    $required=@('ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8','ZEROOS_P4_PACKAGE_REJECTED','ZEROOS_P4_PACKAGE_ADMITTED ROLE=SERVICE','ZEROOS_P4_SERVICE_READY','ZEROOS_P4_PACKAGE_ADMITTED ROLE=SHELL','ZEROOS_P4_PACKAGE_ADMITTED ROLE=CAT','ZEROOS_P4_DISK_FILE_CONTENT','ZEROOS_P4_SERVICE_RETURN STATE=EXITED STATUS=0','SERVICE: STOPPED')
    $last=-1
    foreach($marker in $required){
        $hits=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){return $false}
        $last=$hits[0].Index
    }
    foreach($row in @(@{marker='ZEROOS_P4_SERVICE_WAITING';count=2},@{marker='ZEROOS_P4_SERVICE_PONG';count=2},@{marker='ZEROOS_P4_FOREGROUND_RETURN STATE=EXITED STATUS=0';count=3},@{marker='ZEROOS_P4_FOREGROUND_READY';count=3})){
        if ([regex]::Matches($Data,('(?m)^'+[regex]::Escape($row.marker)+'\r?$')).Count -ne $row.count){return $false}
    }
    return ($Data.Contains("echo disk`r`ndisk") -and $Data -notmatch 'PACKAGE: (BUSY|INVALID OR FULL|CORRUPTION CHECK UNAVAILABLE)')
}
function Test-PersistentNvme([string]$Data,[bool]$Normal) {
    $expected=if ($Normal) {@(0,1,1,1,1)} else {@(0,1,1,1,1,0,1,0)}
    $requests=if ($Normal) {@(89,73,73,92,109)} else {@(73,73,92,109,69,71,111,71)}
    $rows=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_NVME_READ_QUEUE REUSED=([01]) START_CID=([0-9]+) END_CID=([0-9]+) CMDS=([0-9]+) HEAD=([0-9]+) PHASE=([01])\r?$'))
    $quiet=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_NVME_READ_QUIESCENT\r?$'))
    $cache=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_VFS_CACHE REQUESTS=([0-9]+) HITS=([0-9]+) DMA=([0-9]+)\r?$'))
    $dma=@([regex]::Matches($Data,'(?m)^STORAGE LIVE DMA COMMANDS: ([0-9]+)\r?$'))
    if ($rows.Count -ne $expected.Count -or $quiet.Count -ne $rows.Count -or $cache.Count -ne $rows.Count -or
        $dma.Count -ne $(if ($Normal) {5} else {14})) {return $false}
    $cid=0;$totalHits=0;$matched=@()
    for ($i=0;$i -lt $rows.Count;$i++) {
        $r=$rows[$i]
        $reuse=[int]$r.Groups[1].Value
        if ($reuse -ne $expected[$i]) {return $false}
        if ($reuse -eq 0) {$cid=0}
        $start=[int]$r.Groups[2].Value; $end=[int]$r.Groups[3].Value
        $n=[int]$r.Groups[4].Value
        $c=$cache[$i];$h=[int]$c.Groups[2].Value
        $sessionDma=@($dma|Where-Object {$_.Index -gt $c.Index -and $_.Index -lt $r.Index})
        if ([int]$c.Groups[1].Value -ne $requests[$i] -or [int]$c.Groups[3].Value -ne $n -or
            $h+$n -ne $requests[$i] -or $c.Index -ge $r.Index -or ($i -gt 0 -and $c.Index -le $quiet[$i-1].Index) -or
            $sessionDma.Count -ne 1 -or [int]$sessionDma[0].Groups[1].Value -ne $n) {return $false}
        $matched+=$sessionDma[0].Index
        $totalHits+=$h
        if ($start -ne $cid -or $end -ne (($start+$n)%65536) -or
            [int]$r.Groups[5].Value -ne ($end%4) -or [int]$r.Groups[6].Value -ne (1-[int]([Math]::Floor($end/4)%2)) -or
            $quiet[$i].Index -le $r.Index -or ($i -gt 0 -and $quiet[$i-1].Index -ge $r.Index)) {return $false}
        $cid=$end
    }
    foreach ($d in $dma) {if ($d.Index -notin $matched -and [int]$d.Groups[1].Value -eq 0) {return $false}}
    return ($totalHits -gt 0)
}
function Test-RuntimeSmp([string]$Data, [int]$Cpus, [string]$ExpectedXstateMode) {
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P2_KEYBOARD_IRQ_READY\r?$').Count -ne 1 -or
        [regex]::Matches($Data,'(?m)^ZEROOS_P2_KEYBOARD_IRQ_LIVE_OK\r?$').Count -ne 1 -or
        $Data -match 'ZEROOS_P2_KEYBOARD_IRQ_OVERFLOW|ZEROOS_P2_MOUSE_IRQ_OVERFLOW') {return $false}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P2_MOUSE_IRQ_READY\r?$').Count -ne 1) {return $false}
    # FAST only exercises keyboard. FULL requires exact standalone live and
    # CPL3 markers for both devices, not merely a QMP substring match.
    if ($effectiveMode -eq 'FULL') {
        foreach ($marker in @('ZEROOS_P2_KEYBOARD_IRQ_USER_OK','ZEROOS_P2_MOUSE_IRQ_LIVE_OK','ZEROOS_P2_MOUSE_IRQ_USER_OK')) {
            if ([regex]::Matches($Data,('(?m)^'+$marker+'\r?$')).Count -ne 1) {
                Write-Host "IRQ qualification missing or duplicate: $marker"
                return $false
            }
        }
    }
    foreach ($marker in @('ZEROOS_P2_INPUT_QUEUE_SELF_TEST_OK','ZEROOS_P2_INPUT_KEY_OK','ZEROOS_P2_INPUT_IRQ_WAKE_OK')) {
        if ([regex]::Matches($Data,('(?m)^'+$marker+'\r?$')).Count -ne 1) {return $false}
    }
    if ($effectiveMode -eq 'FULL' -and [regex]::Matches($Data,'(?m)^ZEROOS_P2_INPUT_MOUSE_OK\r?$').Count -ne 1) {return $false}
    if ($effectiveMode -eq 'FULL') {
        if ($Cpus -eq 1) {
            if ([regex]::Matches($Data,'(?m)^ZEROOS_P2_AP_ELF_UNAVAILABLE\r?$').Count -ne 1 -or $Data -match '(?m)^ZEROOS_P2_AP_ELF APIC=') {return $false}
        } else {
            $workers=if ($Cpus -eq 4) {4} else {2}
            $sleepPid=1012+$workers
            $allApRows=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_AP_ELF APIC=([0-9]+) PID=(101[23456]) MODE=([12])\r?$'))
            $apRows=@($allApRows | Where-Object {[int]$_.Groups[2].Value -ne $sleepPid})
            $sleepRows=@($allApRows | Where-Object {[int]$_.Groups[2].Value -eq $sleepPid})
            if ($sleepRows.Count -ne 1 -or [int]$sleepRows[0].Groups[1].Value -eq 0 -or
                ($ExpectedXstateMode -and $sleepRows[0].Groups[3].Value -cne $ExpectedXstateMode)) {return $false}
            $sleepMarkers=@("TASK BLOCK: $sleepPid","TASK WAKE: $sleepPid","TASK AP PREEMPT: $sleepPid","TASK AP RECLAIM_OK PID=$sleepPid")
            $previous=-1
            foreach ($m in $sleepMarkers) {
                $hits=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($m)+'\r?$')))
                if ($hits.Count -ne 1 -or $hits[0].Index -le $previous) {return $false}
                $previous=$hits[0].Index
            }
            if ($apRows.Count -ne $workers) {return $false}
            $ids=@($apRows | ForEach-Object {[int]$_.Groups[1].Value} | Sort-Object -Unique)
            if ($ids.Count -ne ($Cpus-1) -or $ids -contains 0) {return $false}
            if (@($apRows | Where-Object {$ExpectedXstateMode -and $_.Groups[3].Value -cne $ExpectedXstateMode}).Count -ne 0) {return $false}
            if ([regex]::Matches($Data,'(?m)^ZEROOS_P2_AP_PARALLEL_OK\r?$').Count -ne $(if ($Cpus -eq 4) {1} else {0})) {return $false}
            foreach ($pidValue in 1012..(1011+$workers)) {
                if (@($apRows | Where-Object {[int]$_.Groups[2].Value -eq $pidValue}).Count -ne 1) {return $false}
                foreach ($m in @("TASK AP PREEMPT: $pidValue","TASK AP RECLAIM_OK PID=$pidValue")) {
                    if ([regex]::Matches($Data,('(?m)^'+[regex]::Escape($m)+'\r?$')).Count -ne 1) {return $false}
                }
            }
            $moves=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_AP_REBALANCE PID=(101[25]) FROM=([0-9]+) TO=([0-9]+) ROOT=([1-9][0-9]*) OLD=([1-9][0-9]*) NEW=([1-9][0-9]*) MODE=([12])\r?$'))
            if ($Cpus -eq 4) {
                if ($moves.Count -ne 1) {return $false}
                $move=$moves[0]
                $from=@($apRows | Where-Object {$_.Groups[2].Value -ceq $move.Groups[1].Value})
                $vacated=@($apRows | Where-Object {$_.Groups[2].Value -ceq '1013'})
                if ($from.Count -ne 1 -or $vacated.Count -ne 1 -or
                    $from[0].Groups[1].Value -cne $move.Groups[2].Value -or
                    $vacated[0].Groups[1].Value -cne $move.Groups[3].Value -or
                    $move.Groups[2].Value -ceq $move.Groups[3].Value -or
                    [uint64]$move.Groups[5].Value -ge [uint64]$move.Groups[6].Value -or
                    $move.Groups[7].Value -cne $from[0].Groups[3].Value -or
                    $Data.IndexOf('TASK 1013 CANCELLED') -lt 0 -or
                    $Data.IndexOf('TASK 1013 CANCELLED') -ge $move.Index) {return $false}
            } elseif ($Data -match '(?m)^ZEROOS_P2_AP_REBALANCE ') {return $false}
            $targetPid=$sleepPid+1; $waitPid=$sleepPid+2; $faultPid=$sleepPid+3
            $waitRows=@([regex]::Matches($Data,("(?m)^ZEROOS_P2_AP_WAIT PID=$waitPid TARGET=$targetPid APIC=([1-9][0-9]*)\r?$")))
            $faultRows=@([regex]::Matches($Data,("(?m)^ZEROOS_P2_AP_FAULT PID=$faultPid APIC=([1-9][0-9]*) VECTOR=6 RIP=70368744177664 MODE=([12])\r?$")))
            if ($waitRows.Count -ne 1 -or $faultRows.Count -ne 1 -or
                ($ExpectedXstateMode -and $faultRows[0].Groups[2].Value -cne $ExpectedXstateMode) -or
                ($Cpus -eq 4 -and $waitRows[0].Groups[1].Value -ceq $faultRows[0].Groups[1].Value) -or
                ($Cpus -eq 2 -and $waitRows[0].Groups[1].Value -cne $faultRows[0].Groups[1].Value)) {return $false}
            $sequence=@("TASK ELF PREEMPT: $targetPid","TASK BLOCK: $waitPid",$waitRows[0].Value.TrimEnd([char]13),"TASK AP FAULT: $faultPid VECTOR: 6",$faultRows[0].Value.TrimEnd([char]13),"TASK $waitPid BLOCKED","TASK $targetPid CANCELLED","TASK WAKE: $waitPid","TASK AP EXIT: $waitPid STATUS: 77")
            $previous=-1
            foreach ($m in $sequence) {
                $hits=@([regex]::Matches($Data,('(?m)^(?:zero> )?'+[regex]::Escape($m)+'\r?$')))
                if ($hits.Count -ne 1 -or $hits[0].Index -le $previous) {return $false}
                $previous=$hits[0].Index
            }
            foreach ($id in @($waitPid,$faultPid)) {
                $hits=@([regex]::Matches($Data,("(?m)^TASK AP RECLAIM_OK PID=$id\r?$")))
                if ($hits.Count -ne 1 -or $hits[0].Index -le $previous) {return $false}
            }
            $tail=$Data.Substring($previous)
            if ($tail -notmatch '(?s)TASK REAPED: 3\r?\n.*TASK TABLE EMPTY') {return $false}
            foreach ($m in @('TASK AP EXIT: 1011 STATUS: 1','TASK AP RECLAIM_OK PID=1011')) {
                if ([regex]::Matches($Data,('(?m)^'+[regex]::Escape($m)+'\r?$')).Count -ne 1) {return $false}
            }
        }
    }
    if ($effectiveMode -eq 'FULL') {
        $first=switch ($Cpus) {1 {1011}; 2 {1018}; 4 {1020}; default {return $false}}
        $count=[Math]::Max(2,$Cpus)
        $bspRows=@([regex]::Matches($Data,'(?m)^SMP BSP APIC ID: ([0-9]+)\r?$'))
        if ($bspRows.Count -ne 1) {return $false}
        $bsp=[int]$bspRows[0].Groups[1].Value
        $ids=@()
        $lastProgress=-1
        foreach ($id in $first..($first+$count-1)) {
            $admit=@([regex]::Matches($Data,("(?m)^ZEROOS_P2_EXEC_ADMIT PID=$id APIC=([0-9]+) MODE=([12])\r?$")))
            if ($admit.Count -ne 1 -or ($ExpectedXstateMode -and $admit[0].Groups[2].Value -cne $ExpectedXstateMode)) {return $false}
            $apic=[int]$admit[0].Groups[1].Value
            if (($id -eq $first -or $Cpus -eq 1) -and $apic -ne $bsp) {return $false}
            $ids+=$apic
            $progress=if ($apic -eq $bsp) {"TASK ELF PREEMPT: $id"} else {"TASK AP PREEMPT: $id"}
            $rows=@([regex]::Matches($Data,('(?m)^(?:zero> )?'+[regex]::Escape($progress)+'\r?$')))
            if ($rows.Count -ne 1 -or $rows[0].Index -le $admit[0].Index) {return $false}
            $lastProgress=[Math]::Max($lastProgress,$rows[0].Index)
            if ($apic -ne $bsp) {
                $m="ZEROOS_P2_AP_ELF APIC=$apic PID=$id MODE="+$admit[0].Groups[2].Value
                if ([regex]::Matches($Data,('(?m)^'+[regex]::Escape($m)+'\r?$')).Count -ne 1 -or
                    [regex]::Matches($Data,("(?m)^TASK AP RECLAIM_OK PID=$id\r?$")).Count -ne 1) {return $false}
            }
        }
        if (@($ids | Sort-Object -Unique).Count -ne $Cpus) {return $false}
        $beg=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_BEGIN CID=([0-9]+)\r?$'))
        $done=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_DONE COUNT=32 CID=([0-9]+) FNV32=86269381\r?$'))
        $startEnd=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_WORKERS_(START|END)\r?$'))
        $workers=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_WORKER PHASE=(START|END) PID=([0-9]+) SLICES=([0-9]+) DATA=([0-9]+)\r?$'))
        if ($beg.Count -ne 1 -or $done.Count -ne 1 -or $startEnd.Count -ne 2 -or $workers.Count -ne 2*$count -or
            $startEnd[0].Groups[1].Value -cne 'START' -or $startEnd[1].Groups[1].Value -cne 'END' -or
            $beg[0].Index -le $lastProgress -or $startEnd[0].Index -le $beg[0].Index -or
            $done[0].Index -le $startEnd[0].Index -or $startEnd[1].Index -le $done[0].Index -or
            [int]$done[0].Groups[1].Value -ne (([int]$beg[0].Groups[1].Value+32)%65536)) {return $false}
        $boundsOk=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_BOUNDS_OK\r?$'))
        $listBegin=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_LIST_BEGIN CID=([0-9]+)\r?$'))
        $listDone=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_ASYNC_LIST_DONE COUNT=3 CID=([0-9]+) FNV32=566966469\r?$'))
        if ($boundsOk.Count -ne 1 -or $listBegin.Count -ne 1 -or $listDone.Count -ne 1 -or
            $boundsOk[0].Index -le $lastProgress -or $boundsOk[0].Index -ge $beg[0].Index -or
            $listBegin[0].Index -le $startEnd[1].Index -or $listDone[0].Index -le $listBegin[0].Index -or
            [int]$listBegin[0].Groups[1].Value -ne [int]$done[0].Groups[1].Value -or
            [int]$listDone[0].Groups[1].Value -ne (([int]$listBegin[0].Groups[1].Value+3)%65536)) {return $false}
        foreach ($id in $first..($first+$count-1)) {
            $before=@($workers|Where-Object {$_.Groups[1].Value -ceq 'START' -and [int]$_.Groups[2].Value -eq $id})
            $after=@($workers|Where-Object {$_.Groups[1].Value -ceq 'END' -and [int]$_.Groups[2].Value -eq $id})
            if ($before.Count -ne 1 -or $after.Count -ne 1 -or
                $before[0].Index -le $beg[0].Index -or $before[0].Index -ge $startEnd[0].Index -or
                $after[0].Index -le $done[0].Index -or $after[0].Index -ge $startEnd[1].Index -or
                [uint64]$after[0].Groups[3].Value -le [uint64]$before[0].Groups[3].Value -or
                [uint64]$after[0].Groups[4].Value -le [uint64]$before[0].Groups[4].Value) {return $false}
        }
        $tail=$Data.Substring($lastProgress)
        foreach ($id in $first..($first+$count-1)) {
            if ([regex]::Matches($tail,("(?m)^(?:zero> )?TASK $id CANCELLED\r?$")).Count -ne 1) {return $false}
        }
        if ($tail -notmatch ("(?s)TASK REAPED: $count\r?\n.*TASK TABLE EMPTY")) {return $false}
        $ioRuns=if ($Cpus -eq 1) {1} else {2}
        if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_IO_SPAWN PID=[0-9]+\r?$').Count -ne $ioRuns -or
            [regex]::Matches($Data,'(?m)^ZEROOS_P3_IO_AP_BLOCK PID=').Count -ne ($ioRuns-1) -or
            [regex]::Matches($Data,'(?m)^ZEROOS_P3_IO_AP_EXIT PID=').Count -ne ($ioRuns-1) -or
            [regex]::Matches($Data,'(?m)^ZEROOS_P3_IO_AP_UNAVAILABLE\r?$').Count -ne (2-$ioRuns)) {return $false}
        for ($run=0;$run -lt $ioRuns;$run++) {
            $peer=$first+$count+2*$run; $waiter=$peer+1
            $prefix=if ($run -eq 0) {'ELF'} else {'AP'}
            $ioSpawn=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_SPAWN PID=$waiter\r?$"))
            $ioBlock=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_BLOCK PID=$waiter TOKEN=([1-9][0-9]*) SLICES=([0-9]+)\r?$"))
            $ioSubmit=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_SUBMIT PID=$waiter TOKEN=([1-9][0-9]*) CID=([0-9]+)\r?$"))
            $ioDone=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_COMPLETE PID=$waiter TOKEN=([1-9][0-9]*) CID=([0-9]+) FNV32=86269381\r?$"))
            $ioWake=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_WAKE PID=$waiter TOKEN=([1-9][0-9]*) RESULT=86269381 SLICES=([0-9]+)\r?$"))
            $ioExit=@([regex]::Matches($Data,"(?m)^TASK $prefix EXIT: $waiter STATUS: 86269381\r?$"))
            $peerStart=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_PEER PHASE=START TOKEN=([1-9][0-9]*) PID=$peer SLICES=([0-9]+) DATA=([0-9]+)\r?$"))
            $peerEnd=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_PEER PHASE=END TOKEN=([1-9][0-9]*) PID=$peer SLICES=([0-9]+) DATA=([0-9]+)\r?$"))
            if ($ioSpawn.Count -ne 1 -or $ioBlock.Count -ne 1 -or $ioSubmit.Count -ne 1 -or
                $peerStart.Count -ne 1 -or $ioDone.Count -ne 1 -or $peerEnd.Count -ne 1 -or $ioWake.Count -ne 1 -or $ioExit.Count -ne 1) {return $false}
            $last=-1
            foreach ($row in @($ioSpawn[0],$ioBlock[0],$ioSubmit[0],$peerStart[0],$ioDone[0],$peerEnd[0],$ioWake[0],$ioExit[0])) {
                if ($row.Index -le $last) {return $false}
                $last=$row.Index
            }
            $token=$ioBlock[0].Groups[1].Value
            foreach ($row in @($ioSubmit[0],$peerStart[0],$ioDone[0],$peerEnd[0],$ioWake[0])) {
                if ($row.Groups[1].Value -cne $token) {return $false}
            }
            if ($ioBlock[0].Groups[2].Value -cne $ioWake[0].Groups[2].Value -or
                [int]$ioDone[0].Groups[2].Value -ne (([int]$ioSubmit[0].Groups[2].Value+32)%65536) -or
                [uint64]$peerEnd[0].Groups[2].Value -le [uint64]$peerStart[0].Groups[2].Value -or
                [uint64]$peerEnd[0].Groups[3].Value -le [uint64]$peerStart[0].Groups[3].Value -or
                $Data -match 'ZEROOS_P3_IO_DISCARDED') {return $false}
            $ioTail=$Data.Substring($ioExit[0].Index)
            if ($ioTail -notmatch ("(?s)TASK $peer CANCELLED\r?\n.*TASK REAPED: 2\r?\n.*TASK TABLE EMPTY")) {return $false}
            if ($run -eq 1) {
                $apBlock=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_AP_BLOCK PID=$waiter TOKEN=([1-9][0-9]*) APIC=([0-9]+) MODE=([12])\r?$"))
                $apExit=@([regex]::Matches($Data,"(?m)^ZEROOS_P3_IO_AP_EXIT PID=$waiter APIC=([0-9]+) MODE=([12])\r?$"))
                $reclaim=@([regex]::Matches($Data,"(?m)^TASK AP RECLAIM_OK PID=$waiter\r?$"))
                if ($apBlock.Count -ne 1 -or $apExit.Count -ne 1 -or $reclaim.Count -ne 1 -or
                    $apBlock[0].Index -le $ioBlock[0].Index -or $apBlock[0].Index -ge $ioSubmit[0].Index -or
                    $apExit[0].Index -le $ioExit[0].Index -or $reclaim[0].Index -le $apExit[0].Index -or
                    $apBlock[0].Groups[1].Value -cne $token -or
                    [int]$apBlock[0].Groups[2].Value -eq $bsp -or [int]$apBlock[0].Groups[2].Value -notin $ids -or
                    $apBlock[0].Groups[2].Value -cne $apExit[0].Groups[1].Value -or
                    $apBlock[0].Groups[3].Value -cne $apExit[0].Groups[2].Value -or
                    ($ExpectedXstateMode -and $apBlock[0].Groups[3].Value -cne $ExpectedXstateMode)) {return $false}
            }
        }
        $old=$first+$count+2*$ioRuns; $new=$old+1
        $patterns=@(
            "ZEROOS_P3_IO_CANCEL_BEGIN PID=$old FREE=([1-9][0-9]*)",
            "ZEROOS_P3_IO_BLOCK PID=$old TOKEN=([1-9][0-9]*) SLICES=0",
            "ZEROOS_P3_IO_SUBMIT PID=$old TOKEN=([1-9][0-9]*) CID=([0-9]+)",
            "ZEROOS_P3_IO_CANCEL_REAP PID=$old TOKEN=([1-9][0-9]*) CID=([0-9]+) FREE=([1-9][0-9]*) NEXT=$new",
            "ZEROOS_P3_IO_BLOCK PID=$new TOKEN=([1-9][0-9]*) SLICES=0",
            "ZEROOS_P3_IO_COMPLETE PID=$old TOKEN=([1-9][0-9]*) CID=([0-9]+) FNV32=86269381",
            "ZEROOS_P3_IO_STALE_REJECT PID=$old TOKEN=([1-9][0-9]*) NEXT=$new NEXT_TOKEN=([1-9][0-9]*)",
            "ZEROOS_P3_IO_SUBMIT PID=$new TOKEN=([1-9][0-9]*) CID=([0-9]+)",
            "ZEROOS_P3_IO_COMPLETE PID=$new TOKEN=([1-9][0-9]*) CID=([0-9]+) FNV32=86269381",
            "ZEROOS_P3_IO_WAKE PID=$new TOKEN=([1-9][0-9]*) RESULT=86269381 SLICES=0",
            "TASK ELF EXIT: $new STATUS: 86269381",
            'ZEROOS_P3_IO_CANCEL_CLEAN FREE=([1-9][0-9]*)'
        )
        $cancelRows=@();$last=-1
        foreach ($pattern in $patterns) {
            $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
            if ($hits.Count -ne 1 -or $hits[0].Index -le $last) {return $false}
            $cancelRows+=$hits[0];$last=$hits[0].Index
        }
        $oldToken=$cancelRows[1].Groups[1].Value;$newToken=$cancelRows[4].Groups[1].Value
        if ($oldToken -ceq $newToken -or $cancelRows[6].Groups[2].Value -cne $newToken -or
            $cancelRows[0].Groups[1].Value -cne $cancelRows[3].Groups[3].Value -or
            $cancelRows[0].Groups[1].Value -cne $cancelRows[11].Groups[1].Value -or
            $cancelRows[2].Groups[2].Value -cne $cancelRows[3].Groups[2].Value -or
            [int]$cancelRows[5].Groups[2].Value -ne (([int]$cancelRows[2].Groups[2].Value+32)%65536) -or
            $cancelRows[5].Groups[2].Value -cne $cancelRows[7].Groups[2].Value -or
            [int]$cancelRows[8].Groups[2].Value -ne (([int]$cancelRows[7].Groups[2].Value+32)%65536) -or
            $Data -match ("(?m)^ZEROOS_P3_IO_WAKE PID=$old ") -or
            $Data -match ("(?m)^TASK (ELF|AP) EXIT: $old ") -or
            $Data.Substring($cancelRows[10].Index,$cancelRows[11].Index-$cancelRows[10].Index) -notmatch '(?s)TASK REAPED: 1\r?\n.*TASK TABLE EMPTY') {return $false}
        foreach ($i in @(2,3,5,6)) {if ($cancelRows[$i].Groups[1].Value -cne $oldToken) {return $false}}
        foreach ($i in @(7,8,9)) {if ($cancelRows[$i].Groups[1].Value -cne $newToken) {return $false}}
        $bad=$new+1; $good=$bad+1
        $patterns=@(
            "ZEROOS_P3_IO_ERROR_BEGIN PID=$bad FREE=([1-9][0-9]*)",
            "ZEROOS_P3_IO_BLOCK PID=$bad TOKEN=([1-9][0-9]*) SLICES=0",
            "ZEROOS_P3_IO_SUBMIT PID=$bad TOKEN=([1-9][0-9]*) CID=([0-9]+)",
            'ZEROOS_P3_IO_ERROR_CQ SC=128 CID=([0-9]+)',
            "ZEROOS_P3_IO_ERROR PID=$bad TOKEN=([1-9][0-9]*) CID=([0-9]+)",
            "ZEROOS_P3_IO_WAKE PID=$bad TOKEN=([1-9][0-9]*) RESULT=18446744073709551611 SLICES=0",
            "TASK ELF EXIT: $bad STATUS: 18446744073709551611",
            "ZEROOS_P3_IO_ERROR_RESET PID=$good",
            "ZEROOS_P3_IO_BLOCK PID=$good TOKEN=([1-9][0-9]*) SLICES=(0|[1-9][0-9]{0,19})",
            "ZEROOS_P3_IO_SUBMIT PID=$good TOKEN=([1-9][0-9]*) CID=0",
            "ZEROOS_P3_IO_COMPLETE PID=$good TOKEN=([1-9][0-9]*) CID=32 FNV32=86269381",
            "ZEROOS_P3_IO_WAKE PID=$good TOKEN=([1-9][0-9]*) RESULT=86269381 SLICES=(0|[1-9][0-9]{0,19})",
            "TASK ELF EXIT: $good STATUS: 86269381",
            'ZEROOS_P3_IO_ERROR_CLEAN FREE=([1-9][0-9]*)'
        )
        $errRows=@();$last=$cancelRows[11].Index
        foreach ($pattern in $patterns) {
            $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
            if ($hits.Count -ne 1 -or $hits[0].Index -le $last) {Write-Host "I/O recovery evidence missing, duplicate or out of order: $pattern (count=$($hits.Count))";return $false}
            $errRows+=$hits[0];$last=$hits[0].Index
        }
        $errToken=$errRows[1].Groups[1].Value;$goodToken=$errRows[8].Groups[1].Value
        [uint64]$resetSlices=0
        if (-not [uint64]::TryParse($errRows[8].Groups[2].Value,[ref]$resetSlices) -or
            $errRows[8].Groups[2].Value -cne $errRows[11].Groups[2].Value -or
            $errToken -ceq $goodToken -or $errRows[0].Groups[1].Value -cne $errRows[13].Groups[1].Value -or
            $errRows[2].Groups[2].Value -cne $cancelRows[8].Groups[2].Value -or
            [int]$errRows[3].Groups[1].Value -ne (([int]$errRows[2].Groups[2].Value+1)%65536) -or
            $errRows[3].Groups[1].Value -cne $errRows[4].Groups[2].Value -or
            $Data -match ("(?m)^ZEROOS_P3_IO_COMPLETE PID=$bad ")) {return $false}
        foreach ($i in @(2,4,5)) {if ($errRows[$i].Groups[1].Value -cne $errToken) {return $false}}
        foreach ($i in @(9,10,11)) {if ($errRows[$i].Groups[1].Value -cne $goodToken) {return $false}}
        foreach ($pair in @(@(6,7),@(12,13))) {
            if ($Data.Substring($errRows[$pair[0]].Index,$errRows[$pair[1]].Index-$errRows[$pair[0]].Index) -notmatch '(?s)TASK REAPED: 1\r?\n.*TASK TABLE EMPTY') {return $false}
        }

        # P4 adds storage operations after the complete P3 and boot-shell
        # sequence. Keep the old exact P3 accounting; the independent package
        # trace gate validates every additional DMA and file return separately.
        $legacyData=$Data
        if ($Data -match '(?m)^BOOT_MODE_NORMAL\r?$') {
            $boundary=@([regex]::Matches($Data,'(?m)^(?:zero> )?pkg bad\r?$'))
            if ($boundary.Count -ne 1){Write-Host 'Missing/duplicate P4 trace boundary';return $false}
            $legacyData=$Data.Substring(0,$boundary[0].Index)
            $files=@([regex]::Matches($legacyData,'(?m)^ZEROOS_P6_FILES_LAUNCH PID=[1-9][0-9]*\r?$'))
            if ($files.Count -ne 1){Write-Host 'Missing/duplicate Files trace boundary';return $false}
            $legacyData=$legacyData.Substring(0,$files[0].Index)
        }
        $cacheBegin=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_CACHE_BEGIN CID=32\r?$'))
        $cacheRows=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_CACHE_READ INDEX=([0-9]+) LBA=([0-9]+) HIT=([01]) START=([0-9]+) END=([0-9]+)\r?$'))
        $cacheDma=@([regex]::Matches($legacyData,'(?m)^ZEROOS_P3_CACHE_DMA_CMDS: ([0-9]+)\r?$'))
        $cacheDrop=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_CACHE_INVALIDATE CID=36\r?$'))
        $cacheBound=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_CACHE_BOUNDS_OK\r?$'))
        $cacheEnd=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_CACHE_DONE CID=37\r?$'))
        if ($cacheBegin.Count -ne 1 -or $cacheRows.Count -ne 10 -or $cacheDma.Count -ne 101 -or
            $cacheDrop.Count -ne 1 -or $cacheBound.Count -ne 1 -or $cacheEnd.Count -ne 1 -or
            $cacheBegin[0].Index -le $errRows[13].Index -or $cacheDrop[0].Index -le $cacheRows[7].Index -or
            $cacheDrop[0].Index -ge $cacheRows[8].Index -or $cacheBound[0].Index -le $cacheRows[9].Index -or
            $cacheEnd[0].Index -le $cacheBound[0].Index) {return $false}
        $lbas=@(7,7,24,7,23,23,7,24,7,7);$hits=@(0,1,0,1,0,1,0,1,0,1)
        $cid=32;$last=$cacheBegin[0].Index;$dmaIndex=0
        for ($i=0;$i -lt 10;$i++) {
            $r=$cacheRows[$i];$next=($cid+1-$hits[$i])%65536
            if ($r.Index -le $last -or [int]$r.Groups[1].Value -ne $i -or [int]$r.Groups[2].Value -ne $lbas[$i] -or
                [int]$r.Groups[3].Value -ne $hits[$i] -or [int]$r.Groups[4].Value -ne $cid -or [int]$r.Groups[5].Value -ne $next) {return $false}
            if ($hits[$i] -eq 0) {
                $d=$cacheDma[$dmaIndex];$dmaIndex++
                if ($d.Index -le $last -or $d.Index -ge $r.Index -or $d.Groups[1].Value -cne '1') {return $false}
            }
            $last=$r.Index;$cid=$next
        }

        $cohBegin=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_BEGIN CID=37\r?$'))
        $warm=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_WARM FNV32=([0-9]+)\r?$'))
        $flush=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_FLUSH_OK\r?$'))
        $writes=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_DMA_CMDS: ([1-9][0-9]*)\r?$'))
        $stops=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_STOP_OK\r?$'))
        $reads=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_READ INDEX=([01]) CID=1 FNV32=([0-9]+)\r?$'))
        $restored=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_COHERENCE_RESTORED\r?$'))
        if ($cohBegin.Count -ne 1 -or $warm.Count -ne 1 -or $flush.Count -ne 2 -or $writes.Count -ne 2 -or
            $stops.Count -ne 2 -or $reads.Count -ne 2 -or $restored.Count -ne 1 -or
            $cohBegin[0].Index -le $cacheEnd[0].Index -or $cacheDma[5].Index -le $cohBegin[0].Index -or
            $cacheDma[5].Index -ge $warm[0].Index -or $restored[0].Index -le $reads[1].Index) {return $false}
        $original=$warm[0].Groups[1].Value
        if ($original -notin @('1299645893','127087045','1810274757')) {return $false}
        $changed=if ($original -ceq '127087045') {'1810274757'} else {'127087045'}
        $expectedHash=@($changed,$original);$last=$warm[0].Index
        for ($i=0;$i -lt 2;$i++) {
            $d=$cacheDma[6+$i]
            if ($flush[$i].Index -le $last -or $writes[$i].Index -le $flush[$i].Index -or
                [int]$writes[$i].Groups[1].Value -lt 7 -or $stops[$i].Index -le $writes[$i].Index -or
                $d.Index -le $stops[$i].Index -or $d.Groups[1].Value -cne '1' -or
                $reads[$i].Index -le $d.Index -or [int]$reads[$i].Groups[1].Value -ne $i -or
                $reads[$i].Groups[2].Value -cne $expectedHash[$i]) {return $false}
            $last=$reads[$i].Index
        }
        if ($cacheDma[5].Groups[1].Value -cne '1') {return $false}
        $last=$restored[0].Index
        foreach ($marker in @('ZEROOS_P3_QUIESCE_BUSY_OK','ZEROOS_P3_QUIESCE_DRAIN CID=2','ZEROOS_P3_QUIESCE_FLUSH CID=3','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_QUIESCE_BLOCKED_OK','ZEROOS_P3_QUIESCE_REOPEN CID=1')) {
            $r=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($r.Count -ne 1 -or $r[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_QUIESCE_REOPEN CID=1' -and ($cacheDma[8].Index -le $last -or $cacheDma[8].Index -ge $r[0].Index -or $cacheDma[8].Groups[1].Value -cne '1')) {return $false}
            $last=$r[0].Index
        }

        foreach ($marker in @('ZEROOS_P3_FILE_API_BEGIN','ZEROOS_P3_FILE_API_OPEN_OK SIZE=700 SLOTS=4','ZEROOS_P3_FILE_API_RANGE_OK OFFSET=500 BYTES=200','ZEROOS_P3_FILE_API_EOF_OK OFFSET=4294967296','ZEROOS_P3_FILE_API_CHAIN_OK','ZEROOS_P3_FILE_API_HANDLES_OK','ZEROOS_P3_FILE_API_DONE')) {
            $r=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($r.Count -ne 1 -or $r[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_FILE_API_DONE' -and ($cacheDma[9].Index -le $last -or $cacheDma[9].Index -ge $r[0].Index -or [int]$cacheDma[9].Groups[1].Value -le 0)) {return $false}
            $last=$r[0].Index
        }

        # Normal FULL has the exact pinned P4 package derivative; diagnostic
        # FULL still requires the original three-entry P3 disk.
        $fat32Directory=if ($Data -match '(?m)^BOOT_MODE_NORMAL\r?$') {'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8'} else {'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3'}
        $otherDirectory=if ($fat32Directory.EndsWith('8')) {'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=3'} else {'ZEROOS_P3_FAT32_API_DIRECTORY_OK ENTRIES=8'}
        if ([regex]::Matches($Data,('(?m)^'+[regex]::Escape($otherDirectory)+'\r?$')).Count -ne 0){return $false}
        foreach ($marker in @('ZEROOS_P3_FAT32_API_BEGIN',$fat32Directory,'ZEROOS_P3_FAT32_API_RANGE_OK OFFSET=500 BYTES=256','ZEROOS_P3_FAT32_API_TAIL_OK OFFSET=756 BYTES=144','ZEROOS_P3_FAT32_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_FAT32_API_CHAIN_OK','ZEROOS_P3_FAT32_API_HANDLES_OK','ZEROOS_P3_FAT32_API_DONE')) {
            $r=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($r.Count -ne 1 -or $r[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_FAT32_API_DONE' -and ($cacheDma[10].Index -le $last -or $cacheDma[10].Index -ge $r[0].Index -or [int]$cacheDma[10].Groups[1].Value -le 0)) {return $false}
            $last=$r[0].Index
        }

        foreach ($marker in @('ZEROOS_P3_NTFS_API_BEGIN','ZEROOS_P3_NTFS_API_DIRECTORY_OK ENTRIES=2','ZEROOS_P3_NTFS_API_RESIDENT_OK OFFSET=6 BYTES=12','ZEROOS_P3_NTFS_API_RANGE_OK OFFSET=4080 BYTES=256','ZEROOS_P3_NTFS_API_TAIL_OK OFFSET=4900 BYTES=100','ZEROOS_P3_NTFS_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_NTFS_API_HANDLES_OK','ZEROOS_P3_NTFS_API_DONE')) {
            $r=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($r.Count -ne 1 -or $r[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_NTFS_API_DONE' -and ($cacheDma[11].Index -le $last -or $cacheDma[11].Index -ge $r[0].Index -or [int]$cacheDma[11].Groups[1].Value -le 0)) {return $false}
            $last=$r[0].Index
        }
        foreach ($marker in @('ZEROOS_P3_EXFAT_API_BEGIN','ZEROOS_P3_EXFAT_API_DIRECTORY_OK ENTRIES=5','ZEROOS_P3_EXFAT_API_FRAGMENTED_OK OFFSET=4080 BYTES=256','ZEROOS_P3_EXFAT_API_CONTIGUOUS_OK OFFSET=4080 BYTES=120','ZEROOS_P3_EXFAT_API_TAIL_OK OFFSET=4900 BYTES=100','ZEROOS_P3_EXFAT_API_EOF_OK OFFSET=18446744073709551615','ZEROOS_P3_EXFAT_API_CHAIN_OK','ZEROOS_P3_EXFAT_API_HANDLES_OK','ZEROOS_P3_EXFAT_API_DONE')) {
            $r=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($r.Count -ne 1 -or $r[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_EXFAT_API_DONE' -and ($cacheDma[12].Index -le $last -or $cacheDma[12].Index -ge $r[0].Index -or [int]$cacheDma[12].Groups[1].Value -le 0)) {return $false}
            $last=$r[0].Index
        }
        $ub=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_USER_FILE_BEGIN PID=([1-9][0-9]*) FREE=([1-9][0-9]*)\r?$'))
        $ur=@([regex]::Matches($legacyData,'(?m)^ZEROOS_P3_USER_FILE_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)\r?$'))
        $uc=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_USER_FILE_CLEAN PID=([1-9][0-9]*) FREE=([1-9][0-9]*)\r?$'))
        $expectedUser=@('700','200','0','18446744073709551614','18446744073709551611','18446744073709551602','18446744073709551602','18446744073709551594','18446744073709551578','18446744073709551594','900','144','18','12','256','5000','256','120','18446744073709551611','18446744073709551521','18446744073709551602','1','2','3','4','18446744073709551592','0','200','0','256','18446744073709551611','0','256','18446744073709551602','256','0','18446744073709551607','5','0','0','0','0','0','18446744073709551607','4294967313','6','0','17','0','0','256','0','18446744073709551607','18446744073709551614','18446744073709551594')
        if ($ub.Count -ne 1 -or $ur.Count -ne $expectedUser.Count -or $uc.Count -ne 1 -or $ub[0].Index -le $last -or
            $uc[0].Groups[1].Value -cne $ub[0].Groups[1].Value -or $uc[0].Groups[2].Value -cne $ub[0].Groups[2].Value) {return $false}
        $last=$ub[0].Index;$token=[uint64]0;$userDmaIndex=0
        for ($i=0;$i -lt $ur.Count;$i++) {
            $row=$ur[$i];$nextToken=[uint64]$row.Groups[2].Value
            if ($row.Index -le $last -or $row.Groups[1].Value -cne $ub[0].Groups[1].Value -or
                $nextToken -le $token -or $row.Groups[3].Value -cne $expectedUser[$i]) {return $false}
            if ($env:ZEROOS_USER_DMA_PREVIOUS_SCAN -eq '1') {
                $cmds=@($cacheDma|Where-Object {$_.Index -gt $last -and $_.Index -lt $row.Index})
            } else {
                while ($userDmaIndex -lt $cacheDma.Count -and $cacheDma[$userDmaIndex].Index -le $last) {$userDmaIndex++}
                $firstDma=$userDmaIndex
                while ($userDmaIndex -lt $cacheDma.Count -and $cacheDma[$userDmaIndex].Index -lt $row.Index) {$userDmaIndex++}
                $cmds=@(); if ($userDmaIndex -gt $firstDma) {$cmds=@($cacheDma[$firstDma..($userDmaIndex-1)])}
            }
            if ($i -lt 5 -or ($i -ge 10 -and $i -lt 19) -or $i -in @(21,22,23,24,27,29,30,32,34,37,44,45,47,50,53)) {if ($cmds.Count -ne 1 -or [int]$cmds[0].Groups[1].Value -le 0) {return $false}}
            elseif ($cmds.Count -ne 0) {return $false}
            $last=$row.Index;$token=$nextToken
        }
        $exit=@([regex]::Matches($Data,('(?m)^TASK ELF EXIT: '+$ub[0].Groups[1].Value+' STATUS: 77\r?$')))
        $reclaimed=@([regex]::Matches($Data,('(?m)^ZEROOS_P3_USER_FILE_REAP PID='+$ub[0].Groups[1].Value+' HANDLES=1\r?$')))
        if ($exit.Count -ne 1 -or $reclaimed.Count -ne 1 -or $exit[0].Index -le $last -or $reclaimed[0].Index -le $exit[0].Index -or $reclaimed[0].Index -ge $uc[0].Index -or @($cacheDma|Where-Object {$_.Index -gt $last -and $_.Index -lt $uc[0].Index}).Count -ne 0) {return $false}

        $pb=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_FILE_PAIR_BEGIN A=([1-9][0-9]*) B=([1-9][0-9]*) FREE=([1-9][0-9]*)\r?$'))
        $pc=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_FILE_PAIR_CLEAN A=([1-9][0-9]*) B=([1-9][0-9]*) FREE=([1-9][0-9]*)\r?$'))
        $pr=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_FILE_PAIR_RET PID=([1-9][0-9]*) TOKEN=([1-9][0-9]*) RESULT=([0-9]+)\r?$'))
        if ($pb.Count -ne 1 -or $pc.Count -ne 1 -or $pr.Count -ne 2*$expectedUser.Count -or
            $pb[0].Index -le $uc[0].Index -or $pc[0].Index -le $pb[0].Index) {return $false}
        $ids=@($pb[0].Groups[1].Value,$pb[0].Groups[2].Value)
        if ([uint64]$ids[0] -ne ([uint64]$ub[0].Groups[1].Value+1) -or [uint64]$ids[1] -ne ([uint64]$ids[0]+1) -or
            $pb[0].Groups[3].Value -cne $uc[0].Groups[2].Value) {return $false}
        foreach ($i in 1..3) {if ($pb[0].Groups[$i].Value -cne $pc[0].Groups[$i].Value) {return $false}}
        $counts=@{};$lastRows=@{}
        foreach ($id in $ids) {$counts[$id]=0}
        $last=$pb[0].Index;$userDmaIndex=0
        foreach ($row in $pr) {
            $id=$row.Groups[1].Value
            if (-not $counts.ContainsKey($id)) {return $false}
            $i=$counts[$id];$nextToken=[uint64]$row.Groups[2].Value
            if ($i -ge $expectedUser.Count -or $row.Index -le $last -or $row.Index -ge $pc[0].Index -or
                $nextToken -le $token -or $row.Groups[3].Value -cne $expectedUser[$i]) {return $false}
            if ($i -eq 35 -and ($counts[$ids[0]] -lt 25 -or $counts[$ids[1]] -lt 25)) {return $false}
            if ($env:ZEROOS_USER_DMA_PREVIOUS_SCAN -eq '1') {
                $cmds=@($cacheDma|Where-Object {$_.Index -gt $last -and $_.Index -lt $row.Index})
            } else {
                while ($userDmaIndex -lt $cacheDma.Count -and $cacheDma[$userDmaIndex].Index -le $last) {$userDmaIndex++}
                $firstDma=$userDmaIndex
                while ($userDmaIndex -lt $cacheDma.Count -and $cacheDma[$userDmaIndex].Index -lt $row.Index) {$userDmaIndex++}
                $cmds=@(); if ($userDmaIndex -gt $firstDma) {$cmds=@($cacheDma[$firstDma..($userDmaIndex-1)])}
            }
            if ($i -lt 5 -or ($i -ge 10 -and $i -lt 19) -or $i -in @(21,22,23,24,27,29,30,32,34,37,44,45,47,50,53)) {
                if ($cmds.Count -ne 1 -or [int]$cmds[0].Groups[1].Value -le 0) {return $false}
            } elseif ($cmds.Count -ne 0) {return $false}
            $counts[$id]++;$lastRows[$id]=$row.Index;$last=$row.Index;$token=$nextToken
        }
        if (@($cacheDma|Where-Object {$_.Index -gt $last -and $_.Index -lt $pc[0].Index}).Count -ne 0 -or
            [regex]::Matches($Data,'(?m)^ZEROOS_P3_FILE_PAIR_REAP PID=').Count -ne 2) {return $false}
        foreach ($id in $ids) {
            if ($counts[$id] -ne $expectedUser.Count) {return $false}
            $ex=@([regex]::Matches($Data,('(?m)^TASK ELF EXIT: '+$id+' STATUS: 77\r?$')))
            $rp=@([regex]::Matches($Data,('(?m)^ZEROOS_P3_FILE_PAIR_REAP PID='+$id+' HANDLES=1\r?$')))
            if ($ex.Count -ne 1 -or $rp.Count -ne 1 -or $ex[0].Index -le $lastRows[$id] -or
                $rp[0].Index -le $ex[0].Index -or $rp[0].Index -le $last -or $rp[0].Index -ge $pc[0].Index) {return $false}
        }

        $e2range=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_RANGE_OK OFFSET=4000 BYTES=256\r?$'))
        $e2reject=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_REJECT_OK CASES=6\r?$'))
        if ($e2range.Count -ne 1 -or $e2reject.Count -ne 1 -or $e2range[0].Index -le $pc[0].Index -or
            $e2reject[0].Index -le $e2range[0].Index -or @($cacheDma|Where-Object {$_.Index -gt $pc[0].Index -and $_.Index -lt $e2reject[0].Index}).Count -ne 0) {return $false}
        $last=$e2reject[0].Index
        foreach ($marker in @('ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341','ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341','ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341','ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341','ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6','ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6','ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8','ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4','ZEROOS_P3_EXT2_METADATA_OK CASES=6','ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1','ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1','ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1','ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1','ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1','ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3','ZEROOS_P3_EXT2_NVME_BEGIN','ZEROOS_P3_EXT2_NVME_RANGE_OK OFFSET=4000 BYTES=256','ZEROOS_P3_EXT2_NVME_FULL_OK BYTES=5000 FNV32=3995708437','ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256','ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341','ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591','ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5','ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5','ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64','ZEROOS_P3_EXT2_NVME_METADATA_OK','ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45','ZEROOS_P3_EXT2_NVME_DONE')) {
            $m=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($m.Count -ne 1 -or $m[0].Index -le $last) {return $false}
            if ($marker -ceq 'ZEROOS_P3_EXT2_NVME_DONE' -and ($cacheDma[-1].Index -le $last -or $cacheDma[-1].Index -ge $m[0].Index -or [int]$cacheDma[-1].Groups[1].Value -le 0)) {return $false}
            $last=$m[0].Index
        }
        $lifeExpected = Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
        $lifeStart = $Data.IndexOf(('ZEROOS_P3_EXT2_STAGE_WRITE_OK'+' BYTES=8490 BLOCK=254 ROLLBACK=1'))
        $lifeEnd = $Data.IndexOf(('ZEROOS_P3_EXT2_LIFE_OK'+' MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1'))
        $lifeRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$'))
        if ($lifeRows.Count -ne $lifeExpected.sectors.Count -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_SECTOR ').Count -ne $lifeRows.Count) {return $false}
        $lifeMap=@{}; foreach($p in $lifeExpected.sectors) {$lifeMap[[string]$p.lba]=[string]$p.hex}
        $lifeIndex=0
        foreach($m in $lifeRows) {
            $key=$m.Groups[1].Value
            if ($key -cne [string]$lifeExpected.sectors[$lifeIndex].lba) {return $false}
            $lifeIndex++
            if ($m.Index -le $lifeStart -or $m.Index -ge $lifeEnd -or -not $lifeMap.ContainsKey($key) -or $m.Groups[2].Value -cne $lifeMap[$key]) {return $false}
            $lifeMap.Remove($key)
        }
        if ($lifeMap.Count -ne 0) {return $false}
        $nsExpected=Get-Content -LiteralPath 'tests/ext2-namespace-expected.json' -Raw | ConvertFrom-Json
        $nsStart=$Data.IndexOf(('ZEROOS_P3_EXT2_BINARY_INTENT_OK'+' CASES=9 REJECTS=3 RETRY=2 ORPHAN=1'))
        $nsEnd=$Data.IndexOf(('ZEROOS_P3_EXT2_NAMESPACE_OK'+' OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1'))
        $nsRows=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_NAMESPACE_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$'))
        if ($nsRows.Count -ne $nsExpected.sectors.Count -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_NAMESPACE_SECTOR ').Count -ne $nsRows.Count){return $false}
        for ($i=0;$i -lt $nsRows.Count;$i++){
            $row=$nsRows[$i];$want=$nsExpected.sectors[$i]
            if ($row.Index -le $nsStart -or $row.Index -ge $nsEnd -or $row.Groups[1].Value -cne [string]$want.lba -or $row.Groups[2].Value -cne [string]$want.hex){return $false}
        }
        $growthExpected = Get-Content -LiteralPath 'tests/ext2-growth-expected.json' -Raw | ConvertFrom-Json
        $growthMarkers=@('ZEROOS_P3_EXT2_COMMIT_FLUSH SECTORS=14','ZEROOS_P3_EXT2_COMMIT_DMA: 1106','ZEROOS_P3_EXT2_COMMIT_STOP_OK')
        foreach ($marker in $growthMarkers) {
            $m=@([regex]::Matches($Data,('(?m)^'+[regex]::Escape($marker)+'\r?$')))
            if ($m.Count -ne 1 -or $m[0].Index -le $last) {return $false}; $last=$m[0].Index
        }
        $sectors=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DISK_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$'))
        if ($sectors.Count -ne 14 -or $growthExpected.sectors.Count -ne 14 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DISK_SECTOR ').Count -ne 14) {return $false}
        for ($i=0;$i -lt 14;$i++) {
            $m=$sectors[$i]; $expect=$growthExpected.sectors[$i]
            if ($m.Index -le $last -or [int]$m.Groups[1].Value -ne [int]$expect.lba -or $m.Groups[2].Value -cne $expect.hex) {return $false}; $last=$m.Index
        }
        foreach ($pattern in @('ZEROOS_P3_EXT2_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_REOPEN_STOP_OK','ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14','ZEROOS_P3_EXT2_LIFE_RESET_FLUSH SECTORS=14','ZEROOS_P3_EXT2_LIFE_RESET_DMA: 1106','ZEROOS_P3_EXT2_LIFE_RESET_STOP_OK','ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11','ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 1103','ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK')) {
            $m=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
            if ($m.Count -ne 1 -or $m[0].Index -le $last) {return $false}; $last=$m[0].Index
        }
        $diskLife=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA=([0-9]+) HEX=([0-9a-f]{1024})\r?$'))
        if ($diskLife.Count -ne 11 -or $lifeExpected.sectors.Count -ne 11 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR ').Count -ne 11) {return $false}
        for ($i=0;$i -lt 11;$i++) {
            $m=$diskLife[$i]; $expect=$lifeExpected.sectors[$i]
            if ($m.Index -le $last -or [int]$m.Groups[1].Value -ne [int]$expect.lba -or $m.Groups[2].Value -cne $expect.hex) {return $false}; $last=$m.Index
        }
        foreach ($pattern in @('ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_LIFE_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK','ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11')) {
            $m=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
            if ($m.Count -ne 1 -or $m[0].Index -le $last) {return $false}; $last=$m[0].Index
        }

    }
    if ($effectiveMode -eq 'FULL') {
        $clock=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_PERF TSC_HZ=([1-9][0-9]*)\r?$'))
        $rows=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_PERF_CPU CPU=([0-9]+) APIC=([0-9]+) N=([0-9]+) TOTAL=([0-9]+) P50_US=([0-9]+) P95_US=([0-9]+) P99_US=([0-9]+) ELAPSED_US=([0-9]+) IDLE_PERMILLE=([0-9]+)\r?$'))
        $end=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_PERF_END\r?$'))
        if ($clock.Count -ne 1 -or $end.Count -ne 1 -or $rows.Count -ne $Cpus) {return $false}
        $inputRows=@([regex]::Matches($Data,'(?m)^ZEROOS_P2_INPUT_LATENCY TYPE=(KEY|MOUSE) N=([0-9]+) TOTAL=([0-9]+) P50_US=([0-9]+) P95_US=([0-9]+) P99_US=([0-9]+)\r?$'))
        if ($inputRows.Count -ne 2 -or $inputRows[0].Groups[1].Value -cne 'KEY' -or $inputRows[1].Groups[1].Value -cne 'MOUSE') {return $false}
        foreach ($r in $inputRows) {
            $n=[uint64]$r.Groups[2].Value; $total=[uint64]$r.Groups[3].Value
            $p50=[uint64]$r.Groups[4].Value; $p95=[uint64]$r.Groups[5].Value; $p99=[uint64]$r.Groups[6].Value
            if ($n -lt 16 -or $n -ne [Math]::Min([uint64]64,$total) -or $p50 -gt $p95 -or $p95 -gt $p99 -or $p99 -eq 0 -or $r.Index -ge $clock[0].Index) {return $false}
        }
        $perfIds=@()
        for ($i=0;$i -lt $Cpus;$i++) {
            $r=$rows[$i]
            $n=[uint64]$r.Groups[3].Value; $total=[uint64]$r.Groups[4].Value
            $p50=[uint64]$r.Groups[5].Value; $p95=[uint64]$r.Groups[6].Value; $p99=[uint64]$r.Groups[7].Value
            if ($r.Index -le $clock[0].Index -or $r.Index -ge $end[0].Index -or
                [int]$r.Groups[1].Value -ne $i -or $n -lt 16 -or $n -ne [Math]::Min([uint64]64,$total) -or
                $p50 -gt $p95 -or $p95 -gt $p99 -or $p99 -eq 0 -or
                [uint64]$r.Groups[8].Value -eq 0 -or [int]$r.Groups[9].Value -lt 1 -or [int]$r.Groups[9].Value -gt 1000) {return $false}
            $perfIds+=[int]$r.Groups[2].Value
        }
        if (@($perfIds|Sort-Object -Unique).Count -ne $Cpus -or $perfIds[0] -ne $bsp) {return $false}
    }
    $xs = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE CPU=([0-9]+) MODE=([12])\r?$'))
    if ($xs.Count -ne (2*$Cpus)) { return $false }
    $xsMode = $xs[0].Groups[2].Value
    if ($ExpectedXstateMode -and $xsMode -cne $ExpectedXstateMode) {
        Write-Host "XSAVE qualification mismatch: expected MODE=$ExpectedXstateMode, observed MODE=$xsMode"
        return $false
    }
    for ($i=0; $i -lt $xs.Count; $i++) {
        if ([int]$xs[$i].Groups[1].Value -ne ($i % $Cpus) -or $xs[$i].Groups[2].Value -cne $xsMode) { return $false }
    }
    $switchRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_SWITCH CPU=([0-9]+)\r?$') | ForEach-Object { [int]$_.Groups[1].Value })
    if ($xsMode -ceq '2') {
        if ($switchRows.Count -ne 2*$Cpus) { return $false }
        for ($i=0; $i -lt $switchRows.Count; $i++) { if ($switchRows[$i] -ne ($i % $Cpus)) { return $false } }
    } elseif ($switchRows.Count -ne 0) { return $false }
    $ymmRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_ALL_YMM CPU=([0-9]+)\r?$') | ForEach-Object { [int]$_.Groups[1].Value })
    if ($xsMode -ceq '2') {
        if ($ymmRows.Count -ne 2*$Cpus) { return $false }
        for ($i=0; $i -lt $ymmRows.Count; $i++) { if ($ymmRows[$i] -ne ($i % $Cpus)) { return $false } }
    } elseif ($ymmRows.Count -ne 0) { return $false }
    $userXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_USER_XSTATE_OK\r?$').Count
    $userTimerXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_USER_XSTATE_TIMER_OK\r?$').Count
    $timerRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_USER_XSTATE_TIMER PID=([0-9]+) SLICES=([0-9]+)\r?$'))
    if ($ExpectedXstateMode -ceq '2') {
        if ($userXs -ne 1 -or $userTimerXs -ne 1 -or $timerRows.Count -ne 2) { return $false }
        if ($timerRows[0].Groups[1].Value -cne '83' -or $timerRows[1].Groups[1].Value -cne '101') { return $false }
        foreach ($row in $timerRows) {
            $count = [int]$row.Groups[2].Value
            if ($count -lt 4 -or $count -gt 8) { return $false }
        }
    } elseif ($userXs -ne 0 -or $userTimerXs -ne 0 -or $timerRows.Count -ne 0) { return $false }
    $tableXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_TASKTABLE_OK\r?$').Count
    $tableRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_TASKTABLE PID=([0-9]+) MODE=([12]) SLICES=([0-9]+)\r?$'))
    if ($ExpectedXstateMode -ceq '2') {
        if ($tableXs -ne 1 -or $tableRows.Count -ne 3) {return $false}
        for ($i=0; $i -lt 3; $i++) {
            $mode = if ($i -eq 1) {'1'} else {'2'}
            $count = [int]$tableRows[$i].Groups[3].Value
            if ([int]$tableRows[$i].Groups[1].Value -ne 181+$i -or $tableRows[$i].Groups[2].Value -cne $mode -or $count -lt 4 -or $count -gt 8) {return $false}
        }
    } elseif ($tableXs -ne 0 -or $tableRows.Count -ne 0) {return $false}
    $runtimeElfXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_RUNTIME_ELF_OK\r?$').Count
    if ($ExpectedXstateMode -ceq '2') {
        if ($runtimeElfXs -ne 1) {return $false}
    } elseif ($runtimeElfXs -ne 0) {return $false}
    $auditXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_AUDIT_OK\r?$').Count
    if ($ExpectedXstateMode -ceq '2') {
        if ($auditXs -ne 1) {return $false}
    } elseif ($auditXs -ne 0) {return $false}
    $migrationXs = [regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_MIGRATION_OK\r?$').Count
    $migrationRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_MIGRATION ([A-Z_]+) APIC=([0-9]+) PID=46 GEN=([0-9]+) ROOT=([0-9]+) VALUE=([0-9]+)\r?$'))
    $apTimerRows = @([regex]::Matches($Data,'(?m)^ZEROOS_P2_XSTATE_AP_TIMER APIC=([0-9]+) PID=46 SLICES=([0-9]+)\r?$'))
    if ($ExpectedXstateMode -ceq '2' -and $Cpus -gt 1) {
        if ($migrationXs -ne 1 -or $migrationRows.Count -ne 6) {
            Write-Host "XSAVE migration evidence mismatch: OK=$migrationXs rows=$($migrationRows.Count), expected 1/6"
            return $false
        }
        $events = @($migrationRows | ForEach-Object {$_.Groups[1].Value})
        $values = @($migrationRows | ForEach-Object {$_.Groups[5].Value})
        if (($events -join ',') -cne 'BSP_YIELD,BSP_ACK,AP_POST,AP_EXIT,AP_ACK,RECLAIM' -or ($values -join ',') -cne '46,0,0,46,0,6') {return $false}
        $bsp = $migrationRows[0].Groups[2].Value; $ap = $migrationRows[2].Groups[2].Value
        $gen = [uint64]$migrationRows[0].Groups[3].Value; $root = $migrationRows[0].Groups[4].Value
        if ($bsp -ceq $ap -or $gen -eq 0 -or $root -ceq '0') {return $false}
        if ($apTimerRows.Count -ne 1 -or $apTimerRows[0].Groups[1].Value -cne $ap -or $apTimerRows[0].Groups[2].Value -cne '4') {return $false}
        for ($i=0; $i -lt 6; $i++) {
            $expectedCpu = if ($i -lt 2) {$bsp} else {$ap}
            $expectedGen = if ($i -lt 2) {$gen} else {$gen+1}
            if ($migrationRows[$i].Groups[2].Value -cne $expectedCpu -or [uint64]$migrationRows[$i].Groups[3].Value -ne $expectedGen -or $migrationRows[$i].Groups[4].Value -cne $root) {return $false}
        }
    } elseif ($migrationXs -ne 0 -or $migrationRows.Count -ne 0 -or $apTimerRows.Count -ne 0) {return $false}
    $expected = @{1='326839680,1247256920';2='1574096600,8166883406';4='9740980006,65210724254'}
    $rounds = @([regex]::Matches($Data,'(?m)^SMP RUNTIME ROUND CPUS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $sums = @([regex]::Matches($Data,'(?m)^SMP RUNTIME CHECKSUM: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $contextCpus = @([regex]::Matches($Data,'(?m)^SMP RUNTIME CONTEXT CPUS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $switches = @([regex]::Matches($Data,'(?m)^SMP RUNTIME CONTEXT SWITCHES: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $apExits = @([regex]::Matches($Data,'(?m)^SMP RUNTIME AP RING3 EXITS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $apCount = 3 * ($Cpus - 1)
    $lanes = @([regex]::Matches($Data,'(?m)^SMP RUNTIME AP QUEUE LANE: ([0-9]+) JOBS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value + ':' + $_.Groups[2].Value })
    $expectedLanes = @()
    for ($round=0; $round -lt 2; $round++) { for ($lane=1; $lane -lt $Cpus; $lane++) { $expectedLanes += "${lane}:3" } }
    if (($lanes -join ',') -cne ($expectedLanes -join ',') -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_QUEUE_OK\r?$').Count -ne 1) { return $false }
    if ($apExits.Count -ne 2 -or ($apExits -join ',') -cne "$apCount,$apCount" -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_RING3_OK\r?$').Count -ne 1) { return $false }
    $live = @([regex]::Matches($Data,'(?m)^SMP RUNTIME AP LIVE ENQUEUES: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    $liveCount = 2 * ($Cpus - 1)
    if ($live.Count -ne 2 -or ($live -join ',') -cne "0,$liveCount" -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_LIVE_QUEUE_OK\r?$').Count -ne 1) { return $false }
    $sliceCount = 4 * ($Cpus - 1)
    $preemptions = @([regex]::Matches($Data,'(?m)^SMP RUNTIME AP PREEMPTIONS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
    if ($preemptions.Count -ne 2 -or ($preemptions -join ',') -cne "$sliceCount,$sliceCount" -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_PREEMPT_OK\r?$').Count -ne 1) { return $false }
    $rr = @([regex]::Matches($Data,'(?m)^SMP RUNTIME AP RR LANE: ([0-9]+) TRACE: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value + ':' + $_.Groups[2].Value })
    $expectedRR = @()
    for ($round=0; $round -lt 2; $round++) { for ($lane=1; $lane -lt $Cpus; $lane++) { $expectedRR += "${lane}:1212123" } }
    if (($rr -join ',') -cne ($expectedRR -join ',') -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_ROUND_ROBIN_OK\r?$').Count -ne 1) { return $false }
    $polls = @([regex]::Matches($Data,'(?m)^SMP RUNTIME BSP POLLS: ([0-9]+)\r?$') | ForEach-Object { [uint64]$_.Groups[1].Value })
    if ($polls.Count -ne 2 -or $polls[0] -lt 1 -or $polls[1] -lt ($liveCount+1) -or [regex]::Matches($Data,'(?m)^SMP_RUNTIME_AP_ASYNC_OK\r?$').Count -ne 1) { return $false }
    $n = 6 * $Cpus
    return ($contextCpus.Count -eq 2 -and ($contextCpus -join ',') -ceq "$Cpus,$Cpus" -and $switches.Count -eq 2 -and ($switches -join ',') -ceq "$n,$n" -and [regex]::Matches($Data,'(?m)^SMP_RUNTIME_CONTEXT_OK\r?$').Count -eq 1 -and $rounds.Count -eq 2 -and ($rounds -join ',') -ceq "$Cpus,$Cpus" -and ($sums -join ',') -ceq $expected[$Cpus] -and [regex]::Matches($Data,('(?m)^SMP RUNTIME READY CPUS: '+$Cpus+'\r?$')).Count -eq 1 -and [regex]::Matches($Data,'(?m)^SMP_RUNTIME_PROBE_OK\r?$').Count -eq 1 -and $Data -notmatch 'SMP_RUNTIME_.*FAILED')
}

$markers = @('ZEROOS 0.30.7: UEFI ENTRY','VIRTIO_GPU_PARTIAL_TRANSFER_OK','VIRTIO_GPU_BENCHMARK_OK','GPU3D_DEPTH_OK','GPU3D_SCANOUT_OK','GPU3D_STOP_OK','GPU3D_SPIN_SCANOUT_OK','GPU3D_SPIN_STOP_OK','GPU3D_LIVE_HD_OK','GPU3D_MATERIAL_ON_OK','GPU3D_MATERIAL_OFF_OK','GPU3D_ASSET_LOAD_OK','GPU3D_ASSET_RETURN_OK','GPU3D_LIVE_START_OK','GPU3D_LIVE_CYCLE_OK','GPU3D_LIVE_RESET_OK','GPU3D_LIVE_STEP_OK','GPU3D_LIVE_RESUME_OK','GPU3D_LIVE_STOP_OK','GPU3D_LIVE_RETURN_OK','VIRTIO_GPU_COMPOSITOR_READY_OK','VIRTIO_GPU_COMPOSITOR_UPDATE_OK','VIRTIO_GPU_COMPOSITOR_STOP_OK','VIRTIO_GPU_RESOURCE_CREATE_OK','VIRTIO_GPU_BACKING_ATTACH_OK','VIRTIO_GPU_TRANSFER_OK','VIRTIO_GPU_SCANOUT_OK','VIRTIO_GPU_FLUSH_OK','VIRTIO_GPU_2D_READY_OK','VIRTIO_GPU_2D_STOP_OK','VIRTIO_GPU_PCI_CAPS_OK','VIRTIO_GPU_MMIO_OK','VIRTIO_GPU_FEATURES_OK','VIRTIO_GPU_QUEUE_OK','VIRTIO_GPU_DISPLAY_INFO_OK','VIRTIO_GPU_DMA_STOP_OK','VIRTIO_GPU_SELF_TEST_OK','VIRTIO GPU RESPONSE BYTES: 408','EXIT_BOOT_SERVICES: OK','PMM_SELF_TEST_OK','KERNEL_STACK_SELF_TEST_OK','TSS_SELF_TEST_OK','IST_SWITCH_SELF_TEST_OK','KERNEL_STACK_FINAL_SELF_TEST_OK','GDT_SELF_TEST_OK','IDT_SELF_TEST_OK','INT3_SELF_TEST_OK','VMM_CR3_SELF_TEST_OK','VMM_ALIAS_SELF_TEST_OK','VMM_REMAP_SELF_TEST_OK','VMM_UNMAP_WALK_SELF_TEST_OK','VMM_SELF_TEST_OK','LAPIC_SELF_TEST_OK','LAPIC_TIMER_IRQ_SELF_TEST_OK','TIMER_CALIBRATION_SELF_TEST_OK','TIMER_RATE_SELF_TEST_OK','FRAME_REUSE_SELF_TEST_OK','FRAME_ACCOUNTING_SELF_TEST_OK','FRAME_SELF_TEST_OK','HEAP_ALIGNMENT_SELF_TEST_OK','HEAP_REUSE_SELF_TEST_OK','HEAP_EXHAUSTION_SELF_TEST_OK','HEAP_SELF_TEST_OK','THREAD_REGISTER_SELF_TEST_OK','THREAD_STACK_SELF_TEST_OK','THREAD_SWITCH_SELF_TEST_OK','THREAD SEQUENCE: 6','SCHED_WEIGHT_SELF_TEST_OK','SCHED_ORDER_SELF_TEST_OK','SCHED_LIFECYCLE_SELF_TEST_OK','SCHED_EMPTY_SELF_TEST_OK','SCHED DISPATCHES: 8','SCHED_SELF_TEST_OK','PREEMPT_PROGRESS_SELF_TEST_OK','PREEMPT_REGISTER_SELF_TEST_OK','PREEMPT_RETURN_SELF_TEST_OK','PREEMPT_SELF_TEST_OK','PREEMPT IRQ COUNT: 9','SMP_TOPOLOGY_SELF_TEST_OK','SMP_STARTUP_SELF_TEST_OK','SMP_SHARED_WORK_SELF_TEST_OK','SMP_AP_TABLES_SELF_TEST_OK','SMP_SHARED_ROOT_SELF_TEST_OK','SMP_SHARED_ALIAS_SELF_TEST_OK','SMP_IPI_SELF_SEND_SELF_TEST_OK','SMP_IPI_ROUNDTRIP_SELF_TEST_OK','SMP_IPI_EOI_SELF_TEST_OK','SMP_SELF_TEST_OK','SMP_RUNTIME_READY','SMP_RUNTIME_CONTEXT_OK','SMP_RUNTIME_AP_RING3_OK','SMP_RUNTIME_AP_QUEUE_OK','SMP_RUNTIME_AP_LIVE_QUEUE_OK','SMP_RUNTIME_AP_PREEMPT_OK','SMP_RUNTIME_AP_ROUND_ROBIN_OK','SMP_RUNTIME_AP_ASYNC_OK','SMP_RUNTIME_PROBE_OK','SMP_DISPATCH_REUSE_SELF_TEST_OK','SMP_DISPATCH_STOP_SELF_TEST_OK','SMP_DISPATCH_SELF_TEST_OK','SMP_IDLE_WAKE_SELF_TEST_OK','SMP_TLB_PRIME_SELF_TEST_OK','SMP_TLB_SHOOTDOWN_SELF_TEST_OK','SMP_WAKE_DELIVERY_SELF_TEST_OK','SMP_SCHED_BARRIER_SELF_TEST_OK','SMP_SCHED_CONTEXT_SELF_TEST_OK','SMP_SCHED_LIFECYCLE_SELF_TEST_OK','SMP_SCHED_SELF_TEST_OK','SMP_PREEMPT_PROGRESS_SELF_TEST_OK','SMP_PREEMPT_CONTEXT_SELF_TEST_OK','SMP_PREEMPT_RETURN_SELF_TEST_OK','SMP_PREEMPT_SELF_TEST_OK','SMP_MIGRATION_BALANCE_SELF_TEST_OK','SMP_MIGRATION_CONTEXT_SELF_TEST_OK','SMP_MIGRATION_SELF_TEST_OK','SMP_UNIFIED_IRQ_MIGRATION_SELF_TEST_OK','SMP_UNIFIED_WEIGHT_SELF_TEST_OK','SMP_UNIFIED_SELF_TEST_OK','USER_ROOT_SELF_TEST_OK','USER_CPL_SELF_TEST_OK','USER_SUPERVISOR_READ_FAULT_SELF_TEST_OK','USER_CODE_WRITE_FAULT_SELF_TEST_OK','USER_GATE_STACK_SELF_TEST_OK','USER_RETURN_SELF_TEST_OK','USER_SYSCALL_RETURN_SELF_TEST_OK','USER_SYSCALL_WRITE_SELF_TEST_OK','USER_SYSCALL_BAD_POINTER_SELF_TEST_OK','USER_SYSCALL_UNKNOWN_SELF_TEST_OK','USER_SYSCALL_CONTEXT_SELF_TEST_OK','USER_SYSCALL_EXIT_SELF_TEST_OK','USER RETURNING SYSCALLS: 8','Hello from Ring 3!','USER_SELF_TEST_OK','PROCESS_ADDRESS_SPACE_SELF_TEST_OK','PROCESS_PID_SELF_TEST_OK','PROCESS_ISOLATION_SELF_TEST_OK','PROCESS_REUSE_SELF_TEST_OK','PROCESS_RECLAIM_SELF_TEST_OK','PROCESS COMPLETED: 3','PROCESS_SELF_TEST_OK','PROCESS_FAULT_UD_SELF_TEST_OK','PROCESS_FAULT_DE_SELF_TEST_OK','PROCESS_FAULT_GP_SELF_TEST_OK','PROCESS_FAULT_PF_SELF_TEST_OK','PROCESS_FAULT_SURVIVOR_SELF_TEST_OK','PROCESS_FAULT_RECLAIM_SELF_TEST_OK','PROCESS FAULTS: 4','PROCESS_FAULT_SELF_TEST_OK','TASK_TABLE_CAPACITY_OK','TASK_TABLE_DISPATCH_OK','TASK_TABLE_RECLAIM_OK','USER_CONTEXT_SAVE_OK','USER_CONTEXT_RESUME_OK','USER_CONTEXT_RECLAIM_OK','TASK_RESUME_ROUND_ROBIN_OK','TASK_RESUME_STACKS_OK','TASK_RESUME_RECLAIM_OK','TASK_TIMER_PREEMPT_OK','TASK_TIMER_PROGRESS_OK','TASK_TIMER_RECLAIM_OK','TASK_BLOCK_PROGRESS_OK','TASK_BLOCK_WAKE_OK','TASK_BLOCK_RECLAIM_OK','TASK_ELF_VFS_PREEMPT_OK','TASK_ELF_VFS_BLOCK_OK','TASK_ELF_VFS_RECLAIM_OK','TASK LIFECYCLE CYCLES: 1000','TASK LIFECYCLE RESULTS: EXIT 500 FAULT 250 CANCEL 250','TASK_LIFECYCLE_RECLAIM_OK','TASK_QUAL_FAULT_CONTAINMENT_OK','TASK_QUAL_SYSCALL_BOUNDS_OK','ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK','ZEROOS_P4_STDIO_SHELL_ISOLATION_OK','ZEROOS_P4_PACKAGE_INTEGRITY_OK','ZEROOS_P4_PRINCIPAL_SERVICE_LIFECYCLE_OK','ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK','TASK_QUAL_RECLAIM_OK','TASK TIMER SPAWN: 1004','TASK TIMER SPAWN: 1005','TASK TIMER PROGRESS: 1004','TASK TIMER PROGRESS: 1005','TASK 1004 CANCELLED','TASK 1005 CANCELLED','TASK RESUME SPAWN: 1002','TASK RESUME SPAWN: 1003','TASK 1002 YIELDED','TASK 1003 YIELDED','TASK 1002 EXITED','TASK 1003 EXITED','TASK SPAWN: 1000','TASK SPAWN: 1001','TASK 1000 READY','TASK 1001 READY','TASK 1000 EXITED','TASK 1001 CANCELLED','TASK REAPED: 2','TASK TABLE EMPTY','ELF_REJECTION_SELF_TEST_OK','ELF_HEADER_SELF_TEST_OK','ELF_SEGMENT_SELF_TEST_OK','ELF_ENTRY_SELF_TEST_OK','ELF_EXECUTION_SELF_TEST_OK','ELF_RECLAIM_SELF_TEST_OK','Hello from ELF64!','ELF_SELF_TEST_OK','ELF_MULTI_REJECTION_SELF_TEST_OK','ELF_MULTI_MAP_SELF_TEST_OK','ELF_MULTI_BSS_SELF_TEST_OK','ELF_MULTI_DATA_SELF_TEST_OK','ELF_MULTI_RO_SELF_TEST_OK','ELF_MULTI_NX_SELF_TEST_OK','ELF_MULTI_RECLAIM_SELF_TEST_OK','Hello from multi-segment ELF!','ELF_MULTI_SELF_TEST_OK','ELF_NATIVE_MAP_SELF_TEST_OK','ELF_NATIVE_EXECUTION_SELF_TEST_OK','ELF_NATIVE_DATA_SELF_TEST_OK','ELF_NATIVE_RECLAIM_SELF_TEST_OK','Hello from native Rust!','ELF_NATIVE_SELF_TEST_OK','PCI_CONFIG_SELF_TEST_OK','PCI_MULTIFUNCTION_SELF_TEST_OK','PCI_Q35_AHCI_SELF_TEST_OK','PCI_SELF_TEST_OK','PCI_MCFG_SELF_TEST_OK','PCI_ECAM_COMPARE_SELF_TEST_OK','PCI_ECAM_EXTENDED_READ_SELF_TEST_OK','PCI_ECAM_SELF_TEST_OK','MMIO_BAR_SELF_TEST_OK','MMIO_BOUNDS_SELF_TEST_OK','AHCI_REGISTERS_SELF_TEST_OK','AHCI_PORTS_SELF_TEST_OK','MMIO_UNMAP_SELF_TEST_OK','MMIO_REUSE_SELF_TEST_OK','MMIO_SELF_TEST_OK','AHCI_IDENTIFY_DMA_FRAME_SELF_TEST_OK','AHCI_IDENTIFY_TARGET_SELF_TEST_OK','AHCI_IDENTIFY_STOP_SELF_TEST_OK','AHCI_IDENTIFY_DMA_SETUP_SELF_TEST_OK','AHCI_IDENTIFY_DMA_STOP_SELF_TEST_OK','AHCI_IDENTIFY_BUFFER_SELF_TEST_OK','AHCI_IDENTIFY_DATA_SELF_TEST_OK','AHCI_IDENTIFY_SELF_TEST_OK','AHCI_READ_DMA_FRAME_SELF_TEST_OK','AHCI_READ_FIXTURE_SELF_TEST_OK','AHCI_READ_CONTENT_SELF_TEST_OK','AHCI_READ_REUSE_SELF_TEST_OK','AHCI_READ_GUARD_SELF_TEST_OK','AHCI_READ_DMA_STOP_SELF_TEST_OK','AHCI_READ_SELF_TEST_OK','BLOCK_GEOMETRY_SELF_TEST_OK','BLOCK_ALIGNED_SELF_TEST_OK','BLOCK_CHUNKING_SELF_TEST_OK','BLOCK_UNALIGNED_SELF_TEST_OK','BLOCK_LAST_SECTOR_SELF_TEST_OK','BLOCK_BOUNDS_SELF_TEST_OK','BLOCK_SELF_TEST_OK','BLOCK REJECTED REQUESTS: 9','BLOCK BACKEND READ COMMANDS: 6','BLOCK DELIVERED BYTES: 2616','NVME_DMA_FRAMES_SELF_TEST_OK','NVME_CAP_SELF_TEST_OK','NVME_RESET_SELF_TEST_OK','NVME_ADMIN_QUEUE_SELF_TEST_OK','NVME_IDENTIFY_CONTROLLER_SELF_TEST_OK','NVME_IDENTIFY_NAMESPACE_SELF_TEST_OK','NVME_IO_QUEUE_SELF_TEST_OK','NVME_READ_SELF_TEST_OK','NVME_QUEUE_WRAP_SELF_TEST_OK','NVME_BLOCK_SELF_TEST_OK','NVME_STOP_SELF_TEST_OK','FAT16_MOUNT_SELF_TEST_OK','FAT16_LOOKUP_SELF_TEST_OK','FAT16_FRAGMENTED_READ_SELF_TEST_OK','FAT16_BOUNDS_CHAIN_SELF_TEST_OK','FAT16 FILE BYTES: 700','FAT16_SELF_TEST_OK','FAT32_MOUNT_SELF_TEST_OK','FAT32_ROOT_CHAIN_SELF_TEST_OK','FAT32_FRAGMENTED_READ_SELF_TEST_OK','FAT32_ERRORS_SELF_TEST_OK','FAT32_VFS_SELF_TEST_OK','FAT32 FILE BYTES: 900','FAT32_SELF_TEST_OK','GPT_PMBR_SELF_TEST_OK','GPT_HEADER_CRC_SELF_TEST_OK','GPT_ARRAY_CRC_SELF_TEST_OK','GPT_BACKUP_SELF_TEST_OK','GPT PARTITIONS: 5','GPT_PARTITION_SELF_TEST_OK','GPT_REJECTION_SELF_TEST_OK','GPT_VOLUME_BOUNDS_SELF_TEST_OK','GPT_VFS_SELF_TEST_OK','GPT_SELF_TEST_OK','NTFS_MOUNT_SELF_TEST_OK','NTFS_MFT_FIXUP_SELF_TEST_OK','NTFS_ROOT_SELF_TEST_OK','NTFS_MFT_RUNS_SELF_TEST_OK','NTFS_INDX_FIXUP_SELF_TEST_OK','NTFS_INDEX_BOUNDS_SELF_TEST_OK','NTFS_INDEX_ALLOCATION_SELF_TEST_OK','NTFS_RESIDENT_SELF_TEST_OK','NTFS_NONRESIDENT_SELF_TEST_OK','NTFS_BOUNDS_SELF_TEST_OK','NTFS_VFS_SELF_TEST_OK','NTFS_SELF_TEST_OK','EXFAT_BOOT_CHECKSUM_SELF_TEST_OK','EXFAT_BITMAP_UPCASE_SELF_TEST_OK','EXFAT_DIRECTORY_SELF_TEST_OK','EXFAT_FRAGMENTED_SELF_TEST_OK','EXFAT_CONTIGUOUS_SELF_TEST_OK','EXFAT_REJECTION_SELF_TEST_OK','EXFAT_VFS_SELF_TEST_OK','EXFAT_SELF_TEST_OK','VFS_MOUNT_SELF_TEST_OK','VFS_ROUTING_SELF_TEST_OK','VFS_PATH_SELF_TEST_OK','VFS_ERRORS_SELF_TEST_OK','VFS_CATALOG_SELF_TEST_OK','VFS_EXEC_READ_SELF_TEST_OK','VFS_SELF_TEST_OK','DISK_APP_READ_SELF_TEST_OK','DISK APP BYTES: 4784','DISK_APP_ELF_SELF_TEST_OK','Hello from NVMe FAT16!','DISK_APP_EXECUTION_SELF_TEST_OK','DISK_APP_RECLAIM_SELF_TEST_OK','DISK_APP_SELF_TEST_OK','NVME_SELF_TEST_OK','NVME NAMESPACE BLOCKS: 145953','NVME READ COMMANDS: 7','NVME IO CQ HEAD: 3','TERMINAL_KEY_DECODE_SELF_TEST_OK','TERMINAL_EDITOR_SELF_TEST_OK','TERMINAL_COMMAND_SELF_TEST_OK','TERMINAL_SELF_TEST_OK','TERMINAL_PS2_READY','TERMINAL_READY','IDLE_TIMER_WAKE_OK','IDLE_STATS_OK','MOUSE_PACKET_SELF_TEST_OK','MOUSE_BOUNDS_SELF_TEST_OK','MOUSE_PS2_READY','TERMINAL_LIVE_HELP_OK','MOUSE_LIVE_MOVE_OK','MOUSE_LIVE_PRESS_OK','MOUSE_LIVE_RELEASE_OK','DESKTOP_LAYOUT_SELF_TEST_OK','DESKTOP_FRAMEBUFFER_SELF_TEST_OK','DESKTOP_LIVE_OPEN_OK','DESKTOP_LIVE_INFO_OK','DESKTOP_LIVE_TERMINAL_OK','DESKTOP_LIVE_RESUME_OK','COMPOSITOR_CLIP_SELF_TEST_OK','COMPOSITOR_DAMAGE_SELF_TEST_OK','COMPOSITOR_LIVE_PARTIAL_SELF_TEST_OK','WM_STATE_SELF_TEST_OK','WM_LIVE_OPEN_OK','WM_LIVE_FOCUS_OK','WM_LIVE_DRAG_OK','WM_LIVE_MINIMIZE_OK','WM_LIVE_RESTORE_OK','WM_LIVE_CLOSE_OK','WM_LIVE_RETURN_OK','WM_LIVE_RESUME_OK','APPS_LAYOUT_SELF_TEST_OK','APPS_REGISTRY_SELF_TEST_OK','APPS_LIVE_TERMINAL_OK','APPS_LIVE_OPEN_OK','APPS_LIVE_GUI_OK','APPS_LIVE_RECLAIM_OK','APPS_LIVE_RETURN_OK','APPS_LIVE_RESUME_OK','FILES ROOT ENTRIES: 6','FILES_CATALOG_SELF_TEST_OK','FILES_PREVIEW_SELF_TEST_OK','FILES_LAYOUT_SELF_TEST_OK','FILES_LIVE_OPEN_OK','FILES_LIVE_PREVIEW_OK','FILES_LIVE_EMPTY_OK','FILES_LIVE_CORRUPT_OK','FILES_LIVE_RETURN_OK','FILES_LIVE_RESUME_OK','STORAGE LIVE READ: /nvme/hello.txt BYTES: 700 FNV32: 3835500681','STORAGE LIVE READ: /fat32/hello.txt BYTES: 900 FNV32: 451357409','STORAGE LIVE READ: /ntfs/small.txt BYTES: 18 FNV32: 1363038642','STORAGE LIVE READ: /exfat/contiguous file.bin BYTES: 4200 FNV32: 1533960653','STORAGE LIVE ERROR: MISSING','STORAGE_LIVE_REFRESH_OK','STORAGE_LIVE_STOP_OK','STORAGE_WRITE_TARGET_OK','STORAGE_WRITE_BOUNDS_OK','STORAGE_WRITE_DMA_OK','STORAGE_WRITE_FLUSH_OK','STORAGE_WRITE_REOPEN_OK','STORAGE_WRITE_GUARDS_OK','STORAGE WRITE LBA: 8190 BYTES: 512 FNV32: 127087045','STORAGE_WRITE_SELF_TEST_OK','FILE_SAVE_TARGET_OK','FILE_SAVE_BOUNDS_OK','FILE_SAVE_FLUSH_OK','FILE_SAVE_REOPEN_OK','FILE SAVE BYTES: 64 FNV32: 1510907785','FILE_SAVE_SELF_TEST_OK','STORAGE LIVE READ: /nvme/save.txt BYTES: 64 FNV32: 1510907785','NOTE TEXT: hello zeroos','SETTINGS_CODEC_SELF_TEST_OK','SETTINGS_LAYOUT_SPEED_SELF_TEST_OK','SETTINGS_OPEN_OK','SETTINGS_THEME_LIGHT_OK','SETTINGS_SPEED_2X_OK','SETTINGS_WRITE_BOUNDS_OK','SETTINGS_WRITE_REOPEN_OK','SETTINGS_SAVE_OK','SETTINGS_RESET_OK','SETTINGS_LOAD_LIGHT_2X_OK','SETTINGS_TERMINAL_THEME_OK','SETTINGS_RETURN_OK','GFX_RING3_EXECUTION_OK','GFX_REQUEST_REJECTION_OK','GFX_PROCESS_RECLAIM_OK','GFX_FRAMEBUFFER_OK','GFX_LIVE_OPEN_OK','GFX_RETURN_OK','ZEROOS_KERNEL_READY')
if ($effectiveMode -eq 'FAST') {
    $skip = @(Get-Content -LiteralPath 'tests/fast-skip-markers.txt')
    $markers = @($markers | Where-Object { $skip -cnotcontains $_ })
}
Write-Host "Required markers per VM: $($markers.Count)"
# P0.3 qualification of the newly built candidate, before the existing FULL matrix.
# Legacy P0.3 repetition is explicit only; the accepted 60/60 evidence is preserved.
if ($RepeatP03 -and $effectiveMode -eq 'FULL') {
    $qualificationTimer = [Diagnostics.Stopwatch]::StartNew()
    try {
        & "$PSScriptRoot/p03-qualify.ps1" -QemuPath $pair.Qemu -Firmware $pair.Code -FirmwareVars $pair.Vars
    } finally {
        ('p03_visible_qualification={0:F2}s' -f $qualificationTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
    }
    $smokeTimer.Restart()
}
# P0.5 is an optional additional profile, never a substitute for TCG.
$whpxReport = 'logs/whpx-result.txt'
Remove-Item -LiteralPath $whpxReport,'logs/whpx-accelerators.txt','logs/ram512-cpu2-normal-whpx.serial.log','logs/ram512-cpu2-normal-whpx.stderr.log','logs/ram512-cpu2-normal-whpx.stdout.log','logs/ram512-cpu2-normal-whpx.serial.log.accelerator.json' -ErrorAction SilentlyContinue
if ($effectiveMode -eq 'FAST') {
    'status=SKIPPED_FAST' | Set-Content $whpxReport
} elseif (-not $ProbeWhpx -and $env:ZEROOS_PROBE_WHPX -ne '1') {
    @('status=SKIPPED_PREVIOUSLY_MEASURED','previous_status=FAIL_WARNINGS','reference=ZeroOS-logs-20261203-211723.zip') | Set-Content $whpxReport
} else {
    'status=NOT_RUN' | Set-Content $whpxReport
    # Probe after TCG; support in the binary is not proof of host availability.
    $cases += @{Ram=512;Cpu=2;Normal=$true;Whpx=$true}
}
foreach ($case in $cases) {
    if ($case.Whpx) {
        if (@($results | Where-Object { $_ -match ' FAIL ' }).Count -gt 0) {
            'status=SKIPPED_TCG_FAILURE' | Set-Content $whpxReport
            continue
        }
        try {
            $accelHelp = @(& $pair.Qemu -accel help 2>&1 | ForEach-Object { "$_" })
            $accelExit = $LASTEXITCODE
        } catch {
            @('status=PROBE_ERROR',('reason=' + $_.Exception.Message)) | Set-Content $whpxReport
            continue
        }
        $accelHelp | Set-Content 'logs/whpx-accelerators.txt'
        if ($accelExit -ne 0) { 'status=PROBE_ERROR' | Set-Content $whpxReport; continue }
        if (($accelHelp -join "`n") -notmatch '(?m)^\s*whpx\s*$') { 'status=NOT_BUILT_IN' | Set-Content $whpxReport; continue }
    }
    $caseTimer = [Diagnostics.Stopwatch]::StartNew()
    $name = "ram$($case.Ram)-cpu$($case.Cpu)"
    if ($case.Normal) { $name += '-normal' }
    elseif ($effectiveMode -eq 'FAST') { $name += '-fast' }
    if ($case.Whpx) { $name += '-whpx' }
    $log = "logs/$name.serial.log"
    $err = "logs/$name.stderr.log"
    $out = "logs/$name.stdout.log"
    Remove-Item -LiteralPath $log,$err,$out -ErrorAction SilentlyContinue
    $flash = New-ZeroFlash -Pair $pair
    $packageBacking = $null
    $packagePin = $null
    $proc = $null
    $pass = $false
    $integrityOk = $true
    $reason = 'timeout or missing boot markers'
    try {
        if ($case.Normal) {
            # Never edit the original private copy or any tracked disk.
            # Build the separate pinned derivative, then QEMU snapshots it.
            $packageBacking = "$($flash.Folder)/p4-packages.img"
            $packagePin = (Get-Content -LiteralPath 'tests/p4-packages.sha256' -Raw).Trim()
            & python tests/make_p4_packages.py "$($flash.Folder)/nvme-ext2-test.img" $packageBacking
            if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $packageBacking -Algorithm SHA256).Hash -cne $packagePin) {throw 'Package backing preparation failed'}
            $flash.Nvme = "if=none,id=zero_nvme,format=raw,snapshot=on,file=$packageBacking"
        }
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 0)
        $listener.Start()
        try { $qmpPort = ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
        $argsLine = "-machine q35 -accel tcg -m $($case.Ram)M -smp $($case.Cpu) -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $($flash.Nvme) -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${qmpPort},server=on,wait=off -display none -no-reboot -no-shutdown"
        # Keep the normal/optional WHPX CPU profile unchanged. Diagnostic TCG
        # must actually expose XSAVE+AVX; no silent fallback to MODE=1.
        # XGETBV1 is an emulator compatibility flag: QEMU issue #4750.
        # The guest still uses standard XSAVE/XRSTOR and XGETBV with ECX=0.
        $expectedXstateMode = if ($case.Whpx) { '' } elseif ($case.Normal) { '1' } else { '2' }
        if ($case.Normal) { $argsLine = $argsLine.Replace('-display none','-display sdl,gl=off') }
        else { $argsLine += ' -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic'; $argsLine += " -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9" }
        Write-Host "XSAVE qualification expected MODE=$expectedXstateMode"
        if ($case.Whpx) { $argsLine = $argsLine.Replace('-accel tcg','-accel whpx') }
        Write-Host "QEMU arguments: $argsLine"
        $proc = Start-Process -FilePath $pair.Qemu -ArgumentList $argsLine -WorkingDirectory $PSScriptRoot -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
        $timer = [Diagnostics.Stopwatch]::StartNew()
        $caseTimeout = if ($case.Whpx) { 30 } else { $Timeout }
        while ($timer.Elapsed.TotalSeconds -lt $caseTimeout) {
            $data = ''
            if (Test-Path -LiteralPath $log) { try { $data = Get-Content -LiteralPath $log -Raw -ErrorAction Stop } catch {} }
            if ($data -and $data.Contains('ZEROOS_KERNEL_READY')) {
                $bootSeconds = $timer.Elapsed.TotalSeconds
                $inputElapsed = [Diagnostics.Stopwatch]::StartNew()
                if ($case.Normal) {
                    $required = @('BOOT_MODE_NORMAL','BOOT_NORMAL_INIT_COMPLETE','EXIT_BOOT_SERVICES: OK','VMM_SELF_TEST_OK','LAPIC_SELF_TEST_OK','SMP_SELF_TEST_OK','SMP_NORMAL_STOP_OK','SMP_RUNTIME_READY','VIRTIO_GPU_DMA_STOP_OK','NVME_NORMAL_BOOT_DATA_OK','NVME_STOP_SELF_TEST_OK','TERMINAL_PS2_READY','MOUSE_PS2_READY','ZEROOS_KERNEL_READY')
                    $forbidden = @('BOOT_MODE_DIAGNOSTIC','BOOT_DIAGNOSTICS_COMPLETE','PMM_SELF_TEST_OK','AHCI_READ_SELF_TEST_OK','USER_SELF_TEST_OK','PROCESS_SELF_TEST_OK','TASK_TABLE_CAPACITY_OK','USER_CONTEXT_SAVE_OK','USER_CONTEXT_RESUME_OK','USER_CONTEXT_RECLAIM_OK','TASK_RESUME_ROUND_ROBIN_OK','TASK_RESUME_STACKS_OK','TASK_RESUME_RECLAIM_OK','TASK_TIMER_PREEMPT_OK','TASK_TIMER_PROGRESS_OK','TASK_TIMER_RECLAIM_OK','TASK_BLOCK_PROGRESS_OK','TASK_BLOCK_WAKE_OK','TASK_BLOCK_RECLAIM_OK','TASK_ELF_VFS_PREEMPT_OK','TASK_ELF_VFS_BLOCK_OK','TASK_ELF_VFS_RECLAIM_OK','TASK LIFECYCLE CYCLES: 1000','TASK LIFECYCLE RESULTS: EXIT 500 FAULT 250 CANCEL 250','TASK_LIFECYCLE_RECLAIM_OK','TASK_QUAL_FAULT_CONTAINMENT_OK','TASK_QUAL_SYSCALL_BOUNDS_OK','ZEROOS_P4_IPC_FIFO_PERMISSION_RECLAIM_OK','ZEROOS_P4_STDIO_SHELL_ISOLATION_OK','ZEROOS_P4_PACKAGE_INTEGRITY_OK','ZEROOS_P4_PRINCIPAL_SERVICE_LIFECYCLE_OK','ZEROOS_P6_ALPHA_SURFACE_ISOLATION_OK','TASK_QUAL_RECLAIM_OK','ELF_NATIVE_SELF_TEST_OK','PREEMPT_SELF_TEST_OK','SMP_DISPATCH_REUSE_SELF_TEST_OK','SMP_UNIFIED_SELF_TEST_OK','NVME_READ_SELF_TEST_OK','FAT32_SELF_TEST_OK','FAT16_SELF_TEST_OK','GPT_SELF_TEST_OK','NTFS_SELF_TEST_OK','EXFAT_SELF_TEST_OK','THREAD_SWITCH_SELF_TEST_OK','SCHED_SELF_TEST_OK','HEAP_SELF_TEST_OK','FRAME_SELF_TEST_OK','ELF_SELF_TEST_OK','ELF_MULTI_SELF_TEST_OK','TERMINAL_SELF_TEST_OK','MOUSE_PACKET_SELF_TEST_OK','DESKTOP_LAYOUT_SELF_TEST_OK','SETTINGS_CODEC_SELF_TEST_OK','COMPOSITOR_CLIP_SELF_TEST_OK','WM_STATE_SELF_TEST_OK','VIRTIO_GPU_BENCHMARK_OK','STORAGE_WRITE_SELF_TEST_OK')
                    $bootOnlyForbidden = @($forbidden) + @('DISK_APP_EXECUTION_SELF_TEST_OK','DISK_APP_RECLAIM_SELF_TEST_OK','APPS_LIVE_TERMINAL_OK')
                    # Markers are complete serial lines, not substrings of other markers.
                    $serialLines = $data -split '\r?\n'
                    $missingNormal = @($required | Where-Object { $serialLines -cnotcontains $_ })
                    $unexpected = @($bootOnlyForbidden | Where-Object { $serialLines -ccontains $_ })
                    if ($missingNormal.Count -or $unexpected.Count -or $data -notmatch ("(?m)^SMP ONLINE CPUS: " + $case.Cpu + "\r?$")) { $reason = "Normal boot invalid: missing=$missingNormal unexpected=$unexpected"; break }
                    try {
                        if ($case.Whpx) { Invoke-ZeroInputTest -Port $qmpPort -Log $log -NormalOnly -VerifyWhpx }
                        else { Invoke-ZeroInputTest -Port $qmpPort -Log $log -NormalOnly -Endurance:$runEndurance }
                    }
                    catch { $reason = 'Normal runtime input: ' + $_.Exception.Message; break }
                    $data = [string](Get-Content -LiteralPath $log -Raw)
                    $serialLines = $data -split '\r?\n'
                    $unexpected = @($forbidden | Where-Object { $serialLines -ccontains $_ })
                    $runtimeOk = (Test-RuntimeSmp $data $case.Cpu $expectedXstateMode)
                    $nvmeOk = (Test-PersistentNvme $data $true)
                    $packageOk = (Test-PackageLifecycle $data)
                    # Run even if another gate fails, so the first cause is
                    # visible instead of a short-circuited generic FAIL.
                    & python tests/check_package_trace.py $log
                    $packageTraceOk = ($LASTEXITCODE -eq 0)
                    & python tests/check_alpha.py $log
                    $alphaTraceOk = ($LASTEXITCODE -eq 0)
                    $pass = ($runtimeOk -and $nvmeOk -and $packageOk -and $packageTraceOk -and $alphaTraceOk -and [regex]::Matches($data,'(?m)^STORAGE_LIVE_STOP_OK\r?$').Count -eq 0 -and [regex]::Matches($data,'(?m)^STORAGE LIVE DMA COMMANDS: [0-9]+\r?$').Count -eq 5 -and $unexpected.Count -eq 0 -and $data -notmatch 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED')
                    foreach ($phase in @('PCI_GPU','STORAGE','SMP','PROCESSES','TERMINAL')) {
                        $pass = ($pass -and [regex]::Matches($data,"(?m)^BOOT PROFILE $phase TSC: [1-9][0-9]*\r?$").Count -eq 1)
                    }
                    $pass = ($pass -and [regex]::Matches($data,'(?m)^BOOT PROFILE TSC HZ: [1-9][0-9]*\r?$').Count -eq 1)
                    if ($runEndurance -and -not $case.Whpx) {
                        $stress=@([regex]::Matches($data,'(?m)^ZEROOS_P2_STRESS TSC=([0-9]+) RATE=([1-9][0-9]*) FREE=([0-9]+) KEYS=([0-9]+) MOUSE=([0-9]+) TASKS=([0-4])\r?$'))
                        $ends=@([regex]::Matches($data,'(?m)^ZEROOS_P2_STRESS_END\r?$'))
                        $stressOk=$stress.Count -ge 33 -and $stress.Count -eq $ends.Count
                        if ($stressOk) {
                            $first=$stress[0];$loaded=$stress[1];$last=$stress[-2];$final=$stress[-1]
                            $guestSeconds=([uint64]$last.Groups[1].Value-[uint64]$loaded.Groups[1].Value)/[double]$loaded.Groups[2].Value
                            $stressOk=($guestSeconds -ge 1800 -and $first.Groups[6].Value -eq '0' -and $final.Groups[6].Value -eq '0' -and
                                $first.Groups[3].Value -eq $final.Groups[3].Value -and $loaded.Groups[3].Value -eq $last.Groups[3].Value)
                        }
                        $guiOpen=@([regex]::Matches($data,'(?m)^ZEROOS_P2_GUI_LOAD_OPEN\r?$'))
                        $guiClose=@([regex]::Matches($data,'(?m)^ZEROOS_P2_GUI_LOAD_CLOSE\r?$'))
                        $guiRows=@([regex]::Matches($data,'(?m)^ZEROOS_P2_GUI_WORKER PHASE=(OPEN|CLOSE) PID=([0-9]+) SLICES=([0-9]+) DATA=([0-9]+)\r?$'))
                        $guiOk=$guiOpen.Count -ge 3 -and $guiOpen.Count -eq $guiClose.Count -and $guiRows.Count -eq (2*$guiOpen.Count*[Math]::Min(3,$case.Cpu))
                        if ($guiOk) {
                            for ($i=0;$i -lt $guiOpen.Count;$i++) {
                                if ($guiOpen[$i].Index -ge $guiClose[$i].Index -or ($i -gt 0 -and $guiClose[$i-1].Index -ge $guiOpen[$i].Index)) {$guiOk=$false;break}
                            }
                        }
                        $pass=$pass -and $stressOk -and $guiOk
                    }
                    $reason = "Normal runtime/profile verification failed; runtime=$runtimeOk nvme=$nvmeOk package=$packageOk packageTrace=$packageTraceOk alphaTrace=$alphaTraceOk unexpected=$unexpected"
                    ("{0} boot={1:F2}s qmp={2:F2}s" -f $name,$bootSeconds,$inputElapsed.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
                    break
                }
                if ([regex]::Matches($data,'(?m)^BOOT_MODE_DIAGNOSTIC\r?$').Count -ne 1 -or $data -notmatch 'BOOT_DIAGNOSTICS_COMPLETE' -or $data -match 'BOOT_MODE_NORMAL') { $reason = 'Wrong diagnostic boot profile'; break }
                try {
                    Invoke-ZeroInputTest -Port $qmpPort -Log $log -BenchmarkOnly:($effectiveMode -eq 'FAST')
                    $inputTimer = [Diagnostics.Stopwatch]::StartNew()
                    while ($inputTimer.Elapsed.TotalSeconds -lt 10) {
                        try { $data = Get-Content -LiteralPath $log -Raw -ErrorAction Stop } catch {}
                        if ($effectiveMode -eq 'FAST' -and $data.Contains('VIRTIO_GPU_BENCHMARK_OK') -and $data.Contains('GPU3D_LIVE_RETURN_OK')) { break }
                        if ($data.Contains('TERMINAL_LIVE_HELP_OK') -and $data.Contains('MOUSE_LIVE_MOVE_OK') -and $data.Contains('MOUSE_LIVE_PRESS_OK') -and $data.Contains('MOUSE_LIVE_RELEASE_OK') -and $data.Contains('APPS_LIVE_RESUME_OK') -and $data.Contains('FILES_LIVE_RESUME_OK') -and $data.Contains('SETTINGS_RETURN_OK') -and $data.Contains('GFX_RETURN_OK') -and $data.Contains('VIRTIO_GPU_2D_STOP_OK') -and $data.Contains('GPU3D_LIVE_RETURN_OK') -and $data.Contains('TASK TABLE EMPTY')) { break }
                        if ($proc.HasExited) { break }
                        Start-Sleep -Milliseconds 100
                    }
                } catch { $reason = 'QMP input test: ' + $_.Exception.Message; break }
                Write-Host ("TIMING {0} boot={1:F2}s qmp={2:F2}s" -f $name,$bootSeconds,$inputElapsed.Elapsed.TotalSeconds)
                ("{0} boot={1:F2}s qmp={2:F2}s" -f $name,$bootSeconds,$inputElapsed.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
                $profileOk = $true
                foreach ($phase in @('PCI_GPU','STORAGE','SMP','PROCESSES','TERMINAL')) {
                    $profileOk = ($profileOk -and [regex]::Matches($data, "(?m)^BOOT PROFILE $phase TSC: [1-9][0-9]*\r?$").Count -eq 1)
                }
                $profileOk = ($profileOk -and [regex]::Matches($data, '(?m)^BOOT PROFILE TSC HZ: [1-9][0-9]*\r?$').Count -eq 1)
                if ($profileOk) {
                    $hz = [double]([regex]::Match($data, '(?m)^BOOT PROFILE TSC HZ: ([1-9][0-9]*)\r?$').Groups[1].Value)
                    foreach ($phase in @('PCI_GPU','STORAGE','SMP','PROCESSES','TERMINAL')) {
                        $ticks = [double]([regex]::Match($data, "(?m)^BOOT PROFILE $phase TSC: ([1-9][0-9]*)\r?$").Groups[1].Value)
                        $line = ('{0} kernel_{1}={2:F2}ms' -f $name,$phase,($ticks * 1000.0 / $hz))
                        Write-Host "BOOT TIMING $line"
                        $line | Add-Content 'logs/test-timing.txt'
                    }
                }
                $missing = @($markers | Where-Object { -not $data.Contains($_) })
                $irqCount = [regex]::Match($data, '(?m)^LAPIC TIMER IRQ COUNT: ([0-9]+)\r?$')
                $online = [regex]::Match($data, '(?m)^SMP ONLINE CPUS: ([0-9]+)\r?$')
                $discovered = [regex]::Match($data, '(?m)^SMP DISCOVERED CPUS: ([0-9]+)\r?$')
                $work = [regex]::Match($data, '(?m)^SMP SHARED WORK: ([0-9]+)\r?$')
                $apIds = @([regex]::Matches($data, '(?m)^SMP AP ONLINE: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $smpOk = ($online.Success -and $discovered.Success -and $work.Success -and [int]$online.Groups[1].Value -eq $case.Cpu -and [int]$discovered.Groups[1].Value -eq $case.Cpu -and [uint64]$work.Groups[1].Value -eq (4096 * $case.Cpu) -and $apIds.Count -eq ($case.Cpu - 1) -and @($apIds | Sort-Object -Unique).Count -eq $apIds.Count)
                $tables = [regex]::Match($data, '(?m)^SMP AP TABLES READY: ([0-9]+)\r?$')
                $tableIds = @([regex]::Matches($data, '(?m)^SMP AP TABLES ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $tablesOk = ($tables.Success -and [int]$tables.Groups[1].Value -eq ($case.Cpu - 1) -and $tableIds.Count -eq $apIds.Count -and (($tableIds | Sort-Object) -join ',') -eq (($apIds | Sort-Object) -join ','))
                $roots = [regex]::Match($data, '(?m)^SMP SHARED ROOT CPUS: ([0-9]+)\r?$')
                $rootIds = @([regex]::Matches($data, '(?m)^SMP SHARED ROOT ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $rootOk = ($roots.Success -and [int]$roots.Groups[1].Value -eq $case.Cpu -and $rootIds.Count -eq $apIds.Count -and (($rootIds | Sort-Object) -join ',') -eq (($apIds | Sort-Object) -join ','))
                $ipiBsp = [regex]::Match($data, '(?m)^SMP IPI BSP RX: ([0-9]+)\r?$')
                $ipiTrips = [regex]::Match($data, '(?m)^SMP IPI ROUNDTRIPS: ([0-9]+)\r?$')
                $ipiTotal = [regex]::Match($data, '(?m)^SMP IPI TOTAL IRQ: ([0-9]+)\r?$')
                $ipiIds = @([regex]::Matches($data, '(?m)^SMP IPI AP ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $ipiOk = ($ipiBsp.Success -and $ipiTrips.Success -and $ipiTotal.Success -and [int]$ipiBsp.Groups[1].Value -eq (3 * $case.Cpu) -and [int]$ipiTrips.Groups[1].Value -eq (3 * ($case.Cpu - 1)) -and [int]$ipiTotal.Groups[1].Value -eq (3 * (2 * $case.Cpu - 1)) -and $ipiIds.Count -eq $apIds.Count -and (($ipiIds | Sort-Object) -join ',') -eq (($apIds | Sort-Object) -join ','))
                $jobs = [regex]::Match($data, '(?m)^SMP DISPATCH JOBS: ([0-9]+)\r?$')
                $sum = [regex]::Match($data, '(?m)^SMP DISPATCH CHECKSUM: ([0-9]+)\r?$')
                $acks = [regex]::Match($data, '(?m)^SMP STOP ACKS: ([0-9]+)\r?$')
                $expectedSums = @{1=4443614265;2=31360324170;4=270428378970}
                $dispatchOk = ($jobs.Success -and $sum.Success -and $acks.Success -and [int]$jobs.Groups[1].Value -eq (3 * $case.Cpu) -and [uint64]$sum.Groups[1].Value -eq $expectedSums[$case.Cpu] -and [int]$acks.Groups[1].Value -eq ($case.Cpu - 1))
                $tlb = [regex]::Match($data, '(?m)^SMP TLB ACK CPUS: ([0-9]+)\r?$')
                $idle = [regex]::Match($data, '(?m)^SMP IDLE AP CPUS: ([0-9]+)\r?$')
                $wake = [regex]::Match($data, '(?m)^SMP WAKE IRQ COUNT: ([0-9]+)\r?$')
                $idleOk = ($tlb.Success -and $idle.Success -and $wake.Success -and [int]$tlb.Groups[1].Value -eq $case.Cpu -and [int]$idle.Groups[1].Value -eq ($case.Cpu - 1) -and [int]$wake.Groups[1].Value -eq (10 * ($case.Cpu - 1)))
                $schedCpus = [regex]::Match($data, '(?m)^SMP SCHED CPUS: ([0-9]+)\r?$')
                $schedThreads = [regex]::Match($data, '(?m)^SMP SCHED THREADS: ([0-9]+)\r?$')
                $schedDispatches = [regex]::Match($data, '(?m)^SMP SCHED DISPATCHES: ([0-9]+)\r?$')
                $schedProbes = [regex]::Match($data, '(?m)^SMP SCHED REGISTER PROBES: ([0-9]+)\r?$')
                $schedIds = @([regex]::Matches($data, '(?m)^SMP SCHED CPU ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $bspId = [regex]::Match($data, '(?m)^SMP BSP APIC ID: ([0-9]+)\r?$')
                $expectedIds = @($apIds) + @($bspId.Groups[1].Value)
                $schedOk = ($bspId.Success -and $schedCpus.Success -and $schedThreads.Success -and $schedDispatches.Success -and $schedProbes.Success -and [int]$schedCpus.Groups[1].Value -eq $case.Cpu -and [int]$schedThreads.Groups[1].Value -eq (3 * $case.Cpu) -and [int]$schedDispatches.Groups[1].Value -eq (8 * $case.Cpu) -and [int]$schedProbes.Groups[1].Value -eq (5 * $case.Cpu) -and $schedIds.Count -eq $case.Cpu -and (($schedIds | Sort-Object) -join ',') -eq (($expectedIds | Sort-Object) -join ','))
                $preCpus = [regex]::Match($data, '(?m)^SMP PREEMPT CPUS: ([0-9]+)\r?$')
                $preIrqs = [regex]::Match($data, '(?m)^SMP PREEMPT IRQS: ([0-9]+)\r?$')
                $preIds = @([regex]::Matches($data, '(?m)^SMP PREEMPT CPU ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $preA = @([regex]::Matches($data, '(?m)^SMP PREEMPT WORK A: ([1-9][0-9]*)\r?$'))
                $preB = @([regex]::Matches($data, '(?m)^SMP PREEMPT WORK B: ([1-9][0-9]*)\r?$'))
                $preOk = ($preCpus.Success -and $preIrqs.Success -and [int]$preCpus.Groups[1].Value -eq $case.Cpu -and [int]$preIrqs.Groups[1].Value -eq (9 * $case.Cpu) -and $preIds.Count -eq $case.Cpu -and (($preIds | Sort-Object) -join ',') -eq (($expectedIds | Sort-Object) -join ',') -and $preA.Count -eq $case.Cpu -and $preB.Count -eq $case.Cpu)
                $migThreads = [regex]::Match($data, '(?m)^SMP MIGRATION THREADS: ([0-9]+)\r?$')
                $migMoved = [regex]::Match($data, '(?m)^SMP MIGRATION MOVED: ([0-9]+)\r?$')
                $migProbes = [regex]::Match($data, '(?m)^SMP MIGRATION PROBES: ([0-9]+)\r?$')
                $migIds = @([regex]::Matches($data, '(?m)^SMP MIGRATION CPU ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $migOk = ($migThreads.Success -and $migMoved.Success -and $migProbes.Success -and [int]$migThreads.Groups[1].Value -eq (2 * $case.Cpu) -and [int]$migMoved.Groups[1].Value -eq (2 * ($case.Cpu - 1)) -and [int]$migProbes.Groups[1].Value -eq (2 * $case.Cpu) -and $migIds.Count -eq $case.Cpu -and (($migIds | Sort-Object) -join ',') -eq (($expectedIds | Sort-Object) -join ','))
                $unifiedOk = $true
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED THREADS: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (2 * $case.Cpu))
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED MOVED: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (2 * ($case.Cpu - 1)))
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED PRIME IRQS: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (3 * $case.Cpu))
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED RESUME IRQS: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (7 * $case.Cpu))
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED HIGH SLICES: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (4 * $case.Cpu))
                $unifiedMatch = [regex]::Match($data, '(?m)^SMP UNIFIED NORMAL SLICES: ([0-9]+)\r?$')
                $unifiedOk = ($unifiedOk -and $unifiedMatch.Success -and [int]$unifiedMatch.Groups[1].Value -eq (2 * $case.Cpu))
                $unifiedIds = @([regex]::Matches($data, '(?m)^SMP UNIFIED CPU ID: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $unifiedOk = ($unifiedOk -and $unifiedIds.Count -eq $case.Cpu -and (($unifiedIds | Sort-Object) -join ',') -eq (($expectedIds | Sort-Object) -join ','))
                $pciDevices = @([regex]::Matches($data, '(?m)^PCI DEVICE ([0-9a-f]{2}:[0-9a-f]{2}\.[0-7]) ID=[0-9a-f]{4}:[0-9a-f]{4} CLASS=([0-9a-f]{6}) HDR=[0-9a-f]{2} CMD=[0-9a-f]{4}\r?$'))
                $pciIds = @($pciDevices | ForEach-Object { $_.Groups[1].Value })
                $pciCount = [regex]::Match($data, '(?m)^PCI DEVICES: ([0-9]+)\r?$')
                $pciMulti = [regex]::Match($data, '(?m)^PCI SECONDARY FUNCTIONS: ([0-9]+)\r?$')
                $pciSecondary = @($pciIds | Where-Object { $_ -notmatch '\.0$' })
                $pciOk = ($pciCount.Success -and $pciMulti.Success -and $pciDevices.Count -ge 3 -and [int]$pciCount.Groups[1].Value -eq $pciDevices.Count -and @($pciIds | Sort-Object -Unique).Count -eq $pciDevices.Count -and $pciSecondary.Count -gt 0 -and [int]$pciMulti.Groups[1].Value -eq $pciSecondary.Count -and @($pciDevices | Where-Object { $_.Groups[1].Value -eq '00:00.0' -and $_.Groups[2].Value -match '^0600' }).Count -eq 1 -and @($pciDevices | Where-Object { $_.Groups[1].Value -eq '00:1f.2' -and $_.Groups[2].Value -eq '010601' }).Count -eq 1)
                $ecamIds = @([regex]::Matches($data, '(?m)^PCI ECAM MATCH ([0-9a-f]{2}:[0-9a-f]{2}\.[0-7])\r?$') | ForEach-Object { $_.Groups[1].Value })
                $ecamCount = [regex]::Match($data, '(?m)^PCI ECAM MATCHED DEVICES: ([0-9]+)\r?$')
                $busZeroIds = @($pciIds | Where-Object { $_ -match '^00:' })
                $ecamOk = ($ecamCount.Success -and [int]$ecamCount.Groups[1].Value -eq $ecamIds.Count -and $ecamIds.Count -eq $busZeroIds.Count -and (($ecamIds | Sort-Object) -join ',') -eq (($busZeroIds | Sort-Object) -join ',') -and $data -match '(?m)^PCI ECAM AHCI EXT 100: [0-9a-f]{8}\r?$' -and $data -match '(?m)^PCI ECAM AHCI EXT FFC: [0-9a-f]{8}\r?$')
                $ahciPi = [regex]::Match($data, '(?m)^AHCI PI: ([0-9a-f]{8})\r?$')
                $ahciPorts = @([regex]::Matches($data, '(?m)^AHCI PORT ([0-5]) SIG=[0-9a-f]{8} SSTS=[0-9a-f]{8}\r?$') | ForEach-Object { [int]$_.Groups[1].Value })
                $ahciCount = [regex]::Match($data, '(?m)^AHCI PORTS IMPLEMENTED: ([1-6])\r?$')
                $ahciBar = [regex]::Match($data, '(?m)^AHCI MMIO BASE: ([0-9a-f]{16})\r?$')
                $pciBar = [regex]::Match($data, '(?m)^PCI BAR 00:1f\.2 INDEX=5 TYPE=MEM32 BASE=([0-9a-f]{16})\r?$')
                $mmioOk = $false
                if ($ahciPi.Success -and $ahciCount.Success -and $ahciBar.Success -and $pciBar.Success) {
                    $mask = [Convert]::ToUInt32($ahciPi.Groups[1].Value,16)
                    $expected = @(0..5 | Where-Object { ($mask -band (1 -shl $_)) -ne 0 })
                    $mmioOk = ($mask -gt 0 -and $mask -le 63 -and $ahciBar.Groups[1].Value -eq $pciBar.Groups[1].Value -and $ahciPorts.Count -eq [int]$ahciCount.Groups[1].Value -and ($ahciPorts -join ',') -eq ($expected -join ',') -and $data -match '(?m)^AHCI VS: 0001[0-9a-f]{4}\r?$')
                }
                $identifySectors = [regex]::Match($data, '(?m)^AHCI IDENTIFY SECTORS: ([1-9][0-9]*)\r?$')
                $identifyBytes = [regex]::Match($data, '(?m)^AHCI IDENTIFY SECTOR BYTES: ([1-9][0-9]*)\r?$')
                $identifyCapacity = [regex]::Match($data, '(?m)^AHCI IDENTIFY CAPACITY BYTES: ([1-9][0-9]*)\r?$')
                $identifyOk = ($identifySectors.Success -and $identifyBytes.Success -and $identifyCapacity.Success -and $data -match '(?m)^AHCI IDENTIFY MODEL: [ -~]+\r?$' -and $data -match '(?m)^AHCI IDENTIFY PRDBC: 512\r?$' -and $data -match '(?m)^AHCI IDENTIFY LBA48: [01]\r?$')
                if ($identifyOk) {
                    $identifyOk = ([decimal]$identifyBytes.Groups[1].Value -ge 512 -and ([decimal]$identifySectors.Groups[1].Value * [decimal]$identifyBytes.Groups[1].Value) -eq [decimal]$identifyCapacity.Groups[1].Value)
                }
                $readRows = @([regex]::Matches($data, '(?m)^AHCI READ LBA: [^\r\n]+') | ForEach-Object { $_.Value })
                $readExpected = @('AHCI READ LBA: 7 COUNT: 1 PRDBC: 512 FNV32: 3265553861','AHCI READ LBA: 23 COUNT: 2 PRDBC: 1024 FNV32: 3274928325','AHCI READ LBA: 7 COUNT: 1 PRDBC: 512 FNV32: 3265553861')
                $readOk = (($readRows -join '|') -ceq ($readExpected -join '|') -and $data -match '(?m)^AHCI READ TOTAL BYTES: 2048\r?$')
                $blockOk = ($data -match '(?m)^BLOCK REJECTED REQUESTS: 9\r?$' -and $data -match '(?m)^BLOCK BACKEND READ COMMANDS: 6\r?$' -and $data -match '(?m)^BLOCK DELIVERED BYTES: 2616\r?$')
                $damageMatch = [regex]::Match($data, '(?m)^COMPOSITOR DAMAGE PIXELS: ([1-9][0-9]*)\r?$')
                $screenMatch = [regex]::Match($data, '(?m)^COMPOSITOR SCREEN PIXELS: ([1-9][0-9]*)\r?$')
                $gpuBytes = [regex]::Matches($data, '(?m)^VIRTIO GPU UPDATE BYTES: ([1-9][0-9]*)\r?$')
                $gpuTicks = [regex]::Matches($data, '(?m)^VIRTIO GPU UPDATE TSC: ([1-9][0-9]*)\r?$')
                $gpuTransferOk = ($gpuBytes.Count -ge 5 -and $gpuTicks.Count -eq $gpuBytes.Count)
                foreach ($m in $gpuBytes) { if ([uint64]$m.Groups[1].Value -gt 4096000) { $gpuTransferOk = $false } }
                $gpuTransferOk = ($gpuTransferOk -and $data -match '(?m)^VIRTIO GPU UPDATE BYTES: 185600\r?$')
                $benchOk = ($data -match '(?m)^GPU BENCH SAMPLES PER MODE: 8\r?$' -and $data -match '(?m)^GPU BENCH TSC HZ: [1-9][0-9]*\r?$')
                foreach ($mode in @('FULL','PARTIAL')) {
                    $samples = [regex]::Matches($data, "(?m)^GPU BENCH $mode TSC: ([1-9][0-9]*)\r?$")
                    [uint64]$total = 0
                    foreach ($sample in $samples) { $total += [uint64]$sample.Groups[1].Value }
                    $expected = if ($mode -eq 'FULL') {32768000} else {1484800}
                    $benchOk = ($benchOk -and $samples.Count -eq 8 -and $data -match "(?m)^GPU BENCH $mode TOTAL TSC: $total\r?$" -and $data -match "(?m)^GPU BENCH $mode BYTES: $expected\r?$")
                }
                $spinHashes = @([regex]::Matches($data,'(?m)^GPU3D SPIN RGB FNV32: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $spinTicks = @([regex]::Matches($data,'(?m)^GPU3D SPIN FRAME TSC: ([1-9][0-9]*)\r?$') | ForEach-Object { [uint64]$_.Groups[1].Value })
                [uint64]$spinTotal = 0
                foreach ($tick in $spinTicks) { $spinTotal += $tick }
                $spinHz = [regex]::Match($data,'(?m)^GPU3D SPIN TSC HZ: ([1-9][0-9]*)\r?$')
                $spinFps = [regex]::Match($data,'(?m)^GPU3D SPIN FPS MILLI: ([0-9]+)\r?$')
                $spinOk = (($spinHashes -join ',') -ceq '313432413,1571631936,1877846077,3541966083,3907738321,1765578720,3036058081,1077044853' -and $spinTicks.Count -eq 8 -and $spinTotal -gt 0 -and $spinHz.Success -and $spinFps.Success -and $data -match '(?m)^GPU3D SPIN FRAMES: 8\r?$' -and $data -match "(?m)^GPU3D SPIN TOTAL TSC: $spinTotal\r?$")
                if ($spinOk) { $spinOk = ([decimal]$spinFps.Groups[1].Value -eq [decimal]::Floor(([decimal]$spinHz.Groups[1].Value * 8000) / [decimal]$spinTotal)) }
                $benchOk = ($benchOk -and $spinOk)
                $compositorOk = ($benchOk -and $gpuTransferOk -and $damageMatch.Success -and $screenMatch.Success -and [uint64]$damageMatch.Groups[1].Value -lt [uint64]$screenMatch.Groups[1].Value)
                $appRows = @([regex]::Matches($data, '(?m)^APPS LIVE LAUNCHES: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $appsOk = (($appRows -join ',') -ceq '1,2' -and [regex]::Matches($data,'(?m)^Hello from NVMe FAT16!\r?$').Count -eq 3 -and [regex]::Matches($data,'(?m)^APPS_LIVE_RECLAIM_OK\r?$').Count -eq 2)
                # Expected fault and deadline injection must be ordered
                # before the fresh real split read and old filesystem checks.
                $recoveryOk=$true
                $last=-1
                foreach ($pattern in @(
                    'ZEROOS_P3_NVME_ERROR SC=128 CID=1',
                    'ZEROOS_P3_NVME_RECOVERY_STOP ERROR',
                    'ZEROOS_P3_NVME_AFTER_ERROR_READ_OK CID=1',
                    'NVME COMMAND TIMEOUT',
                    'ZEROOS_P3_NVME_DEADLINE_MS: ([0-9]+)',
                    'ZEROOS_P3_NVME_RECOVERY_STOP DEADLINE',
                    'ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1'
                )) {
                    $rows=@([regex]::Matches($data,('(?m)^'+$pattern+'\r?$')))
                    if ($rows.Count -ne 1 -or $rows[0].Index -le $last) {$recoveryOk=$false;break}
                    if ($pattern.StartsWith('ZEROOS_P3_NVME_DEADLINE_MS') -and [uint64]$rows[0].Groups[1].Value -lt 3000) {$recoveryOk=$false;break}
                    $last=$rows[0].Index
                }
                $splitOk=([regex]::Matches($data,'(?m)^ZEROOS_P3_NVME_SPLIT_OK CID=1 HEAD=1\r?$').Count -eq 1)
                $storageOk = ((Test-PersistentNvme $data $false) -and [regex]::Matches($data,'(?m)^STORAGE_LIVE_STOP_OK\r?$').Count -eq 6 -and [regex]::Matches($data,'(?m)^STORAGE LIVE DMA COMMANDS: [0-9]+\r?$').Count -eq 14)
                $writeRows = @([regex]::Matches($data,'(?m)^STORAGE LIVE DMA COMMANDS: ([0-9]+)\r?$') | ForEach-Object { $_.Groups[1].Value })
                $writeOk = ($writeRows.Count -eq 14 -and $writeRows[0] -eq '72' -and $writeRows[1] -eq '70' -and $data -notmatch 'STORAGE_WRITE_SELF_TEST_FAILED|FILE_SAVE_SELF_TEST_FAILED|SETTINGS_OPERATION_FAILED|SETTINGS_SELF_TEST_FAILED')
                if ($effectiveMode -eq 'FAST') {
                $pass = ((Test-RuntimeSmp $data $case.Cpu $expectedXstateMode) -and $profileOk -and $splitOk -and $recoveryOk -and $benchOk -and $blockOk -and $readOk -and $identifyOk -and $mmioOk -and $ecamOk -and $pciOk -and $unifiedOk -and $migOk -and $preOk -and $schedOk -and $idleOk -and $ipiOk -and $rootOk -and $tablesOk -and $dispatchOk -and $smpOk -and $missing.Count -eq 0 -and $irqCount.Success -and [uint64]$irqCount.Groups[1].Value -ge 4 -and [uint64]$irqCount.Groups[1].Value -le 7 -and $data -notmatch 'ZEROOS PANIC|STACK_SELF_TEST_FAILED|PMM_SELF_TEST_FAILED|CPU_SELF_TEST_FAILED|VMM_SELF_TEST_FAILED|LAPIC_SELF_TEST_FAILED|FRAME_SELF_TEST_FAILED|HEAP_SELF_TEST_FAILED|THREAD_SELF_TEST_FAILED|SCHED_SELF_TEST_FAILED|PREEMPT_SELF_TEST_FAILED|SMP_SELF_TEST_FAILED|SMP_DISCOVERY_FAILED|SMP SCHED TEST FAILED|SMP PREEMPT TEST FAILED|SMP MIGRATION TEST FAILED|SMP UNIFIED TEST FAILED|USER_SELF_TEST_FAILED|PROCESS_SELF_TEST_FAILED|PROCESS_FAULT_SELF_TEST_FAILED|ELF_SELF_TEST_FAILED|ELF_MULTI_SELF_TEST_FAILED|ELF_NATIVE_SELF_TEST_FAILED|PCI_SELF_TEST_FAILED|PCI_ECAM_SELF_TEST_FAILED|MMIO_SELF_TEST_FAILED|AHCI_IDENTIFY_SELF_TEST_FAILED|AHCI_READ_SELF_TEST_FAILED|NVME_SELF_TEST_FAILED|FAT16_SELF_TEST_FAILED|DISK_APP_SELF_TEST_FAILED|DISK_APP_READ_SELF_TEST_FAILED|FILES_SELF_TEST_FAILED|APPS_SELF_TEST_FAILED|COMPOSITOR_SELF_TEST_FAILED|WM_SELF_TEST_FAILED|DESKTOP_SELF_TEST_FAILED|MOUSE_SELF_TEST_FAILED|TERMINAL_SELF_TEST_FAILED|CPU_FATAL|VIRTIO GPU [^\r\n]*FAILED')
                } else {
                $pass = ((Test-RuntimeSmp $data $case.Cpu $expectedXstateMode) -and $profileOk -and $splitOk -and $recoveryOk -and $writeOk -and $storageOk -and $appsOk -and $compositorOk -and $blockOk -and $readOk -and $identifyOk -and $mmioOk -and $ecamOk -and $pciOk -and $unifiedOk -and $migOk -and $preOk -and $schedOk -and $idleOk -and $ipiOk -and $rootOk -and $tablesOk -and $dispatchOk -and $smpOk -and $missing.Count -eq 0 -and $irqCount.Success -and [uint64]$irqCount.Groups[1].Value -ge 4 -and [uint64]$irqCount.Groups[1].Value -le 7 -and $data -notmatch 'ZEROOS PANIC|STACK_SELF_TEST_FAILED|PMM_SELF_TEST_FAILED|CPU_SELF_TEST_FAILED|VMM_SELF_TEST_FAILED|LAPIC_SELF_TEST_FAILED|FRAME_SELF_TEST_FAILED|HEAP_SELF_TEST_FAILED|THREAD_SELF_TEST_FAILED|SCHED_SELF_TEST_FAILED|PREEMPT_SELF_TEST_FAILED|SMP_SELF_TEST_FAILED|SMP_DISCOVERY_FAILED|SMP SCHED TEST FAILED|SMP PREEMPT TEST FAILED|SMP MIGRATION TEST FAILED|SMP UNIFIED TEST FAILED|USER_SELF_TEST_FAILED|PROCESS_SELF_TEST_FAILED|PROCESS_FAULT_SELF_TEST_FAILED|ELF_SELF_TEST_FAILED|ELF_MULTI_SELF_TEST_FAILED|ELF_NATIVE_SELF_TEST_FAILED|PCI_SELF_TEST_FAILED|PCI_ECAM_SELF_TEST_FAILED|MMIO_SELF_TEST_FAILED|AHCI_IDENTIFY_SELF_TEST_FAILED|AHCI_READ_SELF_TEST_FAILED|NVME_SELF_TEST_FAILED|FAT16_SELF_TEST_FAILED|DISK_APP_SELF_TEST_FAILED|DISK_APP_READ_SELF_TEST_FAILED|FILES_SELF_TEST_FAILED|APPS_SELF_TEST_FAILED|COMPOSITOR_SELF_TEST_FAILED|WM_SELF_TEST_FAILED|DESKTOP_SELF_TEST_FAILED|MOUSE_SELF_TEST_FAILED|TERMINAL_SELF_TEST_FAILED|CPU_FATAL')
                }
                if (-not $pass) {
                    $reason = "Kernel ready but validation failed; boot profile valid: $profileOk; missing markers: $($missing -join ', '); storage valid: $storageOk; recovery valid: $recoveryOk; write valid: $writeOk; PCI valid: $pciOk; ECAM valid: $ecamOk; MMIO valid: $mmioOk; AHCI IDENTIFY valid: $identifyOk; AHCI read valid: $readOk; block valid: $blockOk; SMP valid: $smpOk; dispatch valid: $dispatchOk; AP tables valid: $tablesOk; shared root valid: $rootOk; IPI valid: $ipiOk; idle/TLB valid: $idleOk; SMP scheduler valid: $schedOk; SMP preemption valid: $preOk; SMP migration valid: $migOk; unified valid: $unifiedOk; timer IRQ count: $($irqCount.Groups[1].Value)"
                }
                break
            }
            if ($data -and $data -match 'ZEROOS PANIC|STACK_SELF_TEST_FAILED|PMM_SELF_TEST_FAILED|CPU_SELF_TEST_FAILED|VMM_SELF_TEST_FAILED|LAPIC_SELF_TEST_FAILED|FRAME_SELF_TEST_FAILED|HEAP_SELF_TEST_FAILED|THREAD_SELF_TEST_FAILED|SCHED_SELF_TEST_FAILED|PREEMPT_SELF_TEST_FAILED|SMP_SELF_TEST_FAILED|SMP_DISCOVERY_FAILED|SMP SCHED TEST FAILED|SMP PREEMPT TEST FAILED|SMP MIGRATION TEST FAILED|SMP UNIFIED TEST FAILED|USER_SELF_TEST_FAILED|PROCESS_SELF_TEST_FAILED|PROCESS_FAULT_SELF_TEST_FAILED|ELF_SELF_TEST_FAILED|ELF_MULTI_SELF_TEST_FAILED|ELF_NATIVE_SELF_TEST_FAILED|PCI_SELF_TEST_FAILED|PCI_ECAM_SELF_TEST_FAILED|MMIO_SELF_TEST_FAILED|AHCI_IDENTIFY_SELF_TEST_FAILED|AHCI_READ_SELF_TEST_FAILED|NVME_SELF_TEST_FAILED|FAT16_SELF_TEST_FAILED|DISK_APP_SELF_TEST_FAILED|DISK_APP_READ_SELF_TEST_FAILED|FILES_SELF_TEST_FAILED|APPS_SELF_TEST_FAILED|COMPOSITOR_SELF_TEST_FAILED|WM_SELF_TEST_FAILED|DESKTOP_SELF_TEST_FAILED|MOUSE_SELF_TEST_FAILED|TERMINAL_SELF_TEST_FAILED|CPU_FATAL') { $reason = 'Kernel self-test failed; see serial log'; break }
            if ($proc.HasExited) { $reason = "QEMU exited: $($proc.ExitCode)"; break }
            Start-Sleep -Milliseconds $bootPollMs
        }
    } finally {
        if ($null -ne $proc) {
            if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
            $proc.WaitForExit()
            if (Test-Path -LiteralPath "logs/$name.xstate.log") {
                try {
                    $trace = Get-Content -LiteralPath "logs/$name.xstate.log" -Raw -ErrorAction Stop
                    if ([string]::IsNullOrEmpty($trace)) { $trace = '<empty>' }
                    Write-Host ("$name XSAVE BSP TRACE: " + $trace.Trim())
                } catch {
                    if ($pass) { $reason = 'XSAVE trace read failed: ' + $_.Exception.Message }
                    $pass = $false
                    Write-Host ("$name XSAVE trace read failed: " + $_.Exception.Message)
                }
            }
            $proc.Dispose()
        }
        try {
            if ($case.Normal) {
                if (-not $packageBacking -or (Get-FileHash -LiteralPath $packageBacking -Algorithm SHA256).Hash -cne $packagePin) {throw 'Package backing changed or missing'}
                Write-Host "$name P4_PACKAGE_BACKING_SHA256_OK $packagePin"
                "package_backing_sha256=$packagePin" | Set-Content "logs/$name.package-integrity.txt"
            }
            $fixtureHash = (Get-FileHash -LiteralPath 'fixtures/nvme-ext2-test.img' -Algorithm SHA256).Hash
            $backingHash = (Get-FileHash -LiteralPath "$($flash.Folder)/nvme-ext2-test.img" -Algorithm SHA256).Hash
            if ($fixtureHash -ne $backingHash) { $integrityOk = $false; $pass = $false; $reason = 'NVMe backing image was modified' }
            else { Write-Host "$name NVME_BACKING_SHA256_OK $backingHash" }
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $pin.fixtures.$fixture -or ($fixture -ne 'nvme-test.img' -and (Get-FileHash -LiteralPath "$($flash.Folder)/$fixture" -Algorithm SHA256).Hash -ne $pin.fixtures.$fixture)) { $integrityOk=$false; $pass=$false; $reason="Protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $efiHash -or (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $efiHash) { $integrityOk=$false; $pass=$false; $reason='EFI changed between boot profiles' }
        } catch { $integrityOk = $false; $pass = $false; $reason = 'NVMe backing image verification failed: ' + $_.Exception.Message }
        Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue
    }
    if ($case.Normal -and (Test-Path -LiteralPath $err) -and (Get-Item -LiteralPath $err).Length -ne 0) { if ($pass) { $reason="Normal QEMU stderr is not empty" }; $pass=$false }
    ("{0} total={1:F2}s" -f $name,$caseTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
    $status = if ($pass) { 'PASS' } else { 'FAIL' }
    if ($case.Whpx) {
        $detail = if ($pass) { 'Normal runtime and QMP accelerator verified' } else { $reason }
        $whpxStatus = $status
        if (-not $pass -and $integrityOk -and (Test-Path -LiteralPath $err)) {
            $errorText = [string](Get-Content -LiteralPath $err -Raw)
            if ($reason -match '^QEMU exited:' -and $errorText -match '(?i)WHPX is not available|WHPX: No accelerator found|failed to initialize whpx|WHPX: Failed to initialize|Windows Hypervisor Platform is not available') {
                $whpxStatus = 'INIT_FAILED'
            }
        }
        @("status=$whpxStatus",'accelerator=whpx','ram_mib=512','vcpu=2',"reason=$detail", "integrity_ok=$integrityOk") | Set-Content $whpxReport
        Write-Host "WHPX $whpxStatus ($detail)"
        # Storage/EFI integrity is mandatory even for optional accelerators.
        if (-not $integrityOk) { $results += "$name FAIL ($log)" }
    } else {
        $results += "$name $status ($log)"
        Write-Host $results[-1]
    }
    if (-not $pass) {
        Write-Host "Failure: $reason"
        if (Test-Path -LiteralPath $err) { Get-Content -LiteralPath $err | ForEach-Object { Write-Host $_ } }
    }
}
$results | Set-Content 'logs/results.txt'
('matrix_total={0:F2}s' -f $smokeTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
# Keep all six prior profiles and their result rows; persistence has its own
# explicit report and cannot convert a failed or reduced matrix into a PASS.
$persistenceStatus='SKIPPED'
$binaryPersistenceStatus='SKIPPED'
Remove-Item -LiteralPath 'logs/persistence-binary-result.txt' -ErrorAction SilentlyContinue
foreach ($phase in @('write','read')){foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')){Remove-Item -LiteralPath "logs/persistence-binary-$phase.$suffix" -ErrorAction SilentlyContinue}}
if ($effectiveMode -eq 'FULL' -and @($results | Where-Object { $_ -match ' FAIL ' }).Count -eq 0) {
    try { Invoke-ZeroPersistenceTest $pair $pin $efiHash $Timeout; $persistenceStatus='PASS' }
    catch { $persistenceStatus='FAIL'; Write-Host ('PERSISTENCE FAIL: '+$_.Exception.Message) }
}
"persistence=$persistenceStatus" | Add-Content 'logs/test-mode.txt'
Write-Host "PERSISTENCE $persistenceStatus"
if ($effectiveMode -eq 'FULL' -and $persistenceStatus -eq 'PASS'){
    try {Invoke-ZeroPersistenceTest $pair $pin $efiHash $Timeout -Binary;$binaryPersistenceStatus='PASS'}
    catch {$binaryPersistenceStatus='FAIL';Write-Host ('BINARY PERSISTENCE FAIL: '+$_.Exception.Message)}
}
"binary_persistence=$binaryPersistenceStatus" | Add-Content 'logs/test-mode.txt'
Write-Host "BINARY PERSISTENCE $binaryPersistenceStatus"
$batchPersistenceStatus='SKIPPED'
Remove-Item -LiteralPath 'logs/persistence-batch-result.txt' -ErrorAction SilentlyContinue
foreach ($phase in @('write','update','read')){foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')){Remove-Item -LiteralPath "logs/persistence-batch-$phase.$suffix" -ErrorAction SilentlyContinue}}
if ($effectiveMode -eq 'FULL' -and $binaryPersistenceStatus -eq 'PASS'){
    try {Invoke-ZeroPersistenceTest $pair $pin $efiHash $Timeout -Batch;$batchPersistenceStatus='PASS'}
    catch {$batchPersistenceStatus='FAIL';Write-Host ('BATCH PERSISTENCE FAIL: '+$_.Exception.Message)}
}
"batch_persistence=$batchPersistenceStatus" | Add-Content 'logs/test-mode.txt'
Write-Host "BATCH PERSISTENCE $batchPersistenceStatus"
if ($QualificationShard -eq 'Matrix'){
    if ($results.Count -ne 6 -or @($results|Where-Object {$_ -notmatch ' PASS '}).Count -ne 0 -or $persistenceStatus -ne 'PASS' -or $binaryPersistenceStatus -ne 'PASS' -or $batchPersistenceStatus -ne 'PASS'){throw 'Matrix/persistence shard failed'}
    'recovery=DEFERRED_SHARD' | Add-Content 'logs/test-mode.txt'
    ("smoke_total={0:F2}s" -f $smokeTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
    'shard_status=PASS' | Add-Content 'logs/test-mode.txt'
    return
}
$recoveryStatus='SKIPPED'
foreach ($case in @('recovery-binary','recovery-binary-reject','recovery-binary-old','recovery-binary-new','recovery-binary-header','recovery-binary-data','recovery-sector','recovery-sector-old','recovery-sector-new','recovery-sector-reject','recovery-workspace-old','recovery-workspace','recovery-workspace-new','recovery-workspace-reject','recovery-workspace-user')){
    Remove-Item -LiteralPath "logs/$case-result.txt" -ErrorAction SilentlyContinue
    foreach ($phase in @('cut','recover','reject')){foreach ($suffix in @('serial.log','stderr.log','stdout.log','xstate.log')){Remove-Item -LiteralPath "logs/$case-$phase.$suffix" -ErrorAction SilentlyContinue}}
}
if ($effectiveMode -eq 'FULL' -and $persistenceStatus -eq 'PASS') {
    try {
        # Shared lane definitions above; no cases are duplicated or omitted.
        # Same-runner parallelism remains experimental: it caused a real IRQ
        # qualification failure. No automatic fallback/retry or relaxed IRQ gate.
        $parallel=$env:ZEROOS_EXPERIMENTAL_PARALLEL_RECOVERY -eq '1' -and [Environment]::ProcessorCount -ge 4 -and -not $runEndurance -and $env:ZEROOS_SERIAL_RECOVERY -ne '1'
        $recoveryClock=[Diagnostics.Stopwatch]::StartNew()
        if ($parallel){
            'recovery_lanes=2' | Add-Content 'logs/test-mode.txt'
            $jobs=@()
            try {
                $pinText=$pin|ConvertTo-Json -Depth 10 -Compress
                $index=0
                foreach ($lane in @($lane1,$lane2)){
                    $index++
                    $jobs+=Start-Job -ArgumentList $PSScriptRoot,$pair,$pinText,$efiHash,$Timeout,$index,($lane.ToString()) -ScriptBlock {
                        param($root,$pair,$pinText,$efiHash,$Timeout,$index,$laneText)
                        $ErrorActionPreference='Stop';Set-Location -LiteralPath $root
                        $env:ZEROOS_RECOVERY_PORT_LANE=[string]$index
                        . "$root/firmware.ps1";. "$root/qmp-input.ps1";. "$root/persistence.ps1"
                        $pin=$pinText|ConvertFrom-Json
                        & ([scriptblock]::Create($laneText)) $pair $pin $efiHash $Timeout
                    }
                }
                $jobs | Wait-Job | Out-Null
                foreach ($job in $jobs){Receive-Job -Job $job -ErrorAction Continue}
                if (@($jobs|Where-Object {$_.State -ne 'Completed' -or $_.ChildJobs[0].Error.Count -ne 0}).Count -ne 0){throw 'Parallel recovery lane failed'}
            }finally{
                # Do not cancel another live lane on an ordinary case failure;
                # it must complete its own QEMU/temporary-disk cleanup.
                if ($jobs.Count){$jobs|Wait-Job|Out-Null;$jobs|Remove-Job -ErrorAction SilentlyContinue}
            }
        }else{
            'recovery_lanes=1' | Add-Content 'logs/test-mode.txt'
            & $lane1 $pair $pin $efiHash $Timeout
            & $lane2 $pair $pin $efiHash $Timeout
        }
        foreach ($case in @('recovery-1','recovery-3','recovery','recovery-10','recovery-repeat','recovery-reject','recovery-binary','recovery-binary-reject','recovery-binary-old','recovery-binary-new','recovery-binary-header','recovery-binary-data','recovery-sector','recovery-sector-old','recovery-sector-new','recovery-sector-reject','recovery-workspace-old','recovery-workspace','recovery-workspace-new','recovery-workspace-reject','recovery-workspace-user')){
            if ((Get-Content -LiteralPath "logs/$case-result.txt") -notcontains 'final_status=PASS'){throw "Recovery $case not PASS"}
        }
        ("recovery_wall={0:F2}s" -f $recoveryClock.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
        $recoveryStatus='PASS'
    }
    catch { $recoveryStatus='FAIL'; Write-Host ('RECOVERY FAIL: '+$_.Exception.Message) }
}
$desktopDocumentStatus='SKIPPED'
if ($effectiveMode -eq 'FULL' -and $recoveryStatus -eq 'PASS') {
    try {Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout;Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout old;Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout new;Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files;Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-old;Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout files-new;foreach($homeCase in @('home','home-doc','home-files','home-reject')){Invoke-ZeroDesktopPersistence $pair $pin $efiHash $Timeout $homeCase}; 'desktop_home=PASS' | Add-Content 'logs/test-mode.txt';$desktopDocumentStatus='PASS';'desktop_files=PASS' | Add-Content 'logs/test-mode.txt'}
    catch {$desktopDocumentStatus='FAIL';Write-Host ('DESKTOP DOCUMENT FAIL: '+$_.Exception.Message)}
}
"desktop_document=$desktopDocumentStatus" | Add-Content 'logs/test-mode.txt'
"recovery=$recoveryStatus" | Add-Content 'logs/test-mode.txt'
Write-Host "RECOVERY $recoveryStatus"
("smoke_total={0:F2}s" -f $smokeTimer.Elapsed.TotalSeconds) | Add-Content 'logs/test-timing.txt'
Write-Host ("SMOKE TOTAL: {0:F2}s" -f $smokeTimer.Elapsed.TotalSeconds)
if (@($results | Where-Object { $_ -match ' FAIL ' }).Count -gt 0 -or ($effectiveMode -eq 'FULL' -and $persistenceStatus -ne 'PASS') -or ($effectiveMode -eq 'FULL' -and $recoveryStatus -ne 'PASS') -or ($effectiveMode -eq 'FULL' -and $binaryPersistenceStatus -ne 'PASS') -or ($effectiveMode -eq 'FULL' -and $batchPersistenceStatus -ne 'PASS') -or ($effectiveMode -eq 'FULL' -and $desktopDocumentStatus -ne 'PASS')) { throw 'Smoke test failed. See logs/.' }
