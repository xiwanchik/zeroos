# P0.2: measure existing verified builds; no install, build or host configuration changes.
param([string]$VersionsRoot='D:\ZeroOS_Developer\versions', [string]$BaselineRoot='', [string]$CandidateRoot='', [string]$QemuPath='', [string]$Firmware='', [string]$FirmwareVars='')
$ErrorActionPreference='Stop'
. "$PSScriptRoot/firmware.ps1"
function Find-Build([string]$Version,[string]$Explicit) {
    $roots = if ($Explicit) { @(Get-Item -LiteralPath $Explicit) } else {
        @(Get-Item -LiteralPath $PSScriptRoot) + @(Get-ChildItem -LiteralPath $VersionsRoot -Directory -ErrorAction Stop | Sort-Object LastWriteTime -Descending)
    }
    foreach ($root in $roots) {
        $manifest=Join-Path $root.FullName 'Cargo.toml'; $efi=Join-Path $root.FullName 'esp/EFI/BOOT/BOOTX64.EFI'
        if ((Test-Path -LiteralPath $manifest -PathType Leaf) -and (Test-Path -LiteralPath $efi -PathType Leaf) -and ((Get-Content -LiteralPath $manifest -Raw) -match ('(?m)^version\s*=\s*"'+[regex]::Escape($Version)+'"\s*$'))) {
            return [pscustomobject]@{Version=$Version;Root=$root.FullName;Efi=$efi;SHA=(Get-FileHash -LiteralPath $efi -Algorithm SHA256).Hash}
        }
    }
    throw "Built ZeroOS $Version not found. Keep the previously tested version in ZeroOS Developer or pass its folder explicitly."
}
$old=Find-Build '0.28.2' $BaselineRoot
$new=Find-Build '0.28.3' $CandidateRoot
$pair=Get-ZeroFirmware -QemuPath $QemuPath -Firmware $Firmware -FirmwareVars $FirmwareVars
Set-Location -LiteralPath $new.Root
$stamp=Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$folder="logs/P0.2-idle-$stamp"
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$results=@()
$logical=[Environment]::ProcessorCount
$fixtureSHA=@{}
foreach ($f in @('read-test.img','nvme-test.img')) {
    $a=(Get-FileHash -LiteralPath (Join-Path $old.Root "fixtures/$f") -Algorithm SHA256).Hash
    $b=(Get-FileHash -LiteralPath (Join-Path $new.Root "fixtures/$f") -Algorithm SHA256).Hash
    if ($a -cne $b) { throw "Different fixtures: $f" }
    $fixtureSHA[$f]=$b
}
$metadata=[ordered]@{ phase='P0.2'; ram_mib=512; vcpu=2; accel='tcg'; display='none (same GOP terminal)'; sample_seconds=5; warmup_seconds=1; runs_per_version=5; host_logical_processors=$logical; host_os=[Environment]::OSVersion.VersionString; qemu=$pair.Qemu; qemu_sha256=(Get-FileHash -LiteralPath $pair.Qemu -Algorithm SHA256).Hash; firmware_code_sha256=(Get-FileHash -LiteralPath $pair.Code -Algorithm SHA256).Hash; firmware_vars_sha256=(Get-FileHash -LiteralPath $pair.Vars -Algorithm SHA256).Hash; baseline=$old; candidate=$new; fixtures=$fixtureSHA }
$metadata | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath "$folder/metadata.json" -Encoding UTF8
function Read-Serial([string]$Path) { try { return [string](Get-Content -LiteralPath $Path -Raw -ErrorAction Stop) } catch { return '' } }
function Wait-Serial([string]$Path,[string]$Pattern,[int]$Offset=0,[int]$TimeoutMs=10000) {
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while ($watch.ElapsedMilliseconds -lt $TimeoutMs) {
        # Get-Content -Raw can return null for a newly created empty serial log.
        [string]$s=Read-Serial $Path
        if (-not [string]::IsNullOrEmpty($s) -and $s.Length -ge $Offset -and $s.Substring($Offset) -match $Pattern) { return $s }
        if ($s -match 'ZEROOS PANIC|CPU_FATAL|SMP_SELF_TEST_FAILED|SMP_DISCOVERY_FAILED') { throw "Guest failure: $Path" }
        Start-Sleep -Milliseconds 5
    }
    throw "Serial timeout ($Pattern): $Path"
}
function Measure-One($Build,[int]$PairIndex) {
    $name="$folder/pair$PairIndex-$($Build.Version)"
    $serial="$name.serial.log"; $err="$name.stderr.log"; $out="$name.stdout.log"
    $flash=New-ZeroFlash -Pair $pair -LegacyNvme
    $proc=$null; $client=$null
    try {
        # Only the private ESP copy is replaced, never either existing build.
        Copy-Item -LiteralPath $Build.Efi -Destination "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Force
        $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
        $listener.Start(); try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
        $argsLine="-machine q35 -accel tcg -m 512M -smp 2 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $($flash.Nvme) -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$serial -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown"
        $argsLine | Set-Content -LiteralPath "$name.args.txt"
        $boot=[Diagnostics.Stopwatch]::StartNew()
        $proc=Start-Process -FilePath $pair.Qemu -ArgumentList $argsLine -WorkingDirectory $new.Root -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
        $s=Wait-Serial $serial 'ZEROOS_KERNEL_READY\s+zero> ' 0 90000
        $boot.Stop()
        if ($s -notmatch ('ZEROOS '+[regex]::Escape($Build.Version)+': UEFI ENTRY') -or $s -notmatch 'SMP ONLINE CPUS: 2' -or $s -notmatch 'TERMINAL_PS2_READY') { throw 'Incorrect guest version, CPU count or input readiness.' }
        $client=[Net.Sockets.TcpClient]::new('127.0.0.1',$port)
        $stream=$client.GetStream(); $stream.ReadTimeout=5000; $stream.WriteTimeout=5000
        $reader=[IO.StreamReader]::new($stream); $writer=[IO.StreamWriter]::new($stream,[Text.UTF8Encoding]::new($false)); $writer.AutoFlush=$true
        if (-not (($reader.ReadLine() | ConvertFrom-Json).QMP)) { throw 'Invalid QMP greeting' }
        function Qmp($Request) {
            $writer.WriteLine(($Request | ConvertTo-Json -Depth 8 -Compress))
            while ($true) {
                $line=$reader.ReadLine(); if ($null -eq $line) { throw 'QMP disconnected' }
                $reply=$line | ConvertFrom-Json
                if ($reply.PSObject.Properties['error']) { throw "QMP: $line" }
                if ($reply.PSObject.Properties['return']) { return }
            }
        }
        function Key([string]$K) { Qmp @{execute='send-key';arguments=@{keys=@(@{type='qcode';data=$K});'hold-time'=30}} }
        function Type-Keys($Keys) { foreach ($k in $Keys) { Key $k; Start-Sleep -Milliseconds 60 } }
        function Command($Keys,[string]$Expected) {
            $offset=([string](Read-Serial $serial)).Length
            Type-Keys $Keys
            return (Wait-Serial $serial $Expected $offset)
        }
        function Read-Idle {
            $s=Command @('i','d','l','e','ret') 'IDLE_STATS_OK\s+zero> '
            $w=[regex]::Matches($s,'(?m)^IDLE TIMER WAKES: (\d+)\r?$')
            $t=[regex]::Matches($s,'(?m)^IDLE WAIT TSC: (\d+)\r?$')
            if ($w.Count -eq 0 -or $t.Count -eq 0) { throw 'Idle counters missing' }
            return @{wakes=[uint64]$w[$w.Count-1].Groups[1].Value;tsc=[uint64]$t[$t.Count-1].Groups[1].Value}
        }
        Qmp @{execute='qmp_capabilities'}
        $before=$null; $after=$null
        if ($Build.Version -eq '0.28.3') { $null=Wait-Serial $serial 'IDLE_TIMER_WAKE_OK'; $before=Read-Idle }
        $null=Command @('c','l','e','a','r','ret') 'clear\r?\nzero> '
        # Capture the same blank terminal before sampling; no QMP traffic inside the window.
        $screen=(Join-Path $new.Root "$name.idle.ppm")
        Qmp @{execute='screendump';arguments=@{filename=$screen;format='ppm'}}
        $screenHash=(Get-FileHash -LiteralPath $screen -Algorithm SHA256).Hash
        Start-Sleep -Seconds 1
        $proc.Refresh(); $cpu0=$proc.TotalProcessorTime.TotalSeconds
        $sample=[Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Seconds 5
        $proc.Refresh(); $cpu1=$proc.TotalProcessorTime.TotalSeconds; $sample.Stop()
        if ($proc.HasExited) { throw 'QEMU exited during idle sample' }
        $elapsed=$sample.Elapsed.TotalSeconds; $cpu=$cpu1-$cpu0
        if ($cpu -lt 0 -or $elapsed -lt 5) { throw 'Invalid CPU sample' }
        if ($Build.Version -eq '0.28.3') { $after=Read-Idle; if ($after.wakes -le $before.wakes -or $after.tsc -le $before.tsc) { throw 'Idle counters did not advance' } }
        $null=Command @('c','l','e','a','r','ret') 'clear\r?\nzero> '
        $offset=([string](Read-Serial $serial)).Length
        Type-Keys @('v','e','r','s','i','o','n')
        $null=Wait-Serial $serial 'version$' $offset
        $response=[Diagnostics.Stopwatch]::StartNew(); Key 'ret'
        $null=Wait-Serial $serial ('ZeroOS '+[regex]::Escape($Build.Version)+' / Rust x86-64 / UEFI\r?\nzero> ') $offset
        $response.Stop()
        Qmp @{execute='screendump';arguments=@{filename=(Join-Path $new.Root "$name.response.ppm");format='ppm'}}
        if ((Get-FileHash -LiteralPath "$name.response.ppm" -Algorithm SHA256).Hash -ceq $screenHash) { throw 'Response screen did not change' }
        # Stop only the process started by this run, before checking private disk copies.
        $proc.Kill(); $proc.WaitForExit()
        foreach ($f in $fixtureSHA.Keys) { if ((Get-FileHash -LiteralPath "$($flash.Folder)/$f" -Algorithm SHA256).Hash -cne $fixtureSHA[$f]) { throw "Backing modified: $f" } }
        if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "QEMU stderr not empty: $err" }
        return [pscustomobject][ordered]@{pair=$PairIndex;version=$Build.Version;boot_ms=$boot.Elapsed.TotalMilliseconds;wall_s=$elapsed;process_cpu_s=$cpu;host_core_equivalents=$cpu/$elapsed;host_total_pct=100*$cpu/$elapsed/$logical;enter_to_serial_prompt_ms=$response.Elapsed.TotalMilliseconds;guest_wakes_delta=$(if ($after) {$after.wakes-$before.wakes});guest_wait_tsc_delta=$(if ($after) {$after.tsc-$before.tsc});guest_counter_window='includes warmup and typing, not exact host sampling interval';screen_sha256=$screenHash;disk_integrity='PASS'}
    } finally {
        if ($client) { $client.Dispose() }
        if ($proc -and -not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }
        Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue
    }
}
try {
    for ($i=1;$i -le 5;$i++) {
        $order=if ($i % 2 -eq 1) {@($old,$new)} else {@($new,$old)}
        foreach ($build in $order) {
            Write-Host "P0.2 pair $i/5 : $($build.Version)"
            $row=Measure-One $build $i; $results+= $row
            $results | Export-Csv -LiteralPath "$folder/results.csv" -NoTypeInformation -Encoding UTF8
            Write-Host ('Host CPU: {0:F3} core-equivalents; Enter-to-serial: {1:F2} ms' -f $row.host_core_equivalents,$row.enter_to_serial_prompt_ms)
        }
    }
    foreach ($f in $fixtureSHA.Keys) { foreach ($build in @($old,$new)) { if ((Get-FileHash -LiteralPath (Join-Path $build.Root "fixtures/$f") -Algorithm SHA256).Hash -cne $fixtureSHA[$f]) { throw "Source fixture changed: $f" } } }
    if (@($results.screen_sha256 | Sort-Object -Unique).Count -ne 1) { throw 'Idle screens differ; results not comparable. Inspect PPMs.' }
    'MEASUREMENT_COMPLETE (not phase acceptance)' | Set-Content -LiteralPath "$folder/status.txt"
} catch {
    ('MEASUREMENT_FAILED: '+$_.Exception.Message) | Set-Content -LiteralPath "$folder/status.txt"
    throw
} finally {
    $zip=Join-Path $new.Root "logs/ZeroOS-P0.2-idle-$stamp.zip"
    Compress-Archive -Path "$folder/*" -DestinationPath $zip -Force
    Write-Host "Send this ZIP: $zip"
}
