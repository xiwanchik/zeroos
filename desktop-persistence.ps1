# Two cold boots on a private disk: clean save/read or forced editor cut/recovery.
function Get-ZeroDesktopPersistencePlan([ValidateSet("none","old","new","files","files-old","files-new","home","home-doc","home-files","home-reject")][string]$Cut="none") {
    $expected=Get-Content -LiteralPath 'tests/desktop-document-expected.json' -Raw | ConvertFrom-Json
    $isHome=$Cut -in @('home','home-doc','home-files','home-reject')
    $filesCut=$Cut -in @('files-old','files-new')
    $cutName=if ($filesCut){$Cut.Substring(6)}else{$Cut}
    if ($Cut -eq 'files' -or $filesCut){$expected=Get-Content -LiteralPath 'tests/desktop-files-expected.json' -Raw | ConvertFrom-Json}
    if ($isHome){$expected=Get-Content -LiteralPath 'tests/desktop-home-expected.json' -Raw | ConvertFrom-Json}
    $caseName=if ($isHome){"desktop-$Cut"}elseif ($Cut -eq 'files'){'desktop-files'}elseif ($filesCut){"desktop-files-cut-$cutName"}elseif ($Cut -eq 'none'){'desktop-document'}else{"desktop-document-cut-$Cut"}
    $casePin=if ($isHome){$expected.cases.$Cut}elseif ($Cut -in @('none','files')){$expected}else{$expected.cuts.$cutName}
    $bootMode=if ($isHome -and $Cut -ne 'home'){'single_qemu_seeded_recovery'}else{'two_separate_qemu_processes'}
    $phases=if ($isHome -and $Cut -ne 'home'){@('read')}elseif ($Cut -in @('none','files','home')){@('write','read')}elseif ($cutName -eq 'old'){@('cut','reject','recover')}else{@('cut','recover')}
    [pscustomobject]@{
        Expected=$expected; CasePin=$casePin; CaseName=$caseName
        IsHome=$isHome; FilesCut=$filesCut; CutName=$cutName
        BootMode=$bootMode; Phases=@($phases)
    }
}

function Invoke-ZeroDesktopPersistence($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[ValidateSet("none","old","new","files","files-old","files-new","home","home-doc","home-files","home-reject")][string]$Cut="none") {
    $plan=Get-ZeroDesktopPersistencePlan -Cut $Cut
    $expected=$plan.Expected; $casePin=$plan.CasePin; $caseName=$plan.CaseName
    $isHome=$plan.IsHome; $filesCut=$plan.FilesCut; $cutName=$plan.CutName
    $bootMode=$plan.BootMode; $phases=$plan.Phases
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1-normal',"mode=$bootMode",'scope=private_marked_desktop_raw_nvme',"cut_mode=$Cut","source_sha256=$($expected.base)","initial_disk_sha256=$($casePin.initial)","expected_disk_sha256=$($casePin.final)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base -cne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.bytes -ne 74727936){throw 'Desktop data pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $base="$($flash.Folder)/nvme-ext2-test.img"; $private="$($flash.Folder)/desktop-document.img"
        if ($isHome){& python tests/check_desktop_home.py --build $base $private $Cut}
        elseif ($Cut -eq "files"){& python tests/check_desktop_files.py --build $base $private}
        elseif ($filesCut){& python tests/check_desktop_files.py --build-cut $base $private $cutName}
        elseif ($Cut -eq "none"){& python tests/check_desktop_document.py --build $base $private}
        else {& python tests/check_desktop_document.py --build-cut $base $private $Cut}
        if ($LASTEXITCODE -ne 0 -or (Get-Item -LiteralPath $private).Length -ne $expected.bytes -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -cne $casePin.initial){throw 'Desktop data image preparation failed'}
        $reject="$($flash.Folder)/desktop-document-reject.img"
        foreach ($phase in $phases) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -in @('read','reject','recover')) { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $activeDisk=$private
            if ($phase -eq 'reject') {
                # Mutate only a separate copy of the exact interrupted disk.
                if ($filesCut){& python tests/check_desktop_files.py --forge-cut $private $reject $cutName}
                else {& python tests/check_desktop_document.py --corrupt-cut $private $reject}
                if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $reject -Algorithm SHA256).Hash -cne $casePin.reject){throw 'Desktop rejected image preparation failed'}
                "reject_input_sha256=$($casePin.reject)" | Add-Content -LiteralPath $report
                $activeDisk=$reject
            }
            $drive="if=none,id=zero_nvme,format=raw,snapshot=off,file=$activeDisk"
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
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -DesktopPersistence -DesktopCut $Cut
            if ($phase -eq "cut") {
                if ($proc.HasExited){throw "Desktop cut VM exited before host kill"}
                $proc.Kill()
                "cut_host_kill=1" | Add-Content -LiteralPath $report
            } else {"${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Desktop document $phase QEMU exit timeout (15000ms after kill/quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Desktop document $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -eq "cut" -and $exitCode -eq 0) -or ($phase -ne "cut" -and $exitCode -ne 0)) { throw "Desktop document $phase QEMU unexpected exit code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Desktop document $phase QEMU stderr is not empty" }
            if ($isHome){& python tests/check_desktop_home.py --trace $log $Cut $phase}
            elseif ($Cut -eq "files"){& python tests/check_desktop_files.py --trace $log $phase}
            elseif ($filesCut){& python tests/check_desktop_files.py --trace-cut $log $phase $cutName}
            elseif ($Cut -eq "none"){& python tests/check_desktop_document.py --trace $log $phase}
            else {& python tests/check_desktop_document.py --trace-cut $log $phase $Cut}
            if ($LASTEXITCODE -ne 0){throw "Desktop document $phase trace failed"}
            $hash=(Get-FileHash -LiteralPath $activeDisk -Algorithm SHA256).Hash
            $want=if ($phase -eq "cut"){$casePin.partial}elseif ($phase -eq "reject"){$casePin.reject}else{$casePin.final}
            if ($phase -eq "reject" -and (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -cne $casePin.partial){throw "Original cut image changed during rejection"}
            if ((Get-Item -LiteralPath $activeDisk).Length -ne $expected.bytes -or $hash -cne $want) { throw "Desktop document $phase full disk SHA256 mismatch: $hash" }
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

