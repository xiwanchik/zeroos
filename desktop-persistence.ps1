# Two normal cold boots, one independently pinned private desktop disk.
function Invoke-ZeroDesktopPersistence($Pair,$Pin,[string]$EfiHash,[int]$Timeout) {
    $expected=Get-Content -LiteralPath 'tests/desktop-document-expected.json' -Raw | ConvertFrom-Json
    $caseName='desktop-document'
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1-normal','mode=two_separate_qemu_processes','scope=private_marked_desktop_raw_nvme',"source_sha256=$($expected.base)","initial_disk_sha256=$($expected.initial)","expected_disk_sha256=$($expected.final)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base -cne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.bytes -ne 74727936){throw 'Desktop data pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $base="$($flash.Folder)/nvme-ext2-test.img"; $private="$($flash.Folder)/desktop-document.img"
        & python tests/check_desktop_document.py --build $base $private
        if ($LASTEXITCODE -ne 0 -or (Get-Item -LiteralPath $private).Length -ne $expected.bytes -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -cne $expected.initial){throw 'Desktop data image preparation failed'}
        $drive="if=none,id=zero_nvme,format=raw,snapshot=off,file=$private"
        $phases=@('write','read')
        foreach ($phase in $phases) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -ne 'write') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Desktop document $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Desktop document $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Desktop document $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Desktop document $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -DesktopPersistence
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Desktop document $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Desktop document $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Desktop document $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Desktop document $phase QEMU stderr is not empty" }
            & python tests/check_desktop_document.py --trace $log $phase
            if ($LASTEXITCODE -ne 0){throw "Desktop document $phase trace failed"}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.bytes -or $hash -ne $expected.final) { throw "Desktop document $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            if ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/nvme-ext2-test.img" -Algorithm SHA256).Hash -cne $expected.base){$ok=$false;throw 'Desktop data base copy changed'}
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Desktop document protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Desktop document EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

