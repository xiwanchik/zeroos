# P0.3: boot-only reproduction, never changes kernel, host settings or original disks.
param([string]$VersionsRoot='D:\ZeroOS_Developer\versions', [string]$CandidateRoot='', [string]$QemuPath='', [string]$Firmware='', [string]$FirmwareVars='', [ValidateRange(1,10)][int]$Repeats=2, [ValidateRange(10,90)][int]$TimeoutSeconds=30)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/firmware.ps1"
$baseline=Get-Content -LiteralPath "$PSScriptRoot/tests/p03-baseline.json" -Raw | ConvertFrom-Json
$markers=@(Get-Content -LiteralPath "$PSScriptRoot/tests/p03-smp-markers.txt" | Where-Object { $_ })
function Hash-File([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash }
function Read-Serial([string]$Path) { try { [string](Get-Content -LiteralPath $Path -Raw -ErrorAction Stop) } catch { '' } }
$roots=if ($CandidateRoot) { @(Get-Item -LiteralPath $CandidateRoot) } else { @(Get-ChildItem -LiteralPath $VersionsRoot -Directory | Sort-Object LastWriteTime -Descending) }
$build=$null
foreach ($root in $roots) {
    $efi=Join-Path $root.FullName 'esp/EFI/BOOT/BOOTX64.EFI'
    if ((Test-Path -LiteralPath $efi -PathType Leaf) -and (Hash-File $efi) -eq $baseline.candidate.SHA) { $build=$root.FullName; break }
}
if (-not $build) { throw 'Exact measured 0.28.3 EFI not found. Keep the P0.2 workspace or specify -CandidateRoot. No rebuild needed.' }
if (-not $QemuPath -and (Test-Path -LiteralPath $baseline.qemu -PathType Leaf)) { $QemuPath=$baseline.qemu }
$pair=Get-ZeroFirmware -QemuPath $QemuPath -Firmware $Firmware -FirmwareVars $FirmwareVars
Set-Location -LiteralPath $build
$stamp=Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$folder="logs/P0.3-smp-$stamp"
New-Item -ItemType Directory -Path $folder -Force | Out-Null
$zip=Join-Path $build "logs/ZeroOS-P0.3-smp-$stamp.zip"
$rows=@()
$protected=@{'esp/EFI/BOOT/BOOTX64.EFI'=$baseline.candidate.SHA; 'fixtures/read-test.img'=$baseline.fixtures.'read-test.img'; 'fixtures/nvme-test.img'=$baseline.fixtures.'nvme-test.img'}
function Check-Protected {
    foreach ($path in $protected.Keys) { if ((Hash-File $path) -ne $protected[$path]) { throw "Protected build or fixture differs: $path" } }
}
function Measure-Boot([int]$Round,[string]$Mode,[bool]$Visible,[bool]$Qmp) {
    $name="$folder/r$Round-$Mode"
    $serial="$name.serial.log"; $err="$name.stderr.log"; $out="$name.stdout.log"
    $flash=$null; $proc=$null; $reason=''; $state='HOST_ERROR'; $elapsed=0
    try {
        $flash=New-ZeroFlash -Pair $pair -LegacyNvme
        $argsLine="-machine q35 -accel tcg -m 512M -smp 2 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $($flash.Nvme) -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$serial -monitor none"
        if ($Qmp) {
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start(); try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine+=" -qmp tcp:127.0.0.1:${port},server=on,wait=off"
        }
        if (-not $Visible) { $argsLine+=' -display none' }
        $argsLine+=' -no-reboot -no-shutdown'
        $argsLine | Set-Content -LiteralPath "$name.args.txt" -Encoding UTF8
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $proc=Start-Process -FilePath $pair.Qemu -ArgumentList $argsLine -WorkingDirectory $build -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
        $state='TIMEOUT'; $reason='No complete terminal prompt before deadline'
        while ($watch.Elapsed.TotalSeconds -lt $TimeoutSeconds) {
            [string]$s=Read-Serial $serial
            if ($s -match '(?m)^SMP_SELF_TEST_FAILED\s*$|^SMP_DISCOVERY_FAILED\s*$') { $state='SMP_FAIL'; $reason='SMP failure marker'; break }
            if ($s -match 'ZEROOS PANIC|CPU_FATAL|(?m)^[A-Z_]+_SELF_TEST_FAILED\s*$') { $state='GUEST_FAIL'; $reason='Guest failure marker'; break }
            if ($s -match 'ZEROOS_KERNEL_READY\s+zero> ') {
                $missing=@($markers | Where-Object { $s -notmatch ('(?m)^'+[regex]::Escape($_)+'\s*$') })
                if ($missing.Count -eq 0 -and $s -match 'ZEROOS 0\.28\.3: UEFI ENTRY' -and $s -match '(?m)^SMP ONLINE CPUS: 2\s*$' -and $s -match '(?m)^SMP DISCOVERED CPUS: 2\s*$') { $state='BOOT_PASS'; $reason='All SMP markers and terminal prompt' }
                else { $state='INVALID_BOOT'; $reason='Wrong version/count or missing SMP markers: '+($missing -join ',') }
                break
            }
            if ($proc.HasExited) { $state='EARLY_EXIT'; $reason="QEMU exited: $($proc.ExitCode)"; break }
            Start-Sleep -Milliseconds 50
        }
        $elapsed=$watch.Elapsed.TotalMilliseconds
    } catch { $state='HOST_ERROR'; $reason=$_.Exception.Message }
    finally {
        if ($proc) { if (-not $proc.HasExited) { $proc.Kill() }; $proc.WaitForExit(); $proc.Dispose() }
        if ($flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
    }
    [string]$s=Read-Serial $serial
    $smp=@($s -split '\r?\n' | Where-Object { $_ -match '^SMP[ _]' })
    $smp | Set-Content -LiteralPath "$name.smp.txt" -Encoding UTF8
    $last=@($smp | Where-Object { $_ -match '^SMP_.*_OK$' } | Select-Object -Last 1) -join ''
    $failure=@($smp | Where-Object { $_ -match 'FAILED|TIMEOUT|REJECTED|MISMATCH|MISSING' }) -join '; '
    $stderrBytes=0
    if (Test-Path -LiteralPath $err) { $stderrBytes=(Get-Item -LiteralPath $err).Length }
    if ($state -eq 'BOOT_PASS' -and $stderrBytes -gt 0) { $state='BOOT_WITH_STDERR'; $reason='Review QEMU stderr' }
    [pscustomobject][ordered]@{round=$Round;mode=$Mode;visible=$Visible;qmp=$Qmp;state=$state;elapsed_ms=[math]::Round($elapsed,2);last_smp_ok=$last;smp_failure=$failure;stderr_bytes=$stderrBytes;reason=$reason}
}
try {
    Check-Protected
    $metadata=[ordered]@{phase='P0.3';version='0.28.3';build=$build;efi_sha256=(Hash-File 'esp/EFI/BOOT/BOOTX64.EFI');qemu=$pair.Qemu;qemu_sha256=(Hash-File $pair.Qemu);firmware_code_sha256=(Hash-File $pair.Code);firmware_vars_sha256=(Hash-File $pair.Vars);baseline=$baseline;ram_mib=512;vcpu=2;accel='tcg';repeats=$Repeats;timeout_s=$TimeoutSeconds;host_os=[Environment]::OSVersion.VersionString;host_logical_processors=[Environment]::ProcessorCount;note='Visible launch uses default display, serial to file; not exact GUI frontend launch. QMP present but no client connects.'}
    $metadata | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath "$folder/metadata.json" -Encoding UTF8
    foreach ($key in @('qemu_sha256','firmware_code_sha256','firmware_vars_sha256')) { if ($metadata[$key] -ne $baseline.$key) { throw "Comparison environment differs: $key. Use original QEMU/firmware." } }
    $modes=@(@{name='headless-qmp';visible=$false;qmp=$true},@{name='visible-noqmp';visible=$true;qmp=$false},@{name='headless-noqmp';visible=$false;qmp=$false},@{name='visible-qmp';visible=$true;qmp=$true})
    for ($i=1;$i -le $Repeats;$i++) {
        $order=@($modes); if ($i % 2 -eq 0) { [array]::Reverse($order) }
        foreach ($mode in $order) {
            Write-Host "P0.3 round $i/$Repeats : $($mode.name)"
            $row=Measure-Boot $i $mode.name $mode.visible $mode.qmp
            $rows+= $row
            $rows | Export-Csv -LiteralPath "$folder/results.csv" -NoTypeInformation -Encoding UTF8
            Write-Host "$($row.state) | $($row.last_smp_ok) | $($row.smp_failure)"
            Check-Protected
        }
    }
    'DIAGNOSTIC_COMPLETE; not P0.3 acceptance or FULL' | Set-Content -LiteralPath "$folder/status.txt"
} catch {
    ('DIAGNOSTIC_ERROR: '+$_.Exception.Message) | Set-Content -LiteralPath "$folder/status.txt"
    throw
} finally {
    Compress-Archive -Path "$folder/*" -DestinationPath $zip -Force
    Write-Host "Send this ZIP: $zip"
}
