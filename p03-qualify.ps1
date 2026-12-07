# P0.3: qualify the current newly built EFI, not the previously pinned 0.28.3 EFI.
# Optional legacy diagnostic-profile repetition via smoke.ps1 -RepeatP03. All disks are private copies.
param([string]$QemuPath, [string]$Firmware, [string]$FirmwareVars, [switch]$Trace)
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
. "$PSScriptRoot/firmware.ps1"
$baseline=Get-Content -LiteralPath 'tests/p03-baseline.json' -Raw | ConvertFrom-Json
$markers=@(Get-Content -LiteralPath 'tests/p03-smp-markers.txt' | Where-Object { $_ })
$folder='logs/p03-qualification-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$rows=@()
# Default uses visible SDL and diagnostic boot; no QMP or reset tracing.
# Optional Trace preserves bounded diagnostics for subsequent investigations.
function Get-TracePort {
    $listener=[System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback,0)
    $listener.Start()
    try { ([System.Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
}
function Save-BootFailure([int]$Port, [string]$Name, $Process) {
    $diag="$Name.failure.txt"
    try {
        $Process.Refresh()
        $cpu0=$Process.TotalProcessorTime.TotalMilliseconds
        $sample=[Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Milliseconds 250
        $Process.Refresh()
        @("pid=$($Process.Id)","has_exited=$($Process.HasExited)","window_handle=$($Process.MainWindowHandle)","working_set=$($Process.WorkingSet64)","thread_count=$($Process.Threads.Count)","host_cpu_delta_ms=$($Process.TotalProcessorTime.TotalMilliseconds-$cpu0)","sample_wall_ms=$($sample.Elapsed.TotalMilliseconds)") | Set-Content -LiteralPath $diag -Encoding UTF8
    } catch { ('Process sample error: '+$_.Exception.Message) | Add-Content -LiteralPath $diag }
    $client=[System.Net.Sockets.TcpClient]::new()
    try {
        $connect=$client.ConnectAsync('127.0.0.1',$Port)
        if (-not $connect.Wait(1500)) { throw 'QMP connect timeout' }
        $stream=$client.GetStream(); $stream.WriteTimeout=1500
        $reader=[System.IO.StreamReader]::new($stream)
        $writer=[System.IO.StreamWriter]::new($stream,[System.Text.UTF8Encoding]::new($false)); $writer.AutoFlush=$true
        function Read-TraceReply([int]$Remaining) {
            if ($Remaining -le 0) { throw 'QMP reply timeout' }
            $pending=$reader.ReadLineAsync()
            if (-not $pending.Wait($Remaining)) { throw 'QMP reply timeout' }
            $line=$pending.Result
            if ($null -eq $line) { throw 'QMP disconnected' }
            $line | Add-Content -LiteralPath "$Name.qmp.jsonl" -Encoding UTF8
            $line | ConvertFrom-Json
        }
        $greeting=Read-TraceReply 1500
        if (-not $greeting.QMP) { throw 'Invalid QMP greeting' }
        function Send-TraceRequest($Request) {
            $json=$Request | ConvertTo-Json -Depth 6 -Compress
            ('request='+$json) | Add-Content -LiteralPath $diag
            $writer.WriteLine($json)
            $deadline=[Diagnostics.Stopwatch]::StartNew()
            do {
                $reply=Read-TraceReply ([int][math]::Max(0,2000-$deadline.ElapsedMilliseconds))
                if ($reply.PSObject.Properties['return'] -or $reply.PSObject.Properties['error']) { return $reply }
            } while ($deadline.ElapsedMilliseconds -lt 2000)
            throw 'QMP command timeout'
        }
        $cap=Send-TraceRequest @{execute='qmp_capabilities'}
        if ($cap.PSObject.Properties['error']) { throw 'QMP capabilities rejected' }
        foreach ($request in @(
            @{execute='query-status'},
            @{execute='query-cpus-fast'},
            @{execute='human-monitor-command';arguments=@{ 'command-line'='info registers' }},
            @{execute='screendump';arguments=@{filename="$Name.failure.ppm";format='ppm'}},
            @{execute='human-monitor-command';arguments=@{ 'command-line'='info block' }}
        )) { $reply=Send-TraceRequest $request; ($reply | ConvertTo-Json -Depth 12 -Compress) | Add-Content -LiteralPath $diag }
    } catch { ('QMP capture error: '+$_.Exception.Message) | Add-Content -LiteralPath $diag }
    finally { $client.Dispose() }
}
function Hash-File([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash }
function Read-Serial([string]$Path) { try { [string](Get-Content -LiteralPath $Path -Raw -ErrorAction Stop) } catch { '' } }
$protected=@{'esp/EFI/BOOT/BOOTX64.EFI'=(Hash-File 'esp/EFI/BOOT/BOOTX64.EFI'); 'fixtures/read-test.img'=$baseline.fixtures.'read-test.img'; 'fixtures/nvme-test.img'=$baseline.fixtures.'nvme-test.img'; 'fixtures/nvme-ext2-test.img'=$baseline.fixtures.'nvme-ext2-test.img'}
function Check-Protected {
    foreach ($path in $protected.Keys) { if ((Hash-File $path) -ne $protected[$path]) { throw "Protected EFI/fixture changed: $path" } }
}
try {
    $pair=Get-ZeroFirmware -QemuPath $QemuPath -Firmware $Firmware -FirmwareVars $FirmwareVars
    $version=(Select-String -LiteralPath 'Cargo.toml' -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+)"$' | Select-Object -First 1).Matches[0].Groups[1].Value
    $meta=[ordered]@{phase='P0.3';version=$version;efi_sha256=$protected['esp/EFI/BOOT/BOOTX64.EFI'];qemu=$pair.Qemu;qemu_sha256=(Hash-File $pair.Qemu);firmware_code_sha256=(Hash-File $pair.Code);firmware_vars_sha256=(Hash-File $pair.Vars);repeats=10;timeout_s=30;accel='tcg';visible=$true;display='sdl,gl=off';qmp=[bool]$Trace;qmp_connect_on_failure_only=[bool]$Trace;cpu_reset_trace=[bool]$Trace;host_logical_processors=[Environment]::ProcessorCount;note='Ordinary SDL arguments by default; optional Trace adds QMP/reset log. Diagnostic boot profile, automated launch, not GUI button presses.'}
    $meta | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath "$folder/metadata.json" -Encoding UTF8
    & $pair.Qemu --version | Set-Content -LiteralPath "$folder/qemu-version.txt" -Encoding UTF8
    foreach ($key in @('qemu_sha256','firmware_code_sha256','firmware_vars_sha256')) { if ($meta[$key] -ne $baseline.$key) { throw "P0.3 reproduction environment differs: $key. Original pinned QEMU/UEFI required for qualification." } }
    # Fail explicitly if this pinned QEMU cannot use SDL. Never silently fall back.
    $displayHelp = & $pair.Qemu -display help
    $displayExit = $LASTEXITCODE
    $displayHelp | Set-Content -LiteralPath "$folder/display-backends.txt" -Encoding UTF8
    if ($displayExit -ne 0 -or ($displayHelp -join "`n") -notmatch '(?m)^\s*sdl\s*$') { throw 'Pinned QEMU does not advertise SDL; no automatic display fallback.' }
    Check-Protected
    foreach ($profile in @(@{Ram=256;Cpu=1},@{Ram=512;Cpu=2},@{Ram=2048;Cpu=4})) {
        for ($round=1;$round -le 10;$round++) {
            $name="$folder/r$round-cpu$($profile.Cpu)"
            $serial="$name.serial.log"; $err="$name.stderr.log"; $out="$name.stdout.log"
            $flash=$null; $proc=$null; $tracePort=0; $state='HOST_ERROR'; $reason=''; $elapsed=0
            Write-Host "P0.3 visible SDL TCG $($profile.Cpu) CPU: $round/10"
            try {
                $flash=New-ZeroFlash -Pair $pair
                $argsLine="-machine q35 -accel tcg -m $($profile.Ram)M -smp $($profile.Cpu) -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $($flash.Nvme) -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -display sdl,gl=off -serial file:$serial -monitor none -no-reboot -no-shutdown"
                if ($Trace) {
                    $tracePort=Get-TracePort
                    $argsLine += " -qmp tcp:127.0.0.1:${tracePort},server=on,wait=off -d cpu_reset -D $name.reset.log"
                }
                $argsLine | Set-Content -LiteralPath "$name.args.txt" -Encoding UTF8
                $watch=[Diagnostics.Stopwatch]::StartNew()
                $proc=Start-Process -FilePath $pair.Qemu -ArgumentList $argsLine -WorkingDirectory $PSScriptRoot -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
                $state='TIMEOUT'; $reason='No complete terminal prompt before deadline'
                while ($watch.Elapsed.TotalSeconds -lt 30) {
                    [string]$s=Read-Serial $serial
                    if ($s -match 'ZEROOS PANIC|CPU_FATAL|(?m)^[A-Z_]+_SELF_TEST_FAILED\s*$') { $state='GUEST_FAIL'; $reason='Guest failure marker'; break }
                    if ($s -match 'ZEROOS_KERNEL_READY\s+zero> ' -and $s -match '(?m)^IDLE_TIMER_WAKE_OK\s*$|zero> IDLE_TIMER_WAKE_OK') {
                        $missing=@($markers | Where-Object { $s -notmatch ('(?m)^'+[regex]::Escape($_)+'\s*$') })
                        $verPattern='ZEROOS '+[regex]::Escape($version)+': UEFI ENTRY'
                        $onlinePattern='(?m)^SMP ONLINE CPUS: '+$profile.Cpu+'\s*$'
                        $discoverPattern='(?m)^SMP DISCOVERED CPUS: '+$profile.Cpu+'\s*$'
                        if ($missing.Count -eq 0 -and $s -match 'BOOT_MODE_DIAGNOSTIC' -and $s -match $verPattern -and $s -match $onlinePattern -and $s -match $discoverPattern -and $s -match '(?m)^VIRTIO_GPU_DMA_STOP_OK\s*$' -and $s -match '(?m)^VIRTIO GPU BOOT DMA QUIESCE RESULT: 1\s*$') { $state='BOOT_PASS'; $reason='All SMP markers, GPU DMA quiesce/reset and terminal timer wake' }
                        else { $state='INVALID_BOOT'; $reason='Wrong version/count, GPU teardown or missing SMP markers: '+($missing -join ',') }
                        break
                    }
                    if ($proc.HasExited) { $state='EARLY_EXIT'; $reason="QEMU exited: $($proc.ExitCode)"; break }
                    Start-Sleep -Milliseconds 50
                }
                $elapsed=$watch.Elapsed.TotalMilliseconds
            } catch { $state='HOST_ERROR'; $reason=$_.Exception.Message }
            finally {
                if ($proc) {
                    try {
                        if ($state -ne 'BOOT_PASS' -and -not $proc.HasExited) {
                            if ($Trace) { Save-BootFailure -Port $tracePort -Name $name -Process $proc }
                            else {
                                $proc.Refresh()
                                @("pid=$($proc.Id)","window_handle=$($proc.MainWindowHandle)","cpu_ms=$($proc.TotalProcessorTime.TotalMilliseconds)","thread_count=$($proc.Threads.Count)",'No QMP/reset trace in ordinary qualification') | Set-Content -LiteralPath "$name.failure.txt" -Encoding UTF8
                            }
                        }
                    } catch { ('Failure capture error: '+$_.Exception.Message) | Add-Content -LiteralPath "$name.failure.txt" }
                    finally { if (-not $proc.HasExited) { $proc.Kill() }; $proc.WaitForExit(); $proc.Dispose() }
                }
                if ($flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            }
            [string]$s=Read-Serial $serial
            $last=(@($s -split '\r?\n' | Where-Object { $_.Trim() } | Select-Object -Last 1) -join '')
            $stderrBytes=0
            if (Test-Path -LiteralPath $err) { $stderrBytes=(Get-Item -LiteralPath $err).Length }
            if ($state -eq 'BOOT_PASS' -and $stderrBytes -gt 0) { $state='BOOT_WITH_STDERR'; $reason='Review QEMU stderr' }
            $rows += [pscustomobject][ordered]@{round=$round;ram_mib=$profile.Ram;vcpu=$profile.Cpu;state=$state;elapsed_ms=[math]::Round($elapsed,2);last_serial=$last;stderr_bytes=$stderrBytes;reason=$reason}
            $rows | Export-Csv -LiteralPath "$folder/results.csv" -NoTypeInformation -Encoding UTF8
            Write-Host "$state | $last"
            Check-Protected
            if ($state -ne 'BOOT_PASS') { throw 'P0.3 qualification stopped at first failed boot; inspect the last serial trace.' }
        }
    }
    if ($Trace) { 'P0.3 INSTRUMENTED SDL VISIBLE BOOTS 30/30 PASS; FULL regression still required; original no-QMP symptom not proven fixed' | Set-Content -LiteralPath "$folder/status.txt" }
    else { 'P0.3 DIAGNOSTIC SDL VISIBLE BOOTS 30/30 PASS; no QMP or reset trace; FULL regression still required; root cause not proven' | Set-Content -LiteralPath "$folder/status.txt" }
} catch {
    ('P0.3 FAIL: '+$_.Exception.Message) | Set-Content -LiteralPath "$folder/status.txt"
    throw
}
