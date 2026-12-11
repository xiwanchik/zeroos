# QEMU monitor is loopback-only, used solely for simulated guest input.
# Use an auto-reset high-resolution waitable timer for key gaps and optional fast marker polling.
# No global timer-period adjustment, busy-spin, guest or QMP changes.
function New-ZeroQmpKeyTimer {
    if (-not ('ZeroOS.QmpKeyTimer' -as [type])) {
        Add-Type -ErrorAction Stop -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
namespace ZeroOS {
    public sealed class QmpKeyTimer : IDisposable {
        [DllImport("kernel32.dll", EntryPoint="CreateWaitableTimerExW", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
        private static extern SafeWaitHandle CreateTimer(IntPtr attributes, string name, uint flags, uint access);
        [DllImport("kernel32.dll", SetLastError=true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool SetWaitableTimer(SafeWaitHandle timer, ref long due, int period, IntPtr callback, IntPtr arg, [MarshalAs(UnmanagedType.Bool)] bool resume);
        [DllImport("kernel32.dll", SetLastError=true)]
        private static extern uint WaitForSingleObject(SafeWaitHandle timer, uint milliseconds);
        private readonly SafeWaitHandle timer;
        public QmpKeyTimer() {
            // CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, SYNCHRONIZE | TIMER_MODIFY_STATE.
            timer = CreateTimer(IntPtr.Zero, null, 2u, 0x00100002u);
            if (timer.IsInvalid) {
                int error = Marshal.GetLastWin32Error();
                timer.Dispose();
                throw new Win32Exception(error);
            }
        }
        public void Wait(int milliseconds) {
            if (milliseconds <= 0 || milliseconds > 120) throw new ArgumentOutOfRangeException("milliseconds");
            long start = Stopwatch.GetTimestamp();
            double remaining = milliseconds;
            do {
                // Relative timeout in negative 100 ns units; one-shot, no APC.
                long due = -(long)Math.Ceiling(remaining * 10000.0);
                if (!SetWaitableTimer(timer, ref due, 0, IntPtr.Zero, IntPtr.Zero, false))
                    throw new Win32Exception(Marshal.GetLastWin32Error());
                uint result = WaitForSingleObject(timer, 5000u);
                if (result != 0u) {
                    if (result == 0xffffffffu) throw new Win32Exception(Marshal.GetLastWin32Error());
                    throw new InvalidOperationException("QMP key timer wait failed: " + result);
                }
                remaining = milliseconds - (Stopwatch.GetTimestamp() - start) * 1000.0 / Stopwatch.Frequency;
            } while (remaining > 0);
        }
        public void Dispose() { timer.Dispose(); }
    }
}
'@
    }
    return [ZeroOS.QmpKeyTimer]::new()
}
function Invoke-ZeroInputTest([int]$Port, [string]$Log, [switch]$BenchmarkOnly, [switch]$NormalOnly, [switch]$VerifyWhpx, [switch]$Endurance, [ValidateSet("write","update","read","cut","recover","recut","reject")][string]$PersistencePhase,[int]$RecoveryCutWrites=5,[switch]$BinaryPersistence,[switch]$BinaryIntent,[switch]$SectorJournal,[switch]$BatchPersistence,[switch]$WorkspaceJournal,[switch]$WorkspaceUser,[switch]$DesktopPersistence,[ValidateSet("none","old","new","files","files-old","files-new","home","home-doc","home-files","home-reject")][string]$DesktopCut="none") {
    # Real PS/2 input remains mandatory. Preserve baseline pacing for
    # endurance/explicit comparisons and slow pacing for troubleshooting.
    $keyHold = 7; $keyGap = 10
    if ($env:ZEROOS_QMP_SPEED1_KEYS -eq '1') { $keyHold = 7; $keyGap = 12 }
    if ($env:ZEROOS_QMP_PREVIOUS_KEYS -eq '1') { $keyHold = 7; $keyGap = 15 }
    if ($env:ZEROOS_QMP_SAFE_KEYS -eq '1') { $keyHold = 15; $keyGap = 30 }
    if ($Endurance -or $env:ZEROOS_QMP_BASELINE_KEYS -eq '1') { $keyHold = 30; $keyGap = 60 }
    if ($env:ZEROOS_QMP_SLOW_KEYS -eq '1') { $keyHold = 50; $keyGap = 120 }
    Write-Host "QMP INPUT PACING hold=${keyHold}ms interval=${keyGap}ms"
    $pollMs = if ($env:ZEROOS_SLOW_POLL -eq '1') { 100 } elseif ($Endurance -or $BenchmarkOnly -or $VerifyWhpx -or $env:ZEROOS_QMP_PREVIOUS_POLL -eq '1' -or $keyGap -ge 30) { 20 } else { 10 }
    $waitStats = @{Calls=0;Polls=0;Reads=0;Milliseconds=0.0}
    # Per-VM append-only snapshot, reused between marker waits.
    $waitCache = @{Length=-1;Stamp=-1;Data=''}
    $waitInfo = [System.IO.FileInfo]::new($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Log))
    $keyStats = @{Calls=0;RpcMs=0.0;SleepMs=0.0}
    $client = [System.Net.Sockets.TcpClient]::new()
    $keyWait = $null
    $keyTimerMode = 'legacy_sleep'
    try {
        # Preserve qualified baseline/slow/endurance and benchmark-only timings.
        if (($keyGap -eq 10 -or $keyGap -eq 12 -or $keyGap -eq 15) -and -not $BenchmarkOnly -and -not $VerifyWhpx -and $env:ZEROOS_QMP_LEGACY_TIMER -ne '1') {
            try {
                $keyWait = New-ZeroQmpKeyTimer
                $keyTimerMode = 'high_resolution'
            } catch {
                # Explicit compatibility fallback at initialization only.
                $keyTimerMode = 'legacy_unavailable'
                Write-Warning "QMP high-resolution key timer unavailable: $($_.Exception.Message)"
            }
        }
        $fastPollTimer = $null -ne $keyWait -and $pollMs -eq 10 -and $env:ZEROOS_QMP_PREVIOUS_POLL_TIMER -ne '1'
        if ($fastPollTimer -and $env:ZEROOS_QMP_PREVIOUS_POLL_10MS -ne '1') { $pollMs = 8 }
        if ($pollMs -eq 8 -and $env:ZEROOS_QMP_PREVIOUS_POLL_8MS -ne '1') { $pollMs = 6 }
        if ($pollMs -eq 6 -and $env:ZEROOS_QMP_PREVIOUS_POLL_6MS -ne '1') { $pollMs = 4 }
        if ($pollMs -eq 4 -and $env:ZEROOS_QMP_PREVIOUS_POLL_4MS -ne '1') { $pollMs = 3 }
        Write-Host "QMP KEY TIMER $keyTimerMode; high-resolution marker poll=$fastPollTimer"
        $client.NoDelay = $true
        $client.Connect('127.0.0.1', $Port)
        $stream = $client.GetStream()
        $stream.ReadTimeout = 5000; $stream.WriteTimeout = 5000
        $reader = [System.IO.StreamReader]::new($stream)
        $writer = [System.IO.StreamWriter]::new($stream, [System.Text.UTF8Encoding]::new($false))
        $writer.AutoFlush = $true
        $greeting = $reader.ReadLine() | ConvertFrom-Json
        if (-not $greeting.QMP) { throw 'Invalid QMP greeting' }
        function Send-Qmp($request) {
            $writer.WriteLine(($request | ConvertTo-Json -Depth 10 -Compress))
            while ($true) {
                $line = $reader.ReadLine()
                if ($null -eq $line) { throw 'QMP disconnected' }
                $reply = $line | ConvertFrom-Json
                if ($reply.PSObject.Properties['error']) { throw ('QMP error: ' + $line) }
                if ($reply.PSObject.Properties['return']) {
                    if ($request.execute -eq 'query-accelerators') { return $reply.return }
                    return
                }
            }
        }
        function Wait-Guest([string]$Marker, [int]$Occurrences = 1, [int]$StartAt = 0) {
            $timer = [Diagnostics.Stopwatch]::StartNew()
            $waitStats.Calls++
            if ($env:ZEROOS_QMP_PER_WAIT_LOG_CACHE -eq '1') {
                $waitCache.Length = -1; $waitCache.Stamp = -1; $waitCache.Data = ''
            }
            try {
                while ($timer.Elapsed.TotalSeconds -lt 10) {
                    $waitStats.Polls++
                    try {
                        if ($env:ZEROOS_QMP_PREVIOUS_LOG_STAT -eq '1') { $info = Get-Item -LiteralPath $Log -ErrorAction Stop }
                        else { $waitInfo.Refresh(); if (-not $waitInfo.Exists) { throw 'Guest log missing' }; $info = $waitInfo }
                        $length = $info.Length; $stamp = $info.LastWriteTimeUtc.Ticks
                        if ($env:ZEROOS_QMP_PREVIOUS_LOG_READ -eq '1' -or $length -ne $waitCache.Length -or $stamp -ne $waitCache.Stamp) {
                            $waitStats.Reads++
                            if ($env:ZEROOS_QMP_PREVIOUS_LOG_STREAM -eq '1' -or $env:ZEROOS_QMP_PREVIOUS_LOG_READ -eq '1') {
                                $waitCache.Data = Get-Content -LiteralPath $Log -Raw -ErrorAction Stop
                            } else {
                                $stream = [IO.File]::Open($waitInfo.FullName,[IO.FileMode]::Open,[IO.FileAccess]::Read,([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
                                try {
                                    $logReader = [IO.StreamReader]::new($stream,[Text.Encoding]::ASCII,$true)
                                    try { $waitCache.Data = $logReader.ReadToEnd() } finally { $logReader.Dispose() }
                                } finally { $stream.Dispose() }
                            }
                            $waitCache.Length = $length; $waitCache.Stamp = $stamp
                        }
                    } catch { $waitCache.Data = ''; $waitCache.Length = -1; $waitCache.Stamp = -1 }
                    $data = $waitCache.Data
                    if ($StartAt -gt 0) { $data=if ($data.Length -ge $StartAt) {$data.Substring($StartAt)} else {''} }
                    if ($DesktopPersistence -and $data -and [regex]::IsMatch($data,'(?m)^DESKTOP LAUNCH REFUSED\r?$')) {
                        throw ('Desktop launch refused before expected marker: ' + $Marker)
                    }
                    if ($data -and $data.Contains($Marker)) {
                        if ($Occurrences -eq 1 -or [regex]::Matches($data, '(?m)^' + [regex]::Escape($Marker) + '\r?$').Count -ge $Occurrences) { return }
                    }
                    if ($fastPollTimer) { $keyWait.Wait($pollMs) } else { Start-Sleep -Milliseconds $pollMs }
                }
                throw ('Guest marker timeout: ' + $Marker)
            } finally { $waitStats.Milliseconds += $timer.Elapsed.TotalMilliseconds }
        }
        function Send-Keys($keys) {
            foreach ($key in $keys) {
                $keyStats.Calls++
                $keyTimer=[Diagnostics.Stopwatch]::StartNew()
                Send-Qmp @{execute='send-key';arguments=@{keys=@(@{type='qcode';data=$key});'hold-time'=$keyHold}}
                $keyStats.RpcMs+=$keyTimer.Elapsed.TotalMilliseconds
                $keyTimer.Restart()
                if ($null -ne $keyWait) { $keyWait.Wait($keyGap) }
                else { Start-Sleep -Milliseconds $keyGap }
                $keyStats.SleepMs+=$keyTimer.Elapsed.TotalMilliseconds
            }
        }
        $stageTimer = [Diagnostics.Stopwatch]::StartNew()
        function End-Stage([string]$Name) {
            $line = ('{0} {1}={2:F2}s' -f ([IO.Path]::GetFileName($Log)),$Name,$stageTimer.Elapsed.TotalSeconds)
            Write-Host "QMP TIMING $line"
            $line | Add-Content 'logs/test-timing.txt'
            $stageTimer.Restart()
        }
        function Test-ApRuntime {
            $data=Get-Content -LiteralPath $Log -Raw
            Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','h','e','l','l','o','dot','e','l','f','ret')
            if ($data -match '(?m)^SMP ONLINE CPUS: 1\r?$') {
                Wait-Guest 'ZEROOS_P2_AP_ELF_UNAVAILABLE'
                return
            }
            Wait-Guest 'TASK AP SPAWN: 1011'; Wait-Guest 'TASK AP EXIT: 1011 STATUS: 1'
            Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
            Wait-Guest 'TASK AP SPAWN: 1012'; Wait-Guest 'TASK AP PREEMPT: 1012'
            $last=if ($data -match '(?m)^SMP ONLINE CPUS: 4\r?$') {1014} else {1013}
            foreach ($id in 1013..$last) {
                Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
                Wait-Guest "TASK AP SPAWN: $id"; Wait-Guest "TASK AP PREEMPT: $id"
            }
            $remaining=1012..$last
            if ($last -eq 1014) {
                Wait-Guest 'ZEROOS_P2_AP_PARALLEL_OK'
                # Reap the completed ELF to free the fourth real task slot,
                # then overload one AP and vacate another by cancelling 1013.
                Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK AP RECLAIM_OK PID=1011'
                Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
                Wait-Guest 'TASK AP SPAWN: 1015'; Wait-Guest 'TASK AP PREEMPT: 1015'
                Send-Keys @('k','i','l','l','spc','1','0','1','3','ret'); Wait-Guest 'TASK 1013 CANCELLED'
                Wait-Guest 'ZEROOS_P2_AP_REBALANCE PID='
                $last=1015
                $remaining=@(1012,1014,1015)
            }
            foreach ($id in $remaining) {
                Send-Keys (@('k','i','l','l','spc') + @($id.ToString().ToCharArray() | ForEach-Object { [string]$_ }) + @('ret'))
                Wait-Guest "TASK $id CANCELLED"
            }
            Send-Keys @('r','e','a','p','ret')
            foreach ($id in 1011..$last) {Wait-Guest "TASK AP RECLAIM_OK PID=$id"}
            $sleepPid=$last+1
            Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','b','dot','e','l','f','ret')
            Wait-Guest "TASK AP SPAWN: $sleepPid"
            Wait-Guest "TASK BLOCK: $sleepPid"; Wait-Guest "TASK WAKE: $sleepPid"
            Wait-Guest "TASK AP PREEMPT: $sleepPid"
            Send-Keys (@('k','i','l','l','spc') + @($sleepPid.ToString().ToCharArray() | ForEach-Object {[string]$_}) + @('ret'))
            Wait-Guest "TASK $sleepPid CANCELLED"
            Send-Keys @('r','e','a','p','ret'); Wait-Guest "TASK AP RECLAIM_OK PID=$sleepPid"
            $targetPid=$sleepPid+1; $waitPid=$sleepPid+2; $faultPid=$sleepPid+3
            Send-Keys @('e','x','e','c','b','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
            Wait-Guest "TASK ELF SPAWN: $targetPid"; Wait-Guest "TASK ELF PREEMPT: $targetPid"
            Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','w','a','i','t','dot','e','l','f','ret')
            Wait-Guest "TASK AP SPAWN: $waitPid"; Wait-Guest "ZEROOS_P2_AP_WAIT PID=$waitPid TARGET=$targetPid APIC="
            Send-Keys @('e','x','e','c','a','p','spc','slash','a','p','p','s','slash','f','a','u','l','t','dot','e','l','f','ret')
            Wait-Guest "TASK AP SPAWN: $faultPid"; Wait-Guest "TASK AP FAULT: $faultPid VECTOR: 6"
            Send-Keys @('p','s','ret'); Wait-Guest "TASK $waitPid BLOCKED"; Wait-Guest "TASK $faultPid FAULTED"
            Send-Keys (@('k','i','l','l','spc') + @($targetPid.ToString().ToCharArray() | ForEach-Object {[string]$_}) + @('ret'))
            Wait-Guest "TASK $targetPid CANCELLED"; Wait-Guest "TASK WAKE: $waitPid"; Wait-Guest "TASK AP EXIT: $waitPid STATUS: 77"
            Send-Keys @('r','e','a','p','ret'); Wait-Guest "TASK AP RECLAIM_OK PID=$waitPid"; Wait-Guest "TASK AP RECLAIM_OK PID=$faultPid"
            $emptyCount=[regex]::Matches((Get-Content -LiteralPath $Log -Raw),'(?m)^TASK TABLE EMPTY\r?$').Count
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($emptyCount+1)
        }
        function Test-AutoRuntime {
            $data=Get-Content -LiteralPath $Log -Raw
            $cpus=[int]([regex]::Match($data,'(?m)^SMP ONLINE CPUS: ([124])\r?$').Groups[1].Value)
            $bsp=[int]([regex]::Match($data,'(?m)^SMP BSP APIC ID: ([0-9]+)\r?$').Groups[1].Value)
            $first=switch ($cpus) {1 {1011}; 2 {1018}; 4 {1020}; default {throw 'Unexpected CPU count'}}
            $count=[Math]::Max(2,$cpus)
            $apPids=@()
            foreach ($id in $first..($first+$count-1)) {
                Send-Keys @('e','x','e','c','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
                Wait-Guest "TASK ELF SPAWN: $id"
                Wait-Guest "ZEROOS_P2_EXEC_ADMIT PID=$id APIC="
                $row=[regex]::Match((Get-Content -LiteralPath $Log -Raw),("(?m)^ZEROOS_P2_EXEC_ADMIT PID=$id APIC=([0-9]+) MODE=([12])\r?$"))
                if (-not $row.Success) {throw 'EXEC admission evidence missing'}
                if ([int]$row.Groups[1].Value -eq $bsp) {Wait-Guest "TASK ELF PREEMPT: $id"}
                else {$apPids+= $id; Wait-Guest "TASK AP PREEMPT: $id"}
            }
            Send-Keys @('n','v','r','e','a','d','ret')
            Wait-Guest 'ZEROOS_P3_ASYNC_WORKERS_START'
            # Exercise IRQ input while all ordinary workers are runnable.
            foreach ($i in 0..19) {
                $dx=if ($i%2 -eq 0) {1} else {-1}
                Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=$dx}})}} | Out-Null
                Start-Sleep -Milliseconds 60
            }
            Wait-Guest 'ZEROOS_P3_ASYNC_WORKERS_END'
            Wait-Guest 'ZEROOS_P3_ASYNC_LIST_DONE COUNT=3'
            Start-Sleep -Milliseconds 800
            $data=Get-Content -LiteralPath $Log -Raw
            $reapCount=[regex]::Matches($data,("(?m)^TASK REAPED: $count\r?$")).Count
            $emptyCount=[regex]::Matches($data,'(?m)^TASK TABLE EMPTY\r?$').Count
            foreach ($id in $first..($first+$count-1)) {
                Send-Keys (@('k','i','l','l','spc') + @($id.ToString().ToCharArray() | ForEach-Object {[string]$_}) + @('ret'))
                Wait-Guest "TASK $id CANCELLED"
            }
            Send-Keys @('r','e','a','p','ret'); Wait-Guest "TASK REAPED: $count" ($reapCount+1)
            foreach ($id in $apPids) {Wait-Guest "TASK AP RECLAIM_OK PID=$id"}
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($emptyCount+1)
            Send-Keys @('p','e','r','f','ret'); Wait-Guest 'ZEROOS_P2_PERF_END'
            # Preserve BSP qualification; add a separate AP waiter on SMP.
            $ioRuns=if ($cpus -eq 1) {1} else {2}
            for ($run=0;$run -lt $ioRuns;$run++) {
                # Independent BSP peer + actual CPL3 I/O waiter, after old gates.
                $peer=$first+$count+2*$run; $waiter=$peer+1
                Send-Keys @('e','x','e','c','b','spc','slash','a','p','p','s','slash','a','dot','e','l','f','ret')
                Wait-Guest "TASK ELF SPAWN: $peer"; Wait-Guest "TASK ELF PREEMPT: $peer"
                $keys=if ($run -eq 0) {@('i','o','w','a','i','t','ret')} else {@('i','o','w','a','i','t','a','p','ret')}
                Send-Keys $keys
                Wait-Guest "ZEROOS_P3_IO_SPAWN PID=$waiter"
                Wait-Guest "ZEROOS_P3_IO_BLOCK PID=$waiter"
                Wait-Guest "ZEROOS_P3_IO_WAKE PID=$waiter"
                $prefix=if ($run -eq 0) {"ELF"} else {"AP"}
                Wait-Guest "TASK $prefix EXIT: $waiter STATUS: 86269381"
                $data=Get-Content -LiteralPath $Log -Raw
                $reaps=[regex]::Matches($data,'(?m)^TASK REAPED: 2\r?$').Count
                $empties=[regex]::Matches($data,'(?m)^TASK TABLE EMPTY\r?$').Count
                Send-Keys (@('k','i','l','l','spc') + @($peer.ToString().ToCharArray() | ForEach-Object {[string]$_}) + @('ret'))
                Wait-Guest "TASK $peer CANCELLED"
                Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2' ($reaps+1)
                if ($run -eq 1) {Wait-Guest "TASK AP RECLAIM_OK PID=$waiter"}
                Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($empties+1)
            }
            if ($cpus -eq 1) {
                Send-Keys @('i','o','w','a','i','t','a','p','ret')
                Wait-Guest 'ZEROOS_P3_IO_AP_UNAVAILABLE'
            }
            $old=$first+$count+2*$ioRuns; $new=$old+1
            Send-Keys @('i','o','c','a','n','c','e','l','ret')
            Wait-Guest "ZEROOS_P3_IO_CANCEL_BEGIN PID=$old"
            Wait-Guest "ZEROOS_P3_IO_CANCEL_REAP PID=$old"
            Wait-Guest "ZEROOS_P3_IO_STALE_REJECT PID=$old"
            Wait-Guest "TASK ELF EXIT: $new STATUS: 86269381"
            $data=Get-Content -LiteralPath $Log -Raw
            $reaps=[regex]::Matches($data,'(?m)^TASK REAPED: 1\r?$').Count
            $empties=[regex]::Matches($data,'(?m)^TASK TABLE EMPTY\r?$').Count
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 1' ($reaps+1)
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($empties+1)
            Send-Keys @('i','o','c','h','e','c','k','ret'); Wait-Guest 'ZEROOS_P3_IO_CANCEL_CLEAN'
            $bad=$new+1; $good=$bad+1
            Send-Keys @('i','o','e','r','r','o','r','ret')
            Wait-Guest "ZEROOS_P3_IO_ERROR PID=$bad"
            Wait-Guest "TASK ELF EXIT: $bad STATUS: 18446744073709551611"
            foreach ($id in @($bad,$good)) {
                if ($id -eq $good) {
                    Send-Keys @('i','o','r','e','s','e','t','ret')
                    Wait-Guest "ZEROOS_P3_IO_ERROR_RESET PID=$good"
                    Wait-Guest "TASK ELF EXIT: $good STATUS: 86269381"
                }
                $data=Get-Content -LiteralPath $Log -Raw
                $reaps=[regex]::Matches($data,'(?m)^TASK REAPED: 1\r?$').Count
                $empties=[regex]::Matches($data,'(?m)^TASK TABLE EMPTY\r?$').Count
                Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 1' ($reaps+1)
                Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($empties+1)
            }
            Send-Keys @('i','o','c','h','e','c','k','ret'); Wait-Guest 'ZEROOS_P3_IO_ERROR_CLEAN'
            Send-Keys @('i','o','c','a','c','h','e','ret'); Wait-Guest 'ZEROOS_P3_CACHE_DONE CID='
            Wait-Guest 'ZEROOS_P3_COHERENCE_RESTORED'
            Send-Keys @('i','o','q','u','i','e','s','c','e','ret'); Wait-Guest 'ZEROOS_P3_QUIESCE_REOPEN CID=1'
            Send-Keys @('i','o','f','i','l','e','ret'); Wait-Guest 'ZEROOS_P3_FILE_API_DONE'; Wait-Guest 'ZEROOS_P3_FAT32_API_DONE'; Wait-Guest 'ZEROOS_P3_NTFS_API_DONE'; Wait-Guest 'ZEROOS_P3_EXFAT_API_DONE'
            Send-Keys @('i','o','u','s','e','r','f','i','l','e','ret'); Wait-Guest 'ZEROOS_P3_USER_FILE_CLEAN PID='; Wait-Guest 'ZEROOS_P3_FILE_PAIR_CLEAN A='; Wait-Guest 'ZEROOS_P3_EXT2_REJECT_OK CASES=6'; Wait-Guest 'ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6'; Wait-Guest 'ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6'; Wait-Guest 'ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8'; Wait-Guest 'ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4'; Wait-Guest 'ZEROOS_P3_EXT2_METADATA_OK CASES=6'; Wait-Guest 'ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45'; Wait-Guest 'ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1'; Wait-Guest 'ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1'; Wait-Guest 'ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1'; Wait-Guest 'ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1'; Wait-Guest 'ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1'; Wait-Guest 'ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_METADATA_OK'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45'; Wait-Guest 'ZEROOS_P3_EXT2_NVME_DONE'; Wait-Guest 'ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14'; Wait-Guest 'ZEROOS_P3_EXT2_LIFE_RESET_STOP_OK'; Wait-Guest 'ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK'; Wait-Guest 'ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11'
        }
        # A snapshot reads only BSP-owned metadata and the latest acknowledged
        # private-stack counter; no concurrent AP stack reads.
        function Get-StressSnapshot {
            $data=Get-Content -LiteralPath $Log -Raw
            $occ=[regex]::Matches($data,'(?m)^ZEROOS_P2_STRESS_END\r?$').Count
            Send-Keys @('s','t','r','e','s','s','s','t','a','t','ret') | Out-Null
            Wait-Guest 'ZEROOS_P2_STRESS_END' ($occ+1) | Out-Null
            $data=Get-Content -LiteralPath $Log -Raw
            $headers=@([regex]::Matches($data,'(?m)^ZEROOS_P2_STRESS TSC=([0-9]+) RATE=([1-9][0-9]*) FREE=([0-9]+) KEYS=([0-9]+) MOUSE=([0-9]+) TASKS=([0-4])\r?$'))
            if ($headers.Count -ne ($occ+1)) {throw 'Stress snapshot header mismatch'}
            $h=$headers[-1]
            $tail=$data.Substring($h.Index)
            $end=[regex]::Match($tail,'(?m)^ZEROOS_P2_STRESS_END\r?$')
            if (-not $end.Success) {throw 'Stress snapshot incomplete'}
            $rows=@{}
            foreach ($m in [regex]::Matches($tail.Substring(0,$end.Index),'(?m)^ZEROOS_P2_STRESS_TASK PID=([0-9]+) STATE=(READY|RUNNING|BLOCKED|EXITED|FAULTED|CANCELLED) APIC=([0-9]+) SLICES=([0-9]+) DATA=([0-9]+)\r?$')) {
                $id=[int]$m.Groups[1].Value
                if ($rows.ContainsKey($id)) {throw 'Duplicate stress task'}
                $rows[$id]=@{State=$m.Groups[2].Value;Apic=[int]$m.Groups[3].Value;Slices=[uint64]$m.Groups[4].Value;Data=[uint64]$m.Groups[5].Value}
            }
            if ($rows.Count -ne [int]$h.Groups[6].Value) {throw 'Stress task count mismatch'}
            return @{Tsc=[uint64]$h.Groups[1].Value;Rate=[uint64]$h.Groups[2].Value;Free=[uint64]$h.Groups[3].Value;Keys=[uint64]$h.Groups[4].Value;Mouse=[uint64]$h.Groups[5].Value;Rows=$rows}
        }
        function Send-StressKill([int]$id) {
            Send-Keys (@('k','i','l','l','spc') + @($id.ToString().ToCharArray() | ForEach-Object {[string]$_}) + @('ret')) | Out-Null
            Wait-Guest "TASK $id CANCELLED" | Out-Null
        }
        function Send-StressReap([int]$count) {
            $occ=[regex]::Matches((Get-Content -LiteralPath $Log -Raw),("(?m)^TASK REAPED: $count\r?$")).Count
            Send-Keys @('r','e','a','p','ret') | Out-Null
            Wait-Guest "TASK REAPED: $count" ($occ+1) | Out-Null
        }
        function Send-StressElf([string]$name,[int]$id,[bool]$ap) {
            $prefix=if ($ap) {@('e','x','e','c','a','p')} else {@('e','x','e','c')}
            Send-Keys (@($prefix)+@('spc','slash','a','p','p','s','slash')+@($name.ToCharArray() | ForEach-Object {[string]$_})+@('dot','e','l','f','ret')) | Out-Null
            if ($ap) {Wait-Guest "TASK AP SPAWN: $id" | Out-Null}
            else {Wait-Guest "TASK ELF SPAWN: $id" | Out-Null}
        }
        function Test-Endurance {
            $data=Get-Content -LiteralPath $Log -Raw
            $cpus=[int]([regex]::Match($data,'(?m)^SMP ONLINE CPUS: ([124])\r?$').Groups[1].Value)
            if ($cpus -notin @(1,2,4)) {throw 'Stress CPU count invalid'}
            $admissions=@([regex]::Matches($data,'(?m)^ZEROOS_P2_EXEC_ADMIT PID=([0-9]+) APIC=[0-9]+ MODE=[12]\r?$'))
            if ($admissions.Count -lt 2) {throw 'Stress preceding admission evidence missing'}
            $ioSpawn=@([regex]::Matches($data,'(?m)^ZEROOS_P3_IO_SPAWN PID=([0-9]+)\r?$'))
            $ioRuns=if ($cpus -eq 1) {1} else {2}
            if ($ioSpawn.Count -ne $ioRuns) {throw 'Stress preceding I/O probe evidence missing'}
            for ($i=0;$i -lt $ioRuns;$i++) {
                if ([int]$ioSpawn[$i].Groups[1].Value -ne ([int]$admissions[-1].Groups[1].Value+2+2*$i)) {throw 'Stress preceding I/O PID mismatch'}
            }
            $cancel=@([regex]::Matches($data,'(?m)^ZEROOS_P3_IO_CANCEL_BEGIN PID=([0-9]+) FREE=[0-9]+\r?$'))
            if ($cancel.Count -ne 1 -or [int]$cancel[0].Groups[1].Value -ne ([int]$ioSpawn[-1].Groups[1].Value+1)) {throw 'Stress cancellation PID mismatch'}
            $err=@([regex]::Matches($data,'(?m)^ZEROOS_P3_IO_ERROR_BEGIN PID=([0-9]+) FREE=[0-9]+\r?$'))
            if ($err.Count -ne 1 -or [int]$err[0].Groups[1].Value -ne ([int]$cancel[0].Groups[1].Value+2)) {throw 'Stress error probe PID mismatch'}
            $single=@([regex]::Matches($data,'(?m)^ZEROOS_P3_USER_FILE_BEGIN PID=([1-9][0-9]*) FREE=[1-9][0-9]*\r?$'))
            $pair=@([regex]::Matches($data,'(?m)^ZEROOS_P3_FILE_PAIR_CLEAN A=([1-9][0-9]*) B=([1-9][0-9]*) FREE=[1-9][0-9]*\r?$'))
            if ($single.Count -ne 1 -or $pair.Count -ne 1 -or
                [int]$single[0].Groups[1].Value -ne ([int]$err[0].Groups[1].Value+2) -or
                [int]$pair[0].Groups[1].Value -ne ([int]$single[0].Groups[1].Value+1) -or
                [int]$pair[0].Groups[2].Value -ne ([int]$pair[0].Groups[1].Value+1)) {throw 'Stress preceding file probe PID mismatch'}
            $next=[int]$pair[0].Groups[2].Value+1
            $base=Get-StressSnapshot
            if ($base.Rows.Count -ne 0) {throw 'Stress initial task table not empty'}
            $workerCount=[Math]::Min(3,$cpus)
            $workers=@()
            foreach ($i in 1..$workerCount) {
                $id=$next; $next++
                Send-StressElf 'a' $id $false
                $workers+=$id
                $prefix=if ($i -eq 1) {'ELF'} else {'AP'}
                Wait-Guest "TASK $prefix PREEMPT: $id" | Out-Null
            }
            $loaded=Get-StressSnapshot
            if ($loaded.Rows.Count -ne $workerCount -or $loaded.Free -ne ($base.Free-6*$workerCount)) {throw 'Stress initial allocation mismatch'}
            $cpuIds=@()
            foreach ($id in $workers) {
                if (-not $loaded.Rows.ContainsKey($id) -or $loaded.Rows[$id].State -notin @('READY','RUNNING') -or $loaded.Rows[$id].Data -eq 0) {throw 'Stress worker not running'}
                $cpuIds+=$loaded.Rows[$id].Apic
            }
            if (@($cpuIds | Sort-Object -Unique).Count -ne $workerCount) {throw 'Stress initial placement mismatch'}
            $previous=$loaded
            $clock=[Diagnostics.Stopwatch]::StartNew()
            $cycles=0
            $guiRuns=0
            $guestSeconds=0.0
            $onAp=($cpus -gt 1)
            while ($clock.Elapsed.TotalSeconds -lt 1800 -or $guestSeconds -lt 1800 -or $cycles -lt 30) {
                if ($clock.Elapsed.TotalSeconds -ge 2400) {throw 'Stress bounded duration exceeded'}
                $sleepId=$next; $next++
                Send-StressElf 'b' $sleepId $onAp
                Wait-Guest "TASK BLOCK: $sleepId" | Out-Null
                Wait-Guest "TASK WAKE: $sleepId" | Out-Null
                $prefix=if ($onAp) {'AP'} else {'ELF'}
                Wait-Guest "TASK $prefix PREEMPT: $sleepId" | Out-Null
                Send-StressKill $sleepId
                Send-StressReap 1
                $faultId=$next; $next++
                Send-StressElf 'fault' $faultId $onAp
                if ($onAp) {Wait-Guest "TASK AP FAULT: $faultId VECTOR: 6" | Out-Null}
                Send-Keys @('p','s','ret') | Out-Null
                Wait-Guest "TASK $faultId FAULTED" | Out-Null
                Send-StressReap 1
                $exitId=$next; $next++
                Send-StressElf 'hello' $exitId $onAp
                Wait-Guest "TASK $prefix EXIT: $exitId STATUS: 1" | Out-Null
                # With three persistent workers, free each transient slot
                # before admitting the next one (the task table has 4 slots).
                $dx=if ($cycles%2 -eq 0) {1} else {-1}
                Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=$dx}})}} | Out-Null
                Send-StressReap 1
                # Open the existing real window manager with persistent ELF
                # workers still live; compare their actual progress while open.
                if ($cycles%10 -eq 0) {
                    $data=Get-Content -LiteralPath $Log -Raw
                    $readyCount=[regex]::Matches($data,'(?m)^VIRTIO_GPU_COMPOSITOR_READY_OK\r?$').Count
                    Send-Keys @('w','i','n','d','o','w','s','ret') | Out-Null
                    Wait-Guest 'VIRTIO_GPU_COMPOSITOR_READY_OK' ($readyCount+1) | Out-Null
                    Wait-Guest 'ZEROOS_P2_GUI_LOAD_OPEN' ($guiRuns+1) | Out-Null
                    foreach ($i in 0..3) {
                        $dx=if ($i%2 -eq 0) {2} else {-2}
                        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=$dx}})}} | Out-Null
                        Start-Sleep -Milliseconds 80
                    }
                    Start-Sleep -Milliseconds 500
                    Send-Keys @('esc') | Out-Null
                    Wait-Guest 'ZEROOS_P2_GUI_LOAD_CLOSE' ($guiRuns+1) | Out-Null
                    $data=Get-Content -LiteralPath $Log -Raw
                    foreach ($id in $workers) {
                        $open=@([regex]::Matches($data,("(?m)^ZEROOS_P2_GUI_WORKER PHASE=OPEN PID=$id SLICES=([0-9]+) DATA=([0-9]+)\r?$")))
                        $close=@([regex]::Matches($data,("(?m)^ZEROOS_P2_GUI_WORKER PHASE=CLOSE PID=$id SLICES=([0-9]+) DATA=([0-9]+)\r?$")))
                        if ($open.Count -ne ($guiRuns+1) -or $close.Count -ne ($guiRuns+1) -or
                            $open[-1].Index -ge $close[-1].Index -or
                            [uint64]$open[-1].Groups[1].Value -ge [uint64]$close[-1].Groups[1].Value -or
                            [uint64]$open[-1].Groups[2].Value -ge [uint64]$close[-1].Groups[2].Value) {throw "Stress GUI worker stalled: $id"}
                    }
                    $guiRuns++
                }
                $snap=Get-StressSnapshot
                if ($snap.Rate -ne $loaded.Rate -or $snap.Tsc -le $previous.Tsc -or
                    $snap.Free -ne $loaded.Free -or $snap.Rows.Count -ne $workerCount -or
                    $snap.Keys -le $previous.Keys -or $snap.Mouse -le $previous.Mouse) {throw 'Stress clock/input/memory invariant failed'}
                foreach ($id in $workers) {
                    if (-not $snap.Rows.ContainsKey($id) -or $snap.Rows[$id].State -notin @('READY','RUNNING') -or
                        $snap.Rows[$id].Slices -le $previous.Rows[$id].Slices -or
                        $snap.Rows[$id].Data -le $previous.Rows[$id].Data) {throw "Stress worker stalled or faulted: $id"}
                }
                $previous=$snap
                $cycles++
                $guestSeconds=($snap.Tsc-$loaded.Tsc)/[double]$loaded.Rate
                if ($cycles%10 -eq 0) {Write-Host ("P2 ENDURANCE CPU={0} cycles={1} host_s={2:F1} guest_s={3:F1}" -f $cpus,$cycles,$clock.Elapsed.TotalSeconds,$guestSeconds)}
            }
            $hostSeconds=$clock.Elapsed.TotalSeconds
            if ($guiRuns -lt 3) {throw 'Stress GUI coverage incomplete'}
            Write-Host "ZEROOS_HOST_GUI_LOAD_OK CPUS=$cpus CYCLES=$guiRuns"
            foreach ($id in $workers) {Send-StressKill $id}
            Send-StressReap $workerCount
            $final=Get-StressSnapshot
            if ($final.Rows.Count -ne 0 -or $final.Free -ne $base.Free) {throw 'Stress final memory/table mismatch'}
            Write-Host ("ZEROOS_HOST_ENDURANCE_OK CPUS={0} CYCLES={1} HOST_MS={2} GUEST_MS={3} FREE={4}" -f $cpus,$cycles,[uint64]($hostSeconds*1000),[uint64]($guestSeconds*1000),$final.Free)
        }
        function Test-ResumeTasks([int]$First, [int]$Second, [int]$ReapOccurrences) {
            Send-Keys @('s','p','a','w','n','r','ret'); Wait-Guest "TASK RESUME SPAWN: $First"
            Send-Keys @('s','p','a','w','n','r','ret'); Wait-Guest "TASK RESUME SPAWN: $Second"
            Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest "TASK $First YIELDED"
            Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest "TASK $Second YIELDED"
            Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest "TASK $First EXITED"
            Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest "TASK $Second EXITED"
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2' $ReapOccurrences
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' 2
        }
        function Test-TimedTasks([int]$First, [int]$Second, [int]$ReapOccurrences) {
            Send-Keys @('s','p','a','w','n','p','ret'); Wait-Guest "TASK TIMER SPAWN: $First"
            Send-Keys @('s','p','a','w','n','p','ret'); Wait-Guest "TASK TIMER SPAWN: $Second"
            Wait-Guest "TASK TIMER PROGRESS: $First"; Wait-Guest "TASK TIMER PROGRESS: $Second"
            Send-Keys @('p','s','ret'); Wait-Guest "TASK $First READY"; Wait-Guest "TASK $Second READY"
            Wait-Guest 'ZEROOS_P2_KEYBOARD_IRQ_USER_OK'
            # Inject relative mouse movement while both CPU-bound tasks remain Ready.
            # Alternate direction to preserve the cursor position for later UI checks.
            for ($attempt=0; $attempt -lt 12; $attempt++) {
                $dx = if ($attempt % 2 -eq 0) {1} else {-1}
                Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=$dx}})}}
                Start-Sleep -Milliseconds 60
            }
            Wait-Guest 'ZEROOS_P2_MOUSE_IRQ_LIVE_OK'
            Wait-Guest 'ZEROOS_P2_MOUSE_IRQ_USER_OK'
            foreach ($pidToKill in @($First,$Second)) {
                $keys = @('k','i','l','l','spc') + @(([string]$pidToKill).ToCharArray() | ForEach-Object { [string]$_ }) + @('ret')
                Send-Keys $keys; Wait-Guest "TASK $pidToKill CANCELLED"
            }
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2' $ReapOccurrences
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' 3
        }
        function Test-BlockingTask([int]$Id, [int]$EmptyOccurrences, [int]$OneReapOccurrences, [int]$TwoReapOccurrences) {
            Send-Keys @('s','p','a','w','n','s','ret'); Wait-Guest "TASK BLOCK SPAWN: $Id"
            Wait-Guest "TASK BLOCK: $Id"; Wait-Guest "TASK WAKE: $Id"; Wait-Guest "TASK BLOCK EXIT: $Id STATUS: 0"
            Send-Keys @('p','s','ret'); Wait-Guest "TASK $Id EXITED"
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 1' $OneReapOccurrences
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' $EmptyOccurrences
            $worker = $Id + 1; $waiter = $Id + 2
            Send-Keys @('s','p','a','w','n','p','ret'); Wait-Guest "TASK TIMER SPAWN: $worker"
            $digits = @(([string]$worker).ToCharArray() | ForEach-Object { [string]$_ })
            Send-Keys (@('s','p','a','w','n','w','spc') + $digits + @('ret')); Wait-Guest "TASK BLOCK SPAWN: $waiter"
            Wait-Guest "TASK BLOCK: $waiter"
            Send-Keys @('p','s','ret'); Wait-Guest "TASK $waiter BLOCKED"
            Wait-Guest "TASK TIMER PROGRESS: $worker"
            Send-Keys (@('k','i','l','l','spc') + $digits + @('ret')); Wait-Guest "TASK $worker CANCELLED"
            Wait-Guest "TASK WAKE: $waiter"; Wait-Guest "TASK BLOCK EXIT: $waiter STATUS: 0"
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2' $TwoReapOccurrences
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' ($EmptyOccurrences + 1)
        }
        function Test-ElfTasks([int]$First, [int]$Second, [int]$ReapOccurrences) {
            foreach ($pair in @(@{Name='a';Id=$First},@{Name='b';Id=$Second})) {
                Send-Keys @('e','x','e','c','b','spc','slash','a','p','p','s','slash',$pair.Name,'dot','e','l','f','ret')
                Wait-Guest "TASK ELF SPAWN: $($pair.Id)"
            }
            Wait-Guest "TASK ELF PREEMPT: $First"; Wait-Guest "TASK ELF PREEMPT: $Second"
            Wait-Guest "TASK BLOCK: $Second"; Wait-Guest "TASK WAKE: $Second"
            foreach ($id in @($First,$Second)) {
                Send-Keys (@('k','i','l','l','spc') + @(([string]$id).ToCharArray() | ForEach-Object { [string]$_ }) + @('ret'))
                Wait-Guest "TASK $id CANCELLED"
            }
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2' $ReapOccurrences
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' 6
        }
        function Test-3D {
            Send-Keys @('g','p','u','3','d','ret'); Wait-Guest 'GPU3D_SCANOUT_OK'
            $dump3d = [IO.Path]::GetFullPath($Log + '.3d.ppm')
            Remove-Item -LiteralPath $dump3d -ErrorAction SilentlyContinue
            try {
                Send-Qmp @{execute='screendump';arguments=@{filename=$dump3d;device='zero_gpu';head=0;format='ppm'}}
                $bytes = [IO.File]::ReadAllBytes($dump3d)
                $prefix = [Text.Encoding]::ASCII.GetString($bytes,0,[Math]::Min(80,$bytes.Length))
                $header = [regex]::Match($prefix,'\AP6\s+64\s+64\s+255\r?\n')
                if (-not $header.Success -or $bytes.Length -ne ($header.Length + 12288)) { throw '3D PPM dimensions/size mismatch' }
                $sha = [Security.Cryptography.SHA256]::Create()
                try { $actual = ([BitConverter]::ToString($sha.ComputeHash($bytes,$header.Length,12288))).Replace('-','') } finally { $sha.Dispose() }
                if ($actual -ne 'D33F146BB4D55737AF3A59783C6083CE0E65F408F10A83CE60F3537CA460DEFC') { throw "3D pixel mismatch: $actual" }
                Write-Host "GPU3D_QMP_PIXELS_OK 4096 SHA256 $actual"
            } finally { Send-Keys @('g','p','u','s','t','o','p','ret'); Wait-Guest 'GPU3D_STOP_OK' }
            End-Stage 'software_3d'
            Send-Keys @('g','p','u','3','d','s','p','i','n','ret'); Wait-Guest 'GPU3D_SPIN_SCANOUT_OK'
            $spinDump = [IO.Path]::GetFullPath($Log + '.3d-spin.ppm')
            Remove-Item -LiteralPath $spinDump -ErrorAction SilentlyContinue
            try {
                Send-Qmp @{execute='screendump';arguments=@{filename=$spinDump;device='zero_gpu';head=0;format='ppm'}}
                $bytes = [IO.File]::ReadAllBytes($spinDump)
                $prefix = [Text.Encoding]::ASCII.GetString($bytes,0,[Math]::Min(80,$bytes.Length))
                $header = [regex]::Match($prefix,'\AP6\s+64\s+64\s+255\r?\n')
                if (-not $header.Success -or $bytes.Length -ne ($header.Length + 12288)) { throw 'Spin PPM dimensions/size mismatch' }
                $sha = [Security.Cryptography.SHA256]::Create()
                try { $actual = ([BitConverter]::ToString($sha.ComputeHash($bytes,$header.Length,12288))).Replace('-','') } finally { $sha.Dispose() }
                if ($actual -ne '8EAF2F3CBB05DA564F94977212521560465FEAA1EFDCC78A79CFFB184A9DB978') { throw "3D spin pixel mismatch: $actual" }
                Write-Host "GPU3D_SPIN_QMP_PIXELS_OK 4096 SHA256 $actual"
            } finally { Send-Keys @('g','p','u','s','t','o','p','ret'); Wait-Guest 'GPU3D_SPIN_STOP_OK' }
            End-Stage 'software_3d_spin'
            Send-Keys @('g','p','u','3','d','l','i','v','e','ret'); Wait-Guest 'GPU3D_LIVE_START_OK'
            try {
                Wait-Guest 'GPU3D_LIVE_CYCLE_OK'
                foreach ($phase in @('reset','step','material','flat','asset','asset-return')) {
                    if ($phase -eq 'reset') { Send-Keys @('r'); Wait-Guest 'GPU3D_LIVE_RESET_OK'; $expected='4E25984E0AD38A98A4485950E566A086E0E5EDCB9D5D80A69750EEB758BCBEFD' }
                    elseif ($phase -eq 'step') { Send-Keys @('n'); Wait-Guest 'GPU3D_LIVE_STEP_OK'; $expected='E099CEEFEE6165E52E6BC6C5DC24DB98413CBF4798087A1FAAA35393E0310BF3' }
                    elseif ($phase -eq 'material') { Send-Keys @('m'); Wait-Guest 'GPU3D_MATERIAL_ON_OK'; $expected='E85C1451BA9FADC1EE8C4C8F08EBBE4B9DA118060C02F143B9BB74C40243AA37' }
                    elseif ($phase -eq 'flat') { Send-Keys @('m'); Wait-Guest 'GPU3D_MATERIAL_OFF_OK'; $expected='E099CEEFEE6165E52E6BC6C5DC24DB98413CBF4798087A1FAAA35393E0310BF3' }
                    elseif ($phase -eq 'asset') { Send-Keys @('o'); Wait-Guest 'GPU3D_ASSET_LOAD_OK'; $expected='88A5343EB7C25F44ABD4927BBDE66D12DEC8E542155CD9035B18AA6A9D3B2CC4' }
                    else { Send-Keys @('o'); Wait-Guest 'GPU3D_ASSET_RETURN_OK'; $expected='E099CEEFEE6165E52E6BC6C5DC24DB98413CBF4798087A1FAAA35393E0310BF3' }
                    $path=[IO.Path]::GetFullPath($Log + '.3d-live-' + $phase + '.ppm')
                    Remove-Item -LiteralPath $path -ErrorAction SilentlyContinue
                    Send-Qmp @{execute='screendump';arguments=@{filename=$path;device='zero_gpu';head=0;format='ppm'}}
                    $bytes=[IO.File]::ReadAllBytes($path)
                    $header=[regex]::Match([Text.Encoding]::ASCII.GetString($bytes,0,[Math]::Min(80,$bytes.Length)),'\AP6\s+256\s+256\s+255\r?\n')
                    if (-not $header.Success -or $bytes.Length -ne ($header.Length+196608)) { throw 'Live 3D PPM dimensions/size mismatch' }
                    $sha=[Security.Cryptography.SHA256]::Create()
                    try { $actual=([BitConverter]::ToString($sha.ComputeHash($bytes,$header.Length,196608))).Replace('-','') } finally { $sha.Dispose() }
                    if ($actual -ne $expected) { throw "Live 3D pixel mismatch: $actual" }
                    Write-Host "GPU3D_LIVE_QMP_PIXELS_OK $phase 65536 SHA256 $actual"
                }
                Send-Keys @('spc'); Wait-Guest 'GPU3D_LIVE_RESUME_OK'
            } finally { Send-Keys @('esc'); Wait-Guest 'GPU3D_LIVE_STOP_OK'; Wait-Guest 'GPU3D_LIVE_RETURN_OK' }
            End-Stage 'software_3d_live' 
        }
        Send-Qmp @{execute='qmp_capabilities'}
        if ($DesktopPersistence -and $DesktopCut -in @('home','home-doc','home-files','home-reject')) {
            if ($PersistencePhase -notin @('write','read') -or ($DesktopCut -ne 'home' -and $PersistencePhase -ne 'read')){throw 'Invalid desktop Home phase'}
            Wait-Guest 'IDLE_TIMER_WAKE_OK'
            Send-Keys @('a','l','p','h','a','spc','h','o','m','e','ret'); Wait-Guest 'ZEROOS_P6_HOME_MODE'
            Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'
            $write=$PersistencePhase -eq 'write';$noteFirst=$write -or $DesktopCut -eq 'home-files'
            function Open-HomeNote($digest){
                Send-Keys @('tab','n','o','t','e','p','a','d','ret');Wait-Guest 'ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID='
                Wait-Guest "REV=1 DIGEST=$digest"
            }
            if ($noteFirst){
                Open-HomeNote '9815071378817622844'
                if ($write){Send-Keys @('z');Wait-Guest 'REV=2 DIGEST=13689905535205470410';Send-Keys @('f2');Wait-Guest 'REV=3 DIGEST=12755576918706692982'}
                else {Wait-Guest 'ZEROOS_P6_HOME_RECOVER FILES BEFORE=7 AFTER=0'}
            }
            Send-Keys @('tab','f','i','l','e','s','ret');Wait-Guest 'ZEROOS_P6_FILES_LAUNCH PID='
            $filePid=[regex]::Match([string](Get-Content -LiteralPath $Log -Raw),'(?m)^ZEROOS_P6_FILES_LAUNCH PID=([1-9][0-9]*)\r?$').Groups[1].Value
            if (!$filePid){throw 'Home Files PID missing'}
            $rev=1;Wait-Guest "ZEROOS_P6_FILES_VISIBLE PID=$filePid REV=$rev DIGEST="
            $commands=if ($write){@('d desktop.txt','c user-a hello','p user-a user-b','r user-a user-b','o user-b','l 0')}
                elseif ($DesktopCut -eq 'home'){@('l 0','o user-b','o user-a')}
                elseif ($DesktopCut -eq 'home-reject'){@('l 0')}
                else {@('l 0','o user-a')}
            foreach($command in $commands){
                foreach($ch in $command.ToCharArray()){
                    $key=switch ([string]$ch){' ' {'spc'} '-' {'minus'} '.' {'dot'} default {[string]$ch}}
                    Send-Keys @($key);$rev++;Wait-Guest "ZEROOS_P6_FILES_VISIBLE PID=$filePid REV=$rev DIGEST="
                }
                Send-Keys @('ret');$rev++;Wait-Guest "ZEROOS_P6_FILES_VISIBLE PID=$filePid REV=$rev DIGEST="
            }
            if ($DesktopCut -eq 'home-doc'){Wait-Guest 'ZEROOS_P6_HOME_RECOVER DOCUMENT BEFORE=1 AFTER=1'}
            Send-Keys @('q');$rev++;Wait-Guest "ZEROOS_P6_FILES_VISIBLE PID=$filePid REV=$rev DIGEST="
            Send-Keys @('ret');Wait-Guest "ZEROOS_P6_FILES_END PID=$filePid STATE=EXITED"
            if ($DesktopCut -ne 'home-reject'){
                if (!$noteFirst){Open-HomeNote '16123026263165549670'}
                if ($write){Send-Keys @('f3');Wait-Guest 'REV=4 DIGEST=2469663678488518034'}
                Send-Keys @('esc');Wait-Guest 'ZEROOS_P6_DESKTOP_CONFIRM_DISCARD'
                Send-Keys @('y');Wait-Guest 'ZEROOS_P6_DESKTOP_NOTE_END PID='
            }
            Send-Keys @('esc');Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'
            Send-Qmp @{execute='quit'}
            End-Stage ($DesktopCut + '_' + $PersistencePhase)
            return
        }
        if ($DesktopPersistence -and $DesktopCut -in @('files','files-old','files-new')) {
            $filesCut=$DesktopCut -ne 'files';$old=$DesktopCut -eq 'files-old'
            if ((-not $filesCut -and $PersistencePhase -notin @('write','read')) -or ($filesCut -and $PersistencePhase -notin @('cut','recover','reject')) -or ($PersistencePhase -eq 'reject' -and -not $old)){throw 'Invalid desktop Files phase'}
            Wait-Guest 'IDLE_TIMER_WAKE_OK'
            if ($filesCut){Send-Keys @('a','l','p','h','a','spc','f','i','l','e','s','spc','c','u','t','ret'); Wait-Guest 'ZEROOS_P6_FILES_CUT_MODE'}
            else {Send-Keys @('a','l','p','h','a','spc','f','i','l','e','s','ret')}
            Wait-Guest 'ZEROOS_P6_FILES_DATA_MODE'
            Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'
            Send-Keys @('tab','f','i','l','e','s','ret'); Wait-Guest 'ZEROOS_P6_FILES_LAUNCH PID='
            $revision=1; Wait-Guest "REV=$revision DIGEST="
            $commands=if ($PersistencePhase -eq 'cut'){@('c user-a hello')}
                elseif ($PersistencePhase -eq 'reject'){@('l 0')}
                elseif ($PersistencePhase -eq 'recover'){@('l 0','o user-a','l 1')}
                elseif ($PersistencePhase -eq 'write'){@('d hello.bin','c user-a hello','c user-a again','p user-a user-b','c user-z extra','r user-b user-c','d user-a','o user-a','l 0','o user-c')}
                else{@('l 0','o user-c','o user-a','l 1')}
            foreach($command in $commands){
                foreach($ch in $command.ToCharArray()){
                    $key=switch ([string]$ch){' ' {'spc'} '-' {'minus'} '.' {'dot'} default {[string]$ch}}
                    Send-Keys @($key);$revision++;Wait-Guest "REV=$revision DIGEST="
                }
                Send-Keys @('ret')
                if ($PersistencePhase -eq 'cut'){
                    if ($old){Wait-Guest 'ZEROOS_P6_FILES_CUT MASK=7 WRITES=22 FLUSHES=3'}
                    else {Wait-Guest 'ZEROOS_P6_FILES_CUT MASK=511 WRITES=28 FLUSHES=3'}
                    End-Stage ('desktop_files_cut_' + $DesktopCut)
                    return # Host kills still-live QEMU; no graceful quit.
                }
                $revision++;Wait-Guest "REV=$revision DIGEST="
            }
            Send-Keys @('q');$revision++;Wait-Guest "REV=$revision DIGEST="
            Send-Keys @('ret');Wait-Guest 'ZEROOS_P6_FILES_END PID='
            Send-Keys @('esc');Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'
            Send-Qmp @{execute='quit'}
            End-Stage ('desktop_files_' + $PersistencePhase)
            return
        }
        if ($DesktopPersistence) {
            if (($DesktopCut -eq 'none' -and $PersistencePhase -notin @('write','read')) -or ($DesktopCut -ne 'none' -and $PersistencePhase -notin @('cut','recover','reject')) -or ($PersistencePhase -eq 'reject' -and $DesktopCut -ne 'old')){throw 'Invalid desktop persistence phase'}
            Wait-Guest 'IDLE_TIMER_WAKE_OK'
            if ($DesktopCut -eq 'none'){Send-Keys @('a','l','p','h','a','spc','d','a','t','a','ret')}
            else {Send-Keys @('a','l','p','h','a','spc','c','u','t','ret'); Wait-Guest 'ZEROOS_P6_DOCUMENT_CUT_MODE'}
            Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'
            Send-Keys @('tab','n','o','t','e','p','a','d','ret'); Wait-Guest 'ZEROOS_P6_DESKTOP_LAUNCH SLOT=3 PID='
            if ($DesktopCut -ne 'none') {
                if ($PersistencePhase -eq 'cut') {
                    Wait-Guest 'REV=1 DIGEST=9815071378817622844'
                    Send-Keys @('z'); Wait-Guest 'REV=2 DIGEST=13689905535205470410'
                    Send-Keys @('f2')
                    if ($DesktopCut -eq 'old'){Wait-Guest 'ZEROOS_P6_DOCUMENT_CUT MASK=0 WRITES=3 FLUSHES=2'}
                    else {Wait-Guest 'ZEROOS_P6_DOCUMENT_CUT MASK=1 WRITES=4 FLUSHES=3'}
                    End-Stage ('desktop_document_cut_' + $DesktopCut)
                    return # The host must kill the still-live process, not quit.
                }
                if ($PersistencePhase -eq 'reject'){Wait-Guest 'REV=1 DIGEST=4166378515951985298'}
                elseif ($DesktopCut -eq 'old'){Wait-Guest 'ZEROOS_P6_DOCUMENT_RECOVERED MASK=0'; Wait-Guest 'REV=1 DIGEST=9815071378817622844'}
                else {Wait-Guest 'ZEROOS_P6_DOCUMENT_RECOVERED MASK=1'; Wait-Guest 'REV=1 DIGEST=16123026263165549670'}
            } elseif ($PersistencePhase -eq 'write') {
                Wait-Guest 'REV=1 DIGEST=9815071378817622844'
                Send-Keys @('z')
                Wait-Guest 'REV=2 DIGEST=13689905535205470410'
                Send-Keys @('e')
                Wait-Guest 'REV=3 DIGEST=8129159106447574169'
                Send-Keys @('r')
                Wait-Guest 'REV=4 DIGEST=12204585660129878939'
                Send-Keys @('o')
                Wait-Guest 'REV=5 DIGEST=5112200322374557010'
                Send-Keys @('f2')
                Wait-Guest 'REV=6 DIGEST=17461164035817966062'
                Send-Keys @('x')
                Wait-Guest 'REV=7 DIGEST=6858559256728849482'
                Send-Keys @('f3')
                Wait-Guest 'REV=8 DIGEST=8928134813304517770'
                Send-Keys @('f2')
                Wait-Guest 'REV=9 DIGEST=17461164035817966062'
                Send-Keys @('ret')
                Wait-Guest 'REV=10 DIGEST=5112200322374557010'
                Send-Keys @('o')
                Wait-Guest 'REV=11 DIGEST=11561772554004640541'
                Send-Keys @('s')
                Wait-Guest 'REV=12 DIGEST=3510940987269703452'
                Send-Keys @('f2')
                Wait-Guest 'REV=13 DIGEST=6463292391775282176'
            } else {Wait-Guest 'REV=1 DIGEST=1606578045196761904'}
            Send-Keys @('esc'); Wait-Guest 'ZEROOS_P6_DESKTOP_CONFIRM_DISCARD'
            Send-Keys @('y'); Wait-Guest 'ZEROOS_P6_DESKTOP_NOTE_END PID='
            Send-Keys @('esc'); Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'
            Send-Qmp @{execute='quit'}
            End-Stage ('desktop_document_' + $PersistencePhase)
            return
        }
        if ($PersistencePhase) {
            Wait-Guest 'IDLE_TIMER_WAKE_OK'
            if ($PersistencePhase -eq 'write') {
                if ($BatchPersistence){
                    Send-Keys @('p','e','r','s','i','s','t','b','a','t','c','h','w','r','i','t','e','ret')
                } elseif ($BinaryPersistence){
                    Send-Keys @('p','e','r','s','i','s','t','b','i','n','a','r','y','w','r','i','t','e','ret')
                    Wait-Guest 'ZEROOS_P3_MIX_WAIT_UI'
                    Send-Keys @('v','e','r','s','i','o','n','ret')
                    Wait-Guest 'ZEROOS_P3_MIX_UI_VERSION_OK'
                }
                else {Send-Keys @('p','e','r','s','i','s','t','w','r','i','t','e','ret')}
                Wait-Guest 'ZEROOS_P3_EXT2_PERSIST_WRITE_OK'
            } elseif ($PersistencePhase -eq 'update') {
                if (-not $BatchPersistence){throw 'Update requires batch capability'}
                Send-Keys @('p','e','r','s','i','s','t','b','a','t','c','h','u','p','d','a','t','e','ret')
                Wait-Guest 'ZEROOS_P3_EXT2_PERSIST_WRITE_OK'
            } elseif ($PersistencePhase -eq 'read') {
                if ($WorkspaceUser){Send-Keys @('p','e','r','s','i','s','t','w','o','r','k','r','e','a','d','ret')}
                elseif ($BinaryPersistence -or $BatchPersistence){Send-Keys @('p','e','r','s','i','s','t','b','i','n','a','r','y','r','e','a','d','ret')}
                else {Send-Keys @('p','e','r','s','i','s','t','r','e','a','d','ret')}
                Wait-Guest 'ZEROOS_P3_EXT2_PERSIST_READ_OK'
            } elseif ($WorkspaceJournal) {
                if ($PersistencePhase -eq 'cut'){
                    $keys=@('p','e','r','s','i','s','t','w','o','r','k')
                    switch($RecoveryCutWrites){
                        0 {$keys+=@('o','l','d')}
                        1 {$keys+=@('c','u','t')}
                        3 {$keys+=@('n','e','w')}
                        default {throw 'Invalid workspace cut'}
                    }
                    Send-Keys ($keys+@('ret'))
                    Wait-Guest 'ZEROOS_P3_WORKSPACE_CUT_READY'
                    End-Stage 'workspace_cut'
                    return # NO QMP quit.
                }elseif ($PersistencePhase -eq 'recover'){
                    if ($WorkspaceUser){
                        Send-Keys @('p','e','r','s','i','s','t','w','o','r','k','u','s','e','r','ret')
                        Wait-Guest 'ZEROOS_P3_WORKSPACE_WAIT_UI'
                        Send-Keys @('v','e','r','s','i','o','n','ret')
                        Wait-Guest 'ZEROOS_P3_WORKSPACE_UI_VERSION_OK'
                        Wait-Guest 'ZEROOS_P3_EXT2_PERSIST_WRITE_OK'
                    }else{
                        Send-Keys @('p','e','r','s','i','s','t','w','o','r','k','r','e','c','o','v','e','r','ret')
                        Wait-Guest 'ZEROOS_P3_WORKSPACE_RECOVER_READY'
                    }
                }elseif ($PersistencePhase -eq 'reject'){
                    Send-Keys @('p','e','r','s','i','s','t','w','o','r','k','r','e','j','e','c','t','ret')
                    Wait-Guest 'ZEROOS_P3_WORKSPACE_REJECT_READY'
                }else{throw 'Invalid workspace phase'}
            } elseif ($SectorJournal) {
                if ($PersistencePhase -eq 'cut'){
                    $keys=@('p','e','r','s','i','s','t','s','e','c','t','o','r')
                    switch ($RecoveryCutWrites){
                        0 {$keys+=@('o','l','d')}
                        5 {$keys+=@('c','u','t')}
                        11 {$keys+=@('n','e','w')}
                        default {throw 'Unsupported sector journal cut'}
                    }
                    Send-Keys ($keys+@('ret'))
                    Wait-Guest 'ZEROOS_P3_SECTOR_COLD_CUT_READY'
                    End-Stage 'sector_cold_cut'
                    return # NO QMP quit.
                } elseif ($PersistencePhase -eq 'recover'){
                    Send-Keys @('p','e','r','s','i','s','t','s','e','c','t','o','r','r','e','c','o','v','e','r','ret')
                    Wait-Guest 'ZEROOS_P3_SECTOR_COLD_RECOVER_READY'
                } elseif ($PersistencePhase -eq 'reject'){
                    Send-Keys @('p','e','r','s','i','s','t','s','e','c','t','o','r','r','e','j','e','c','t','ret')
                    Wait-Guest 'ZEROOS_P3_SECTOR_COLD_REJECT_READY'
                } else {throw 'Unsupported sector journal phase'}
            } elseif ($BinaryIntent) {
                if ($PersistencePhase -eq 'cut'){
                    $keys=@('p','e','r','s','i','s','t','i','n','t','e','n','t')
                    switch ($RecoveryCutWrites){
                        0 {$keys+=@('o','l','d')}
                        5 {$keys+=@('c','u','t')}
                        11 {$keys+=@('n','e','w')}
                        default {throw 'Unsupported binary intent cut'}
                    }
                    Send-Keys ($keys+@('ret'))
                    Wait-Guest 'ZEROOS_P3_EXT2_INTENT_CUT_READY'
                    End-Stage 'intent_cut'
                    return # NO QMP quit.
                } elseif ($PersistencePhase -eq 'recover'){
                    Send-Keys @('p','e','r','s','i','s','t','i','n','t','e','n','t','r','e','c','o','v','e','r','ret')
                    Wait-Guest 'ZEROOS_P3_EXT2_INTENT_ROLLBACK_READY'
                } elseif ($PersistencePhase -eq 'reject'){
                    Send-Keys @('p','e','r','s','i','s','t','i','n','t','e','n','t','r','e','j','e','c','t','ret')
                    Wait-Guest 'ZEROOS_P3_EXT2_INTENT_REJECT_READY'
                } else {throw 'Unsupported binary intent phase'}
            } elseif ($PersistencePhase -eq 'cut') {
                $keys=@('p','e','r','s','i','s','t','c','u','t')
                switch ($RecoveryCutWrites) {
                    1 {$keys+=@('o','n','e')}
                    3 {$keys+=@('s','p','a','r','s','e')}
                    5 {}
                    10 {$keys+=@('t','e','n')}
                    default {throw 'Unsupported recovery cut count'}
                }
                Send-Keys ($keys+@('ret'))
                Wait-Guest 'ZEROOS_P3_EXT2_CUT_READY'
                End-Stage 'recovery_cut'
                return # NO QMP quit. The retained host Process is killed.
            } elseif ($PersistencePhase -eq 'recut') {
                Send-Keys @('p','e','r','s','i','s','t','r','e','c','u','t','ret')
                Wait-Guest 'ZEROOS_P3_EXT2_ROLLBACK_CUT_READY'
                End-Stage 'recovery_recut'
                return # NO QMP quit. The retained host Process is killed again.
            } elseif ($PersistencePhase -eq 'reject') {
                Send-Keys @('p','e','r','s','i','s','t','r','e','j','e','c','t','ret')
                Wait-Guest 'ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY'
            } else {
                Send-Keys @('p','e','r','s','i','s','t','r','e','c','o','v','e','r','ret')
                Wait-Guest 'ZEROOS_P3_EXT2_ROLLBACK_READY'
            }
            Send-Qmp @{execute='quit'}
            End-Stage ('persistence_' + $PersistencePhase)
            return
        }
        if ($VerifyWhpx) {
            $accel = Send-Qmp @{execute='query-accelerators'}
            $accel | ConvertTo-Json -Depth 5 | Set-Content ($Log + '.accelerator.json')
            if ($accel.enabled -cne 'whpx') { throw 'WHPX was not the active accelerator' }
            Write-Host 'WHPX_ACTIVE_CONFIRMED'
        }
        Wait-Guest 'IDLE_TIMER_WAKE_OK'
        Send-Keys @('i','d','l','e','ret'); Wait-Guest 'IDLE_STATS_OK'
        End-Stage 'idle'
        Send-Keys @('s','m','p','ret'); Wait-Guest 'SMP_RUNTIME_PROBE_OK'
        End-Stage 'smp_runtime'
        if ($NormalOnly) {
            Send-Keys @('h','e','l','p','ret'); Wait-Guest 'TERMINAL_LIVE_HELP_OK'
            Send-Keys @('r','u','n','ret'); Wait-Guest 'APPS_LIVE_TERMINAL_OK'; Wait-Guest 'APPS_LIVE_RECLAIM_OK'
            Send-Keys @('s','p','a','w','n','ret'); Wait-Guest 'TASK SPAWN: 1000'
            Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest 'TASK 1000 EXITED'
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 1'
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY'
            Test-ResumeTasks 1001 1002 1
            Test-TimedTasks 1003 1004 2
            Test-BlockingTask 1005 4 2 3
            Test-ElfTasks 1008 1009 4
            # Real disk/VFS path, not cached app or RAM volume. Legacy fixture expects PID 47 and returns 1 for runtime PID.
            Send-Keys @('e','x','e','c','spc','slash','n','v','m','e','slash','d','i','s','k','a','p','p','dot','e','l','f','ret')
            Wait-Guest 'TASK ELF SPAWN: 1010'; Wait-Guest 'TASK ELF EXIT: 1010 STATUS: 1'
            Wait-Guest 'ZEROOS_P3_NVME_READ_QUIESCENT'
            Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 1' 3
            Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY' 7
            Send-Keys @('c','a','t','spc','slash','n','v','m','e','slash','h','e','l','l','o','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /nvme/hello.txt BYTES: 700 FNV32: 3835500681'
            Send-Keys @('c','a','t','spc','slash','f','a','t','3','2','slash','h','e','l','l','o','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /fat32/hello.txt BYTES: 900 FNV32: 451357409'
            Send-Keys @('c','a','t','spc','slash','n','t','f','s','slash','s','m','a','l','l','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /ntfs/small.txt BYTES: 18 FNV32: 1363038642'
            Send-Keys @('c','a','t','spc','slash','e','x','f','a','t','slash','c','o','n','t','i','g','u','o','u','s','spc','f','i','l','e','dot','b','i','n','ret'); Wait-Guest 'STORAGE LIVE READ: /exfat/contiguous file.bin BYTES: 4200 FNV32: 1533960653'
            Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=25}},@{type='rel';data=@{axis='y';value=15}})}}
            Wait-Guest 'MOUSE_LIVE_MOVE_OK'
            Send-Keys @('w','i','n','d','o','w','s','ret'); Wait-Guest 'WM_LIVE_OPEN_OK'; Wait-Guest 'VIRTIO_GPU_COMPOSITOR_READY_OK'
            Send-Keys @('esc'); Wait-Guest 'WM_LIVE_RETURN_OK'; Wait-Guest 'VIRTIO_GPU_COMPOSITOR_STOP_OK'
            Send-Keys @('f','i','l','e','s','ret'); Wait-Guest 'FILES_LIVE_OPEN_OK'
            Send-Keys @('esc'); Wait-Guest 'FILES_LIVE_RETURN_OK'
            Send-Keys @('g','p','u','ret'); Wait-Guest 'VIRTIO_GPU_2D_READY_OK'
            Send-Keys @('g','p','u','s','t','o','p','ret'); Wait-Guest 'VIRTIO_GPU_2D_STOP_OK'
            Test-ApRuntime
            Test-AutoRuntime
            Send-Keys @('s','h','e','l','l','ret'); Wait-Guest 'zsh> '
            Send-Keys @('e','c','h','o','spc','o','k','ret'); Wait-Guest "echo ok`r`nok"
            Send-Keys @('e','x','i','t','ret'); Wait-Guest 'ZEROOS_P4_FOREGROUND_RETURN STATE=EXITED STATUS=0'
            Wait-Guest 'ZEROOS_P4_FOREGROUND_READY'
            Send-Keys @('a','l','p','h','a','ret'); Wait-Guest 'ZEROOS_P6_ALPHA_THREE_VISIBLE'
            Send-Keys @('1'); Wait-Guest 'ZEROOS_P6_ALPHA_FOCUS SLOT=0'
            Send-Keys @('x'); Wait-Guest 'ZEROOS_P6_ALPHA_PRESENT SLOT=0 REV=2'
            Send-Keys @('2'); Wait-Guest 'ZEROOS_P6_ALPHA_FOCUS SLOT=1'
            Send-Keys @('f'); Wait-Guest 'ZEROOS_P6_ALPHA_CLIENT_END SLOT=1 STATE=FAULTED'
            Send-Keys @('3'); Wait-Guest 'ZEROOS_P6_ALPHA_FOCUS SLOT=2'
            Send-Keys @('x'); Wait-Guest 'ZEROOS_P6_ALPHA_PRESENT SLOT=2 REV=2'
            Send-Keys @('q'); Wait-Guest 'ZEROOS_P6_ALPHA_CLIENT_END SLOT=2 STATE=EXITED'
            # Real Ring 3 text editor through the modal launcher, no private input replay.
            Send-Keys @('tab','n','o','t','e','ret'); Wait-Guest 'REV=1 DIGEST=8078197951840761313'
            Send-Keys @('a'); Wait-Guest 'REV=2 DIGEST=10105399803863029536'
            Send-Keys @('b'); Wait-Guest 'REV=3 DIGEST=11927112175658972054'
            Send-Keys @('c'); Wait-Guest 'REV=4 DIGEST=217964361721926269'
            Send-Keys @('backspace'); Wait-Guest 'REV=5 DIGEST=11927112175658972054'
            Send-Keys @('d'); Wait-Guest 'REV=6 DIGEST=14762010211717204914'
            Send-Keys @('ret'); Wait-Guest 'REV=7 DIGEST=14762010211717204914'
            Send-Keys @('e'); Wait-Guest 'REV=8 DIGEST=15562750597307291127'
            Send-Keys @('tab','z','ret','esc'); Wait-Guest 'ZEROOS_P6_DESKTOP_MENU_CLOSED'
            Send-Keys @('tab','r','e','s','i','z','e','ret'); Wait-Guest 'ZEROOS_P6_DESKTOP_RESIZE SLOT=3 W=288 H=216'
            Wait-Guest 'ZEROOS_P6_DESKTOP_NOTE_RESTORED PID='
            Send-Keys @('tab','m','i','n','ret'); Wait-Guest 'ZEROOS_P6_DESKTOP_MINIMIZE SLOT=3'
            Send-Keys @('tab','n','o','t','e','ret'); Wait-Guest 'ZEROOS_P6_DESKTOP_ACTIVATE SLOT=3 PID='
            Send-Keys @('esc','n'); Wait-Guest 'ZEROOS_P6_DESKTOP_KEEP_NOTE'
            Send-Keys @('esc','y'); Wait-Guest 'ZEROOS_P6_DESKTOP_NOTE_END PID='
            $noteStart=(Get-Content -LiteralPath $Log -Raw).Length
            Send-Keys @('tab','n','o','t','e','ret'); Wait-Guest 'REV=1 DIGEST=8078197951840761313' 1 $noteStart
            Send-Keys @('esc','y'); Wait-Guest 'ZEROOS_P6_DESKTOP_NOTE_END PID=' 1 $noteStart
            Send-Keys @('tab','f','i','l','e','s','ret'); Wait-Guest 'ZEROOS_P6_FILES_LAUNCH PID='
            Wait-Guest 'REV=1 DIGEST=953846675998304368'
            Send-Keys @('ret'); Wait-Guest 'REV=2 DIGEST=2247672140135848244'
            Send-Keys @('n'); Wait-Guest 'REV=3 DIGEST=5622253842784076460'
            Send-Keys @('n'); Wait-Guest 'REV=4 DIGEST=14346006119841482314'
            Send-Keys @('ret'); Wait-Guest 'REV=5 DIGEST=5678714393575936955'
            Send-Keys @('b'); Wait-Guest 'REV=6 DIGEST=953846675998304368'
            Send-Keys @('q'); Wait-Guest 'ZEROOS_P6_FILES_END PID='
            Send-Keys @('esc'); Wait-Guest 'ZEROOS_P6_ALPHA_PROMPT_READY'
            Send-Keys @('p','k','g','spc','b','a','d','ret'); Wait-Guest 'ZEROOS_P4_PACKAGE_REJECTED'
            Send-Keys @('p','k','g','spc','s','e','r','v','i','c','e','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_READY'
            Send-Keys @('s','v','c','spc','s','t','a','t','u','s','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_WAITING'
            Send-Keys @('s','v','c','spc','p','i','n','g','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_PONG'
            $shellStart=(Get-Content -LiteralPath $Log -Raw).Length
            Send-Keys @('p','k','g','spc','s','h','e','l','l','ret'); Wait-Guest 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=SHELL'
            Wait-Guest 'zsh> ' 1 $shellStart
            Send-Keys @('e','c','h','o','spc','d','i','s','k','ret'); Wait-Guest "echo disk`r`ndisk"
            Send-Keys @('e','x','i','t','ret'); Wait-Guest 'ZEROOS_P4_FOREGROUND_RETURN STATE=EXITED STATUS=0' 2
            Wait-Guest 'ZEROOS_P4_FOREGROUND_READY' 2
            Send-Keys @('p','k','g','spc','c','a','t','ret'); Wait-Guest 'ZEROOS_P4_PACKAGE_ADMITTED ROLE=CAT'; Wait-Guest 'cat path> '
            Send-Keys @('slash','f','a','t','3','2','slash','p','k','g','i','n','f','o','dot','t','x','t','ret'); Wait-Guest 'ZEROOS_P4_DISK_FILE_CONTENT'
            Wait-Guest 'ZEROOS_P4_FOREGROUND_RETURN STATE=EXITED STATUS=0' 3; Wait-Guest 'ZEROOS_P4_FOREGROUND_READY' 3
            Send-Keys @('s','v','c','spc','s','t','a','t','u','s','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_WAITING' 2
            Send-Keys @('s','v','c','spc','p','i','n','g','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_PONG' 2
            Send-Keys @('s','v','c','spc','s','t','o','p','ret'); Wait-Guest 'ZEROOS_P4_SERVICE_RETURN STATE=EXITED STATUS=0'
            Send-Keys @('s','v','c','spc','s','t','a','t','u','s','ret'); Wait-Guest 'SERVICE: STOPPED'
            End-Stage 'normal_runtime'
            if ($Endurance) {Test-Endurance; End-Stage 'endurance'}
            return
        }
        if ($BenchmarkOnly) {
            Send-Keys @('g','p','u','b','e','n','c','h','ret'); Wait-Guest 'VIRTIO_GPU_BENCHMARK_OK'
            End-Stage 'benchmark'
            Test-3D
            return
        }
        Send-Keys @('h','e','l','x','backspace','p','ret')
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='x';value=25}},@{type='rel';data=@{axis='y';value=15}})}}
        Wait-Guest 'MOUSE_LIVE_MOVE_OK'
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$true}})}}
        Wait-Guest 'MOUSE_LIVE_PRESS_OK'
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$false}})}}
        Wait-Guest 'MOUSE_LIVE_RELEASE_OK'
        Send-Keys @('d','e','s','k','t','o','p','ret')
        Wait-Guest 'DESKTOP_LIVE_OPEN_OK'
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$true}})}}
        Wait-Guest 'DESKTOP_LIVE_INFO_OK'
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$false}})}}
        Start-Sleep -Milliseconds 150
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='rel';data=@{axis='y';value=90}})}}
        Start-Sleep -Milliseconds 150
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$true}})}}
        Wait-Guest 'DESKTOP_LIVE_TERMINAL_OK'
        Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$false}})}}
        Start-Sleep -Milliseconds 150
        Send-Keys @('h','e','l','p','ret')
        Wait-Guest 'DESKTOP_LIVE_RESUME_OK'
        End-Stage 'terminal_desktop'
        function Send-Button([bool]$down) {
            Send-Qmp @{execute='input-send-event';arguments=@{events=@(@{type='btn';data=@{button='left';down=$down}})}}
            Start-Sleep -Milliseconds 200
        }
        function Move-Pointer([int]$dx,[int]$dy) {
            while ($dx -ne 0 -or $dy -ne 0) {
                $x=[Math]::Max(-90,[Math]::Min(90,$dx)); $y=[Math]::Max(-90,[Math]::Min(90,$dy)); $dx-=$x; $dy-=$y
                $events=@()
                if ($x -ne 0) {$events+=@{type='rel';data=@{axis='x';value=$x}}}
                if ($y -ne 0) {$events+=@{type='rel';data=@{axis='y';value=$y}}}
                Send-Qmp @{execute='input-send-event';arguments=@{events=$events}}
                Start-Sleep -Milliseconds 250
            }
        }
        function Click-Wm([string]$marker) { Send-Button $true; Wait-Guest $marker; Send-Button $false }
        function Capture-Compositor([string]$stage) {
            $w=1280; $h=800
            $coords=[regex]::Matches((Get-Content -LiteralPath $Log -Raw),'(?m)^VIRTIO GPU COMPOSITOR CURSOR: (\d+) (\d+)\r?$')
            if ($coords.Count -eq 0) {throw 'Missing compositor cursor coordinates'}
            $cx=[int]$coords[$coords.Count-1].Groups[1].Value; $cy=[int]$coords[$coords.Count-1].Groups[2].Value
            if ($cx -lt 0 -or $cx -ge $w -or $cy -lt 0 -or $cy -ge $h) {throw 'Cursor outside compositor'}
            Start-Sleep -Milliseconds 150
            $gpuPath=[IO.Path]::GetFullPath($Log + '.wm-' + $stage + '.gpu.ppm')
            $gopPath=[IO.Path]::GetFullPath($Log + '.wm-' + $stage + '.gop.ppm')
            Remove-Item -LiteralPath $gpuPath,$gopPath -ErrorAction SilentlyContinue
            Send-Qmp @{execute='screendump';arguments=@{filename=$gpuPath;device='zero_gpu';head=0;format='ppm'}}
            Send-Qmp @{execute='screendump';arguments=@{filename=$gopPath;format='ppm'}}
            function Read-Pixels([string]$path) {
                $bytes=[IO.File]::ReadAllBytes($path)
                $prefix=[Text.Encoding]::ASCII.GetString($bytes,0,[Math]::Min(80,$bytes.Length))
                $header=[regex]::Match($prefix,'\AP6\s+1280\s+800\s+255\r?\n')
                if (-not $header.Success -or $bytes.Length -ne ($header.Length+3*$w*$h)) {throw 'Compositor PPM dimensions/size mismatch'}
                $pixels=New-Object byte[] (3*$w*$h)
                [Array]::Copy($bytes,$header.Length,$pixels,0,$pixels.Length)
                return ,$pixels
            }
            $a=Read-Pixels $gpuPath; $b=Read-Pixels $gopPath
            function Check-Pixel([int]$x,[int]$y,[int]$rgb) {
                $i=3*($y*$w+$x)
                $actual=([int]$a[$i] -shl 16) -bor ([int]$a[$i+1] -shl 8) -bor [int]$a[$i+2]
                if ($actual -ne $rgb) {throw "Compositor $stage pixel mismatch at $x,$y"}
            }
            Check-Pixel 0 48 0x101c2c
            if ($stage -eq 'initial') {Check-Pixel 502 382 0x30465a; Check-Pixel 582 312 0x32766c}
            else {Check-Pixel 502 382 0x101c2c; Check-Pixel 532 402 0x32766c; Check-Pixel 582 312 0x30465a}
            $digest=(Get-FileHash -LiteralPath $gpuPath -Algorithm SHA256).Hash
            for ($yy=$cy; $yy -lt [Math]::Min($cy+16,$h); $yy++) {
                $start=3*($yy*$w+$cx); $length=3*([Math]::Min($cx+10,$w)-$cx)
                [Array]::Clear($a,$start,$length); [Array]::Clear($b,$start,$length)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {
                $ah=[Convert]::ToBase64String($sha.ComputeHash($a)); $bh=[Convert]::ToBase64String($sha.ComputeHash($b))
                if ($ah -cne $bh) {throw 'VirtIO compositor differs from GOP outside cursor'}
            } finally {$sha.Dispose()}
            Write-Host ('VIRTIO_GPU_QMP_COMPOSITOR_OK ' + $stage + ' ' + $digest)
            return $digest
        }
        Send-Keys @('w','i','n','d','o','w','s','ret'); Wait-Guest 'WM_LIVE_OPEN_OK'
        Wait-Guest 'VIRTIO_GPU_COMPOSITOR_READY_OK'
        $initialGpu=Capture-Compositor 'initial' 
        Click-Wm 'WM_LIVE_FOCUS_OK'
        Move-Pointer -125 -110; Send-Button $true; Move-Pointer 30 20; Send-Button $false; Wait-Guest 'WM_LIVE_DRAG_OK'
        Wait-Guest 'VIRTIO_GPU_COMPOSITOR_UPDATE_OK'
        if ((Capture-Compositor 'drag') -ceq $initialGpu) {throw 'Compositor did not change'}
        Move-Pointer 172 0; Click-Wm 'WM_LIVE_MINIMIZE_OK'
        Move-Pointer -222 155; Click-Wm 'WM_LIVE_RESTORE_OK'
        Move-Pointer 254 -155; Click-Wm 'WM_LIVE_CLOSE_OK'
        Send-Keys @('esc'); Wait-Guest 'WM_LIVE_RETURN_OK'; Wait-Guest 'VIRTIO_GPU_COMPOSITOR_STOP_OK'
        $gpuLog=Get-Content -LiteralPath $Log -Raw
        if ([regex]::Matches($gpuLog,'(?m)^VIRTIO_GPU_COMPOSITOR_UPDATE_OK\r?$').Count -lt 5 -or $gpuLog -match 'VIRTIO GPU COMPOSITOR UPDATE FAILED|VIRTIO GPU DMA DISABLE FAILED|VIRTIO GPU RESET FAILED') {throw 'GPU compositor lifecycle regression'}
        Send-Keys @('h','e','l','p','ret'); Wait-Guest 'WM_LIVE_RESUME_OK'
        End-Stage 'windows'
        Send-Keys @('r','u','n','ret'); Wait-Guest 'APPS_LIVE_TERMINAL_OK'
        Send-Keys @('a','p','p','s','ret'); Wait-Guest 'APPS_LIVE_OPEN_OK'
        Move-Pointer -100 0; Click-Wm 'APPS_LIVE_GUI_OK'
        Send-Keys @('esc'); Wait-Guest 'APPS_LIVE_RETURN_OK'
        Send-Keys @('h','e','l','p','ret'); Wait-Guest 'APPS_LIVE_RESUME_OK'
        Send-Keys @('f','i','l','e','s','ret'); Wait-Guest 'FILES_LIVE_OPEN_OK'
        Move-Pointer 0 -173; Click-Wm 'FILES_LIVE_PREVIEW_OK'
        Move-Pointer 0 24; Click-Wm 'FILES_LIVE_EMPTY_OK'
        Move-Pointer 0 24; Click-Wm 'FILES_LIVE_CORRUPT_OK'
        Send-Keys @('esc'); Wait-Guest 'FILES_LIVE_RETURN_OK'
        Send-Keys @('h','e','l','p','ret'); Wait-Guest 'FILES_LIVE_RESUME_OK' 
        End-Stage 'apps_files'
        Send-Keys @('w','r','i','t','e','c','h','e','c','k','ret'); Wait-Guest 'STORAGE_WRITE_SELF_TEST_OK'
        Send-Keys @('c','a','t','spc','slash','n','v','m','e','slash','h','e','l','l','o','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /nvme/hello.txt BYTES: 700 FNV32: 3835500681'
        Send-Keys @('c','a','t','spc','slash','f','a','t','3','2','slash','h','e','l','l','o','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /fat32/hello.txt BYTES: 900 FNV32: 451357409'
        Send-Keys @('c','a','t','spc','slash','n','t','f','s','slash','s','m','a','l','l','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /ntfs/small.txt BYTES: 18 FNV32: 1363038642'
        Send-Keys @('c','a','t','spc','slash','e','x','f','a','t','slash','c','o','n','t','i','g','u','o','u','s','spc','f','i','l','e','dot','b','i','n','ret'); Wait-Guest 'STORAGE LIVE READ: /exfat/contiguous file.bin BYTES: 4200 FNV32: 1533960653'
        Send-Keys @('c','a','t','spc','slash','n','v','m','e','slash','m','i','s','s','i','n','g','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE ERROR: MISSING'
        Send-Keys @('s','a','v','e','spc','h','e','l','l','o','spc','z','e','r','o','o','s','ret'); Wait-Guest 'FILE_SAVE_SELF_TEST_OK'
        Send-Keys @('c','a','t','spc','slash','n','v','m','e','slash','s','a','v','e','dot','t','x','t','ret'); Wait-Guest 'STORAGE LIVE READ: /nvme/save.txt BYTES: 64 FNV32: 1510907785'
        Send-Keys @('r','e','f','r','e','s','h','ret'); Wait-Guest 'STORAGE_LIVE_REFRESH_OK'
        End-Stage 'storage'
        Send-Keys @('s','e','t','t','i','n','g','s','ret'); Wait-Guest 'SETTINGS_OPEN_OK'
        Click-Wm 'SETTINGS_THEME_LIGHT_OK'
        Send-Keys @('2'); Wait-Guest 'SETTINGS_SPEED_2X_OK'
        Send-Keys @('s'); Wait-Guest 'SETTINGS_SAVE_OK'
        Send-Keys @('r'); Wait-Guest 'SETTINGS_RESET_OK'
        Send-Keys @('l'); Wait-Guest 'SETTINGS_LOAD_LIGHT_2X_OK'
        Send-Keys @('esc'); Wait-Guest 'SETTINGS_RETURN_OK'
        End-Stage 'settings'
        Send-Keys @('g','f','x','ret'); Wait-Guest 'GFX_LIVE_OPEN_OK'
        Send-Keys @('esc'); Wait-Guest 'GFX_RETURN_OK'
        End-Stage 'ring3_graphics'
        Send-Keys @('g','p','u','ret'); Wait-Guest 'VIRTIO_GPU_2D_READY_OK'
        $dump = [IO.Path]::GetFullPath($Log + '.gpu.ppm')
        Remove-Item -LiteralPath $dump -ErrorAction SilentlyContinue
        try {
            Send-Qmp @{execute='screendump';arguments=@{filename=$dump;device='zero_gpu';head=0;format='ppm'}}
            $bytes = [IO.File]::ReadAllBytes($dump)
            $prefix = [Text.Encoding]::ASCII.GetString($bytes,0,[Math]::Min(80,$bytes.Length))
            $header = [regex]::Match($prefix,'\AP6\s+64\s+64\s+255\r?\n')
            if (-not $header.Success -or $bytes.Length -ne ($header.Length + 12288)) { throw 'VirtIO GPU PPM dimensions/size mismatch' }
            for ($y=0; $y -lt 64; $y++) {
                for ($x=0; $x -lt 64; $x++) {
                    $i=$header.Length+3*($y*64+$x)
                    $r=0; $g=0; $b=0
                    if (($x -lt 32 -and $y -lt 32) -or ($x -ge 32 -and $y -ge 32)) {$r=255}
                    if ($x -ge 32) {$g=255}
                    if ($y -ge 32) {$b=255}
                    if ($bytes[$i] -ne $r -or $bytes[$i+1] -ne $g -or $bytes[$i+2] -ne $b) { throw "VirtIO GPU pixel mismatch: $x,$y" }
                }
            }
            Write-Host ('VIRTIO_GPU_QMP_PIXELS_OK 4096 SHA256 ' + (Get-FileHash -LiteralPath $dump -Algorithm SHA256).Hash)
        } finally {
            Send-Keys @('g','p','u','s','t','o','p','ret'); Wait-Guest 'VIRTIO_GPU_2D_STOP_OK'
        }
        End-Stage 'gpu_scanout'
        Send-Keys @('g','p','u','b','e','n','c','h','ret'); Wait-Guest 'VIRTIO_GPU_BENCHMARK_OK'
        End-Stage 'benchmark'
        Test-3D
        Send-Keys @('s','p','a','w','n','ret'); Wait-Guest 'TASK SPAWN: 1000'
        Send-Keys @('s','p','a','w','n','ret'); Wait-Guest 'TASK SPAWN: 1001'
        Send-Keys @('p','s','ret'); Wait-Guest 'TASK 1000 READY'; Wait-Guest 'TASK 1001 READY'
        Send-Keys @('d','i','s','p','a','t','c','h','ret'); Wait-Guest 'TASK 1000 EXITED'
        Send-Keys @('k','i','l','l','spc','1','0','0','1','ret'); Wait-Guest 'TASK 1001 CANCELLED'
        Send-Keys @('r','e','a','p','ret'); Wait-Guest 'TASK REAPED: 2'
        Send-Keys @('p','s','ret'); Wait-Guest 'TASK TABLE EMPTY'
        Test-ResumeTasks 1002 1003 2
        Test-TimedTasks 1004 1005 3
        Test-BlockingTask 1006 4 1 4
        Test-ElfTasks 1009 1010 5
        Test-ApRuntime
        Test-AutoRuntime
        End-Stage 'process_table'
    } finally {
        if ($null -ne $keyWait) { $keyWait.Dispose() }
        $client.Dispose()
        ('{0} key_calls={1} key_rpc_ms={2:F2} key_sleep_ms={3:F2} key_hold_ms={4} key_gap_ms={5} key_timer={6}' -f ([IO.Path]::GetFileName($Log)),$keyStats.Calls,$keyStats.RpcMs,$keyStats.SleepMs,$keyHold,$keyGap,$keyTimerMode) | Add-Content 'logs/test-timing.txt'
        $line = ('{0} guest_wait_calls={1} guest_wait_polls={2} guest_wait_ms={3:F2} guest_poll_ms={4} guest_log_reads={5} guest_high_resolution_poll={6}' -f ([IO.Path]::GetFileName($Log)),$waitStats.Calls,$waitStats.Polls,$waitStats.Milliseconds,$pollMs,$waitStats.Reads,$fastPollTimer)
        $line | Add-Content 'logs/test-timing.txt'
    }
}
