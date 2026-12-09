# Additional Windows FULL gate. Two separate QEMU processes, a single private
# raw NVMe copy. No host disk paths, no commit to an original backing image.
function Assert-ZeroPersistenceLog([string]$Data,[string]$Phase,$Spec,[switch]$Journal) {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $Phase guest failure" }
    $patterns = @('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'write') {
        if ($Journal) {
            $patterns += @('ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048','ZEROOS_P3_EXT2_BINARY_JOURNAL_PREPARED','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11','ZEROOS_P3_EXT2_BINARY_JOURNAL_CLEARED','ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 4191','ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK')
        } else {
            $patterns += @('ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048','ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11','ZEROOS_P3_EXT2_LIFE_COMMIT_DMA: 1103','ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK')
        }
    } elseif ($Data -match '(?m)^ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)') { throw 'Persistence read unexpectedly entered write path' }
    $journalCount=[regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_BINARY_JOURNAL_').Count
    if ($journalCount -ne $(if ($Journal -and $Phase -eq 'write'){2}else{0})){throw 'Unexpected user journal evidence'}
    foreach ($sector in $Spec.sectors) {
        $patterns += ('ZEROOS_P3_EXT2_LIFE_DISK_SECTOR LBA='+$sector.lba+' HEX='+$sector.hex)
    }
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_SECTOR ').Count -ne 11) { throw 'Persistence invalid sector count' }
    $patterns += @('ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576','ZEROOS_P3_EXT2_LIFE_REOPEN_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK','ZEROOS_P3_QUIESCE_ALREADY_STOPPED','ZEROOS_P3_QUIESCE_STOP_OK',('ZEROOS_P3_EXT2_PERSIST_'+$Phase.ToUpperInvariant()+'_OK'))
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last) { throw "Persistence $Phase missing/duplicate/out-of-order evidence: $($pattern.Substring(0,[Math]::Min(80,$pattern.Length)))" }
        $last=$hits[0].Index
    }
    if ($Data -match ('(?m)^ZEROOS_P3_EXT2_PERSIST_'+$(if ($Phase -eq 'write') {'READ'} else {'WRITE'})+'_OK\r?$')) { throw 'Unexpected persistence phase' }
}
function Assert-ZeroUserMutationLog([string]$Data,[string]$Phase) {
    if ($Data -match '(?m)^ZEROOS_P3_EXT2_BINARY_(STAGED|COLD_OK)'){throw 'Binary transaction ran on legacy disk'}
    $prefix='ZEROOS_P3_USER_MUTATION_'
    $all=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_USER_MUTATION_[^\r\n]*'))
    $grow=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_GROW_OK FROM=512 TO=1024 PREFIX_FNV32=2258809285 INODE=14 REJECTS=2\r?$'))
    $copy=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_COPY_OK BYTES=1024 FNV32=3009087941 REJECTS=7 INDEPENDENT=1\r?$'))
    $names=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_COPY_NAMES_OK SRC=tmp-in\.bin DST=tmp-output-long\.bin\r?$'))
    $durableGrow=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DURABLE_GROW_OK FROM=12 TO=24 INODE=14\r?$'))
    $durable=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DURABLE_COPY_OK BYTES=24 INODE=15 MOVE=1 REJECTS=4\r?$'))
    if ($Phase -eq 'read') {
        if ($all.Count -ne 0 -or $grow.Count -ne 0 -or $copy.Count -ne 0 -or $names.Count -ne 0 -or $durableGrow.Count -ne 0 -or $durable.Count -ne 0 -or $Data -match '(?m)^ZEROOS_P3_EXT2_(GROW_OK|COPY_OK|COPY_NAMES_OK|DURABLE_GROW_OK|DURABLE_COPY_OK)') { throw 'Persistence read unexpectedly ran CPL3 mutation' }
        return
    }
    if ($all.Count -ne 55) { throw 'CPL3 mutation marker count' }
    $begin=[regex]::Match($all[0].Value,'^ZEROOS_P3_USER_MUTATION_BEGIN PID=([1-9][0-9]*) FREE=([1-9][0-9]*)$')
    if (-not $begin.Success) { throw 'CPL3 mutation begin malformed' }
    $pidText=$begin.Groups[1].Value; $freeText=$begin.Groups[2].Value
    $want=@('18446744073709551602','18446744073709551594','18446744073709551602','18446744073709551594','18446744073709551594','18446744073709551594','0','0','18446744073709551594','0','0','0','0','0','0','0','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551602','0','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551602','0','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551602','18446744073709551594','0','0','18446744073709551594','0','18446744073709551594','0','18446744073709551594','18446744073709551602','18446744073709551594','0','0','0','18446744073709551594','0','18446744073709551594','18446744073709551594','0','24','18446744073709551615')
    $base=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048\r?$')
    $flush=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11\r?$')
    if (-not $base.Success -or -not $flush.Success -or $copy.Count -ne 1 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_COPY_OK').Count -ne 1 -or $copy[0].Index -le $base.Index -or $copy[0].Index -ge $flush.Index) {throw 'CPL3 copy evidence'}
    if ($grow.Count -ne 1 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_GROW_OK').Count -ne 1 -or $grow[0].Index -le $base.Index -or $grow[0].Index -ge $copy[0].Index) {throw 'CPL3 growth evidence'}
    if ($names.Count -ne 1 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_COPY_NAMES_OK').Count -ne 1 -or $names[0].Index -le $copy[0].Index -or $names[0].Index -ge $flush.Index) {throw 'CPL3 copy names evidence'}
    if ($durableGrow.Count -ne 1 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DURABLE_GROW_OK').Count -ne 1 -or $durableGrow[0].Index -le $names[0].Index -or $durableGrow[0].Index -ge $flush.Index) {throw 'CPL3 durable growth evidence'}
    if ($durable.Count -ne 1 -or [regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_DURABLE_COPY_OK').Count -ne 1 -or $durable[0].Index -le $durableGrow[0].Index -or $durable[0].Index -ge $flush.Index) {throw 'CPL3 durable copy evidence'}
    $stop=[regex]::Match($Data,'(?m)^ZEROOS_P3_QUIESCE_STOP_OK\r?$')
    $ready=[regex]::Match($Data,'(?m)^ZEROOS_KERNEL_READY\r?$')
    $done=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_PERSIST_WRITE_OK\r?$')
    # Boot probes can reuse this PID; only the explicitly admitted mutation
    # task lifetime is relevant. Retain absolute indices for ordering checks.
    $blocks=@([regex]::Matches($Data,('(?m)^(?:zero> )?TASK BLOCK: '+$pidText+'\r?$')) | Where-Object { $_.Index -gt $all[0].Index })
    $exits=@([regex]::Matches($Data,('(?m)^TASK ELF EXIT: '+$pidText+' STATUS: ([0-9]+)\r?$')) | Where-Object { $_.Index -gt $all[0].Index })
    if (-not ($base.Success -and $stop.Success -and $ready.Success -and $done.Success) -or $blocks.Count -ne 52 -or $exits.Count -ne 1 -or $exits[0].Groups[1].Value -cne '77' -or $all[0].Index -le $ready.Index) { throw 'CPL3 mutation task evidence' }
    [UInt64]$lastToken=0
    for ($i=0;$i -lt 52;$i++) {
        $row=$all[$i+1]
        $match=[regex]::Match($row.Value,('^ZEROOS_P3_USER_MUTATION_RET PID='+$pidText+' TOKEN=([1-9][0-9]*) RESULT='+$want[$i]+'$'))
        if (-not $match.Success) { throw "CPL3 mutation return $i malformed" }
        [UInt64]$token=0
        if (-not [UInt64]::TryParse($match.Groups[1].Value,[ref]$token) -or $token -le $lastToken) { throw 'CPL3 mutation token order' }
        $lastToken=$token
        if ($blocks[$i].Index -le $all[$i].Index -or $blocks[$i].Index -ge $row.Index) { throw 'CPL3 mutation block order' }
        if ($i -lt 50 -and $row.Index -ge $base.Index) { throw 'CPL3 rejected request reached disk write' }
        if ($i -eq 50 -and ($blocks[$i].Index -ge $base.Index -or $row.Index -le $stop.Index)) { throw 'CPL3 success before durable readback' }
    }
    if ($all[53].Value -cne "${prefix}REAP PID=$pidText HANDLES=0" -or $all[54].Value -cne "${prefix}CLEAN PID=$pidText FREE=$freeText" -or $exits[0].Index -le $all[52].Index -or $exits[0].Index -ge $all[53].Index -or $all[54].Index -ge $done.Index) { throw 'CPL3 mutation cleanup/exit mismatch' }
}
function Assert-ZeroBinaryMutationLog([string]$Data,[string]$Phase) {
    $rows=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_USER_MUTATION_[^\r\n]*'))
    $staged=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_BINARY_STAGED[^\r\n]*'))
    $cold=@([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_BINARY_COLD_OK[^\r\n]*'))
    if ($Data -match '(?m)^ZEROOS_P3_EXT2_(GROW_OK|COPY_OK|COPY_NAMES_OK|DURABLE_GROW_OK|DURABLE_COPY_OK)'){throw 'Legacy mutation ran on binary disk'}
    if ($Phase -eq 'read'){
        if ($Data -match '(?m)^ZEROOS_P3_MIX_'){throw 'Cold reader unexpectedly ran mixed mutation'}
        if ($rows.Count -ne 0 -or $staged.Count -ne 0){throw 'Binary read performed mutation'}
        $compare=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_DISK_COMPARE BLOCKS=2048 BYTES=1048576\r?$')
        $stop=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_REOPEN_STOP_OK\r?$')
        if ($cold.Count -ne 1 -or $cold[0].Value -cne 'ZEROOS_P3_EXT2_BINARY_COLD_OK BYTES=404 FNV32=4046591636' -or -not ($compare.Success -and $stop.Success) -or $cold[0].Index -le $compare.Index -or $cold[0].Index -ge $stop.Index){throw 'Binary cold-read evidence'}
        return
    }
    if ($cold.Count -ne 0 -or $rows.Count -ne 20 -or $staged.Count -ne 1 -or $staged[0].Value -cne 'ZEROOS_P3_EXT2_BINARY_STAGED FROM=193 TO=404 FNV32=4046591636'){throw 'Binary evidence count/hash'}
    $begin=[regex]::Match($rows[0].Value,'^ZEROOS_P3_USER_MUTATION_BEGIN PID=([1-9][0-9]*) FREE=([1-9][0-9]*)$')
    if (-not $begin.Success){throw 'Binary begin'}
    $pidText=$begin.Groups[1].Value;$freeText=$begin.Groups[2].Value
    $base=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_BASE_OK BLOCKS=2048\r?$')
    $flush=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_LIFE_COMMIT_FLUSH SECTORS=11\r?$')
    $stop=[regex]::Match($Data,'(?m)^ZEROOS_P3_QUIESCE_STOP_OK\r?$')
    $ready=[regex]::Match($Data,'(?m)^ZEROOS_KERNEL_READY\r?$')
    $done=[regex]::Match($Data,'(?m)^ZEROOS_P3_EXT2_PERSIST_WRITE_OK\r?$')
    if (-not ($base.Success -and $flush.Success -and $stop.Success -and $ready.Success -and $done.Success) -or $staged[0].Index -le $base.Index -or $staged[0].Index -ge $flush.Index -or $rows[0].Index -le $ready.Index){throw 'Binary stage order'}
    $blocks=@([regex]::Matches($Data,('(?m)^(?:zero> )?TASK BLOCK: '+$pidText+'\r?$')) | Where-Object {$_.Index -gt $rows[0].Index})
    $exits=@([regex]::Matches($Data,('(?m)^TASK ELF EXIT: '+$pidText+' STATUS: ([0-9]+)\r?$')) | Where-Object {$_.Index -gt $rows[0].Index})
    if ($blocks.Count -ne 17 -or $exits.Count -ne 1 -or $exits[0].Groups[1].Value -cne '77'){throw 'Binary task evidence'}
    $want=@('18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551602','18446744073709551594','0','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551594','18446744073709551602','0','18446744073709551594','18446744073709551594','404','18446744073709551615')
    [UInt64]$last=0
    for ($i=0;$i -lt 17;$i++){
        $row=$rows[$i+1];$m=[regex]::Match($row.Value,('^ZEROOS_P3_USER_MUTATION_RET PID='+$pidText+' TOKEN=([1-9][0-9]*) RESULT='+$want[$i]+'$'))
        [UInt64]$token=0
        if (-not $m.Success -or -not [UInt64]::TryParse($m.Groups[1].Value,[ref]$token) -or $token -le $last){throw 'Binary request result/token'}
        $last=$token
        if ($blocks[$i].Index -le $rows[$i].Index -or $blocks[$i].Index -ge $row.Index){throw 'Binary block order'}
        if ($i -lt 15 -and $row.Index -ge $base.Index){throw 'Binary early write'}
        if ($i -eq 15 -and ($blocks[$i].Index -ge $base.Index -or $row.Index -le $stop.Index)){throw 'Binary premature commit return'}
    }
    if ($rows[18].Value -cne "ZEROOS_P3_USER_MUTATION_REAP PID=$pidText HANDLES=0" -or $rows[19].Value -cne "ZEROOS_P3_USER_MUTATION_CLEAN PID=$pidText FREE=$freeText" -or $exits[0].Index -le $rows[17].Index -or $exits[0].Index -ge $rows[18].Index -or $rows[19].Index -ge $done.Index){throw 'Binary cleanup'}
    Assert-ZeroMixedFileLog $Data $pidText $base.Index $stop.Index $rows[16].Index $rows[19].Index
}
function Assert-ZeroMixedFileLog([string]$Data,[string]$Writer,[int]$Base,[int]$CommitStop,[int]$CommitReturn,[int]$Clean){
    $begin=@([regex]::Matches($Data,('(?m)^ZEROOS_P3_MIX_BEGIN READER=([1-9][0-9]*) WRITER='+$Writer+'\r?
}
function Invoke-ZeroPersistenceTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[switch]$Binary) {
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    $caseName='persistence'
    if ($Binary){
        $caseName='persistence-binary'
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1','mode=two_separate_qemu_processes','scope=private_raw_nvme_copy',"source_sha256=$($expected.base_disk_sha256)","expected_disk_sha256=$($expected.result_disk_sha256)","expected_partition_sha256=$($expected.partition_sha256)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_sha256 -cne $spec.result_sha256 -or $expected.disk_size -ne 74727936 -or $expected.partition_start_lba -ne 143872 -or @($spec.sectors).Count -ne 11) { throw 'Persistence pin mismatch' }
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256) { throw 'Private persistence disk differs from source' }
        # Only the private copy uses snapshot=off; normal FULL remains snapshot=on.
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private") { throw 'Unexpected private drive configuration' }
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        foreach ($phase in @('write','read')) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -eq 'read') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Persistence $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Persistence $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Persistence $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -BinaryPersistence:$Binary
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Persistence $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Persistence $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Persistence $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Persistence $phase QEMU stderr is not empty" }
            $evidence=[string](Get-Content -LiteralPath $log -Raw)
            if ($Binary){Assert-ZeroPersistenceLog $evidence $phase $spec -Journal}
            else {Assert-ZeroPersistenceLog $evidence $phase $spec}
            if ($Binary){Assert-ZeroBinaryMutationLog $evidence $phase}else{Assert-ZeroUserMutationLog $evidence $phase}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $expected.result_disk_sha256) { throw "Persistence $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Persistence protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Persistence EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

# Independent crash-cut gate on a SECOND private raw disk. No change to
# the original two clean persistence boots or their report.
function Assert-ZeroRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites,[bool]$RepeatCut=$false,[bool]$RejectCorruption=$false) {
    if ($CutWrites -notin @(1,3,5,10) -or $Phase -notin @('cut','recut','recover','reject') -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption) -or ($Phase -eq 'recut' -and -not $RepeatCut) -or ($Phase -eq 'reject' -and -not $RejectCorruption)){throw 'Invalid recovery case'}
    $mask=(1 -shl $CutWrites)-1
    if ($CutWrites -eq 3){$mask=517}
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_') {throw "Recovery $Phase guest failure or wrong path"}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'cut') {
        $patterns+=@("ZEROOS_P3_EXT2_CUT_FUA WRITES=$CutWrites MASK=$mask",'ZEROOS_P3_EXT2_CUT_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_CUT_STOP_OK','ZEROOS_P3_EXT2_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_ROLLBACK_') {throw 'Cut ran rollback'}
        $prefix='CUT'
    } elseif ($Phase -eq 'recut') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_' -or $Data -match '(?m)^ZEROOS_P3_QUIESCE_STOP_OK'){throw 'Recut unexpectedly finished recovery'}
        $prefix='ROLLBACK'
    } elseif ($Phase -eq 'reject') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_'){throw 'Reject ran cut'}
        $prefix='ROLLBACK'
    } else {
        if ($RepeatCut){$mask=28}
        $patterns+=@("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=$mask AFTER=0",'ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_') {throw 'Rollback ran cut'}
        $prefix='ROLLBACK'
    }
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Recovery $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    if ([regex]::Matches($Data,('(?m)^ZEROOS_P3_EXT2_'+$prefix+'_')).Count -ne 4){throw "Recovery $Phase unexpected extra evidence"}
}
function Assert-ZeroIntentRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites=5,[string]$IntentCorruption='') {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_|ZEROOS_P3_EXT2_(CUT_|ROLLBACK_)'){throw 'Intent recovery guest failure or wrong path'}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($CutWrites -notin @(0,5,11)){throw 'Unsupported intent boundary'}
    $mask=(1 -shl $CutWrites)-1
    $after=if ($CutWrites -eq 11){2047}else{0}
    $restoreWrites=if ($CutWrites -eq 5){7}else{2}
    $markers=if ($Phase -eq 'cut') {@('ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404',"ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=$mask WRITES=$($CutWrites+2) FLUSHES=2")} elseif ($Phase -eq 'recover') {@("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=$mask AFTER=$after WRITES=$restoreWrites FLUSHES=3")} elseif ($Phase -eq 'reject') {@('ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0')} else {throw 'Unsupported intent phase'}
    $patterns+=$markers
    # The header/data rejection paths must stop before any ext2 scan,
    # after exactly 67 GPT reads and one/two journal sector reads.
    $dma=if ($Phase -ne 'reject' -or -not $IntentCorruption){'[1-9][0-9]{3,}'}elseif ($IntentCorruption -eq 'header'){'68'}elseif ($IntentCorruption -eq 'data'){'69'}else{throw 'Unsupported intent corruption evidence'}
    $patterns+=@("ZEROOS_P3_EXT2_INTENT_DMA: $dma",'ZEROOS_P3_EXT2_INTENT_STOP_OK')
    if ($Phase -ne 'cut'){$patterns+='ZEROOS_P3_QUIESCE_STOP_OK'}
    $ready=if ($Phase -eq 'cut') {'CUT'} elseif ($Phase -eq 'reject') {'REJECT'} else {'ROLLBACK'}
    $patterns+="ZEROOS_P3_EXT2_INTENT_$($ready)_READY"
    $last=-1
    foreach ($pattern in $patterns){
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Intent $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    $count=if ($Phase -eq 'cut'){5}else{4}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_INTENT_').Count -ne $count){throw 'Extra intent markers'}
}
function Invoke-ZeroRecoveryTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[int]$CutWrites=5,[switch]$RepeatCut,[switch]$RejectCorruption,[switch]$BinaryIntent,[ValidateSet('header','data')][string]$IntentCorruption) {
    if ($IntentCorruption -and (-not $BinaryIntent -or -not $RejectCorruption)){throw 'Invalid journal corruption mode'}
    if ($BinaryIntent -and ($CutWrites -notin @(0,5,11) -or $RepeatCut -or ($RejectCorruption -and $CutWrites -ne 5))){throw 'Invalid binary intent case'}
    if (-not $BinaryIntent -and ($CutWrites -notin @(1,3,5,10) -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption))){throw 'Unsupported recovery cut count'}
    # Keep the five-sector report name for existing consumers.
    $caseName=if ($RejectCorruption) {'recovery-reject'} elseif ($RepeatCut) {'recovery-repeat'} elseif ($CutWrites -eq 5) {'recovery'} else {"recovery-$CutWrites"}
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    if ($BinaryIntent){
        $caseName=if ($IntentCorruption){"recovery-binary-$IntentCorruption"}elseif ($RejectCorruption){'recovery-binary-reject'}elseif ($CutWrites -eq 0){'recovery-binary-old'}elseif ($CutWrites -eq 11){'recovery-binary-new'}else{'recovery-binary'}
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt";$flash=$null;$proc=$null;$ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','scope=independent_private_raw_nvme_copy',"cut=$($CutWrites)_fua_before_transaction_flush",'termination=host_process_kill', "base_sha256=$($expected.base_disk_sha256)") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_start_lba -ne 143872 -or $expected.disk_size -ne 74727936 -or @($spec.sectors).Count -ne 11 -or $spec.result_sha256 -cne $expected.partition_sha256){throw 'Recovery pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256){throw 'Recovery private base mismatch'}
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private"){throw 'Recovery drive configuration mismatch'}
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        # Construct independent expected partial image from the existing
        # exact sector oracle, not the guest log or actual modified disk.
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
        if ($BinaryIntent){
            $header='5a4f5342494e4a31940100006c74ebf517a2570e'.PadRight(1024,'0')
            $body=@($spec.sectors | Where-Object {$_.lba -eq 2040})
            if ($body.Count -ne 1 -or $body[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid intent oracle'}
            for ($i=0;$i -lt 1024;$i++){if ($bytes[8128*512+$i] -ne 0){throw 'Intent base journal not empty'}}
            for ($i=0;$i -lt 512;$i++){
                $bytes[8128*512+$i]=[Convert]::ToByte($header.Substring($i*2,2),16)
                $bytes[8129*512+$i]=[Convert]::ToByte($body[0].hex.Substring($i*2,2),16)
            }
        }
        $cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)
        $cutLbas=if ($CutWrites -eq 0) {@()} elseif ($CutWrites -eq 3) {@($cutOrder[0],$cutOrder[2],$cutOrder[9])} else {$cutOrder[0..($CutWrites-1)]}
        foreach ($lba in $cutLbas) {
            $row=@($spec.sectors | Where-Object {$_.lba -eq $lba})
            if ($row.Count -ne 1 -or $row[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid cut sector oracle'}
            $offset=([int]$expected.partition_start_lba+$lba)*512
            for($i=0;$i -lt 512;$i++){$bytes[$offset+$i]=[Convert]::ToByte($row[0].hex.Substring($i*2,2),16)}
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {$partialHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
        if ($BinaryIntent -and $CutWrites -eq 5 -and $partialHash -ne 'ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'){throw 'Independent binary intent cut hash mismatch'}
        $recutHash=$null
        if ($RepeatCut) {
            # Independently restore the first two sectors from the untouched fixture.
            $original=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
            foreach ($lba in $cutOrder[0..1]) {
                $offset=([int]$expected.partition_start_lba+$lba)*512
                [Array]::Copy($original,$offset,$bytes,$offset,512)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$recutHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            $original=$null
            if ($recutHash -eq $partialHash -or $recutHash -eq $expected.base_disk_sha256 -or $recutHash -eq $expected.result_disk_sha256){throw 'Recut oracle equals another state'}
            "expected_recut_sha256=$recutHash" | Add-Content -LiteralPath $report
        }
        $rejectHash=$null
        if ($RejectCorruption) {
            # Last sector of the ext2 volume, outside all eleven allowed LBAs.
            # Only the independently allocated private image is modified by host.
            $badOffset=if ($IntentCorruption -eq 'header'){8128*512}elseif ($IntentCorruption -eq 'data'){8129*512}else{([int]$expected.partition_start_lba+2047)*512}
            $badByte=[byte]($bytes[$badOffset] -bxor 1)
            $bytes[$badOffset]=$badByte
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$rejectHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            if ($rejectHash -eq $partialHash -or $rejectHash -eq $expected.base_disk_sha256 -or $rejectHash -eq $expected.result_disk_sha256){throw 'Reject oracle equals another state'}
            if ($BinaryIntent -and -not $IntentCorruption -and $rejectHash -ne '416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'){throw 'Independent binary intent rejection hash mismatch'}
            "expected_reject_sha256=$rejectHash" | Add-Content -LiteralPath $report
        }
        $bytes=$null
        if ($partialHash -eq $expected.base_disk_sha256 -or $partialHash -eq $expected.result_disk_sha256){throw 'Partial oracle equals endpoint'}
        "expected_partial_sha256=$partialHash" | Add-Content -LiteralPath $report
        $phases=if ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}
        foreach ($phase in $phases) {
            if ($phase -eq 'reject') {
                if ($null -ne $proc -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $partialHash){throw 'Reject input not exact interrupted image'}
                $handle=[IO.File]::Open((Resolve-Path -LiteralPath $private).Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {$handle.Position=$badOffset;$handle.WriteByte($badByte);$handle.Flush($true)} finally {$handle.Dispose()}
                if ((Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $rejectHash){throw 'Injected corrupt image differs from oracle'}
                if ($IntentCorruption){"host_journal_corruption=$IntentCorruption" | Add-Content -LiteralPath $report}
                else {'host_corruption_lba=2047' | Add-Content -LiteralPath $report}
            }
            if ($phase -ne 'cut') {
                Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force
                (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false
            }
            $name="$caseName-$phase";$log="logs/$name.serial.log";$err="logs/$name.stderr.log";$out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try {$port=([Net.IPEndPoint]$listener.LocalEndpoint).Port} finally {$listener.Stop()}
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:$($port),server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            "$($phase)_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)){throw "Recovery $phase process handle unavailable"}
            "$($phase)_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew();$ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited){throw "Recovery $phase QEMU exited before boot"}
                $data='';if (Test-Path -LiteralPath $log){try {$data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop)} catch {}}
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED'){throw "Recovery $phase boot failed"}
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$'){$ready=$true;break}
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready){throw "Recovery $phase boot timeout"}
            if ($BinaryIntent){Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites -BinaryIntent}
            else {Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites}
            if ($phase -in @('cut','recut')) {
                if ($proc.HasExited){throw 'Cut QEMU exited before forced kill'}
                $proc.Kill()
                if ($phase -eq 'cut') {'cut_host_kill=1' | Add-Content -LiteralPath $report}
                else {'recut_host_kill=1' | Add-Content -LiteralPath $report}
            } else {"$($phase)_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exited=$proc.WaitForExit(15000)
            "$($phase)_wait_for_exit=$exited" | Add-Content -LiteralPath $report
            if (-not $exited){throw "Recovery $phase exit timeout"}
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode){throw "Recovery $phase exit code unavailable"}
            "$($phase)_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -in @('cut','recut') -and $exitCode -eq 0) -or ($phase -in @('recover','reject') -and $exitCode -ne 0)){throw "Recovery $phase unexpected exit code $exitCode"}
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0){throw "Recovery $phase stderr nonempty"}
            if ($BinaryIntent){Assert-ZeroIntentRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites $IntentCorruption}
            else {Assert-ZeroRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites ([bool]$RepeatCut) ([bool]$RejectCorruption)}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            $want=if ($phase -eq 'cut') {$partialHash} elseif ($phase -eq 'recut') {$recutHash} elseif ($phase -eq 'reject') {$rejectHash} elseif ($BinaryIntent -and $CutWrites -eq 11) {$expected.result_disk_sha256} else {$expected.base_disk_sha256}
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $want){throw "Recovery $phase full disk hash mismatch: $hash"}
            @("$($phase)_disk_sha256=$hash","$($phase)_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "RECOVERY $CutWrites $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch {('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
    finally {
        if ($null -ne $proc){if (-not $proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture){$ok=$false;throw "Recovery protected fixture changed: $fixture"}
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)){$ok=$false;throw 'Recovery EFI changed'}
        } catch {$ok=$false;('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
        finally {
            if ($null -ne $flash){Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue}
            @(('final_status='+$(if ($ok){'PASS'}else{'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}
)))
    if ($begin.Count -ne 1){throw 'Missing mixed reader admission'}
    $reader=$begin[0].Groups[1].Value
    if ($reader -eq $Writer){throw 'Reader and writer identical'}
    $returns=@([regex]::Matches($Data,('(?m)^ZEROOS_P3_USER_FILE_RET PID='+$reader+' TOKEN=([1-9][0-9]*) RESULT=([0-9]+)\r?
}
function Invoke-ZeroPersistenceTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[switch]$Binary) {
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    $caseName='persistence'
    if ($Binary){
        $caseName='persistence-binary'
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1','mode=two_separate_qemu_processes','scope=private_raw_nvme_copy',"source_sha256=$($expected.base_disk_sha256)","expected_disk_sha256=$($expected.result_disk_sha256)","expected_partition_sha256=$($expected.partition_sha256)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_sha256 -cne $spec.result_sha256 -or $expected.disk_size -ne 74727936 -or $expected.partition_start_lba -ne 143872 -or @($spec.sectors).Count -ne 11) { throw 'Persistence pin mismatch' }
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256) { throw 'Private persistence disk differs from source' }
        # Only the private copy uses snapshot=off; normal FULL remains snapshot=on.
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private") { throw 'Unexpected private drive configuration' }
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        foreach ($phase in @('write','read')) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -eq 'read') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Persistence $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Persistence $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Persistence $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -BinaryPersistence:$Binary
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Persistence $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Persistence $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Persistence $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Persistence $phase QEMU stderr is not empty" }
            $evidence=[string](Get-Content -LiteralPath $log -Raw)
            if ($Binary){Assert-ZeroPersistenceLog $evidence $phase $spec -Journal}
            else {Assert-ZeroPersistenceLog $evidence $phase $spec}
            if ($Binary){Assert-ZeroBinaryMutationLog $evidence $phase}else{Assert-ZeroUserMutationLog $evidence $phase}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $expected.result_disk_sha256) { throw "Persistence $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Persistence protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Persistence EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

# Independent crash-cut gate on a SECOND private raw disk. No change to
# the original two clean persistence boots or their report.
function Assert-ZeroRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites,[bool]$RepeatCut=$false,[bool]$RejectCorruption=$false) {
    if ($CutWrites -notin @(1,3,5,10) -or $Phase -notin @('cut','recut','recover','reject') -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption) -or ($Phase -eq 'recut' -and -not $RepeatCut) -or ($Phase -eq 'reject' -and -not $RejectCorruption)){throw 'Invalid recovery case'}
    $mask=(1 -shl $CutWrites)-1
    if ($CutWrites -eq 3){$mask=517}
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_') {throw "Recovery $Phase guest failure or wrong path"}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'cut') {
        $patterns+=@("ZEROOS_P3_EXT2_CUT_FUA WRITES=$CutWrites MASK=$mask",'ZEROOS_P3_EXT2_CUT_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_CUT_STOP_OK','ZEROOS_P3_EXT2_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_ROLLBACK_') {throw 'Cut ran rollback'}
        $prefix='CUT'
    } elseif ($Phase -eq 'recut') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_' -or $Data -match '(?m)^ZEROOS_P3_QUIESCE_STOP_OK'){throw 'Recut unexpectedly finished recovery'}
        $prefix='ROLLBACK'
    } elseif ($Phase -eq 'reject') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_'){throw 'Reject ran cut'}
        $prefix='ROLLBACK'
    } else {
        if ($RepeatCut){$mask=28}
        $patterns+=@("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=$mask AFTER=0",'ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_') {throw 'Rollback ran cut'}
        $prefix='ROLLBACK'
    }
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Recovery $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    if ([regex]::Matches($Data,('(?m)^ZEROOS_P3_EXT2_'+$prefix+'_')).Count -ne 4){throw "Recovery $Phase unexpected extra evidence"}
}
function Assert-ZeroIntentRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites=5,[string]$IntentCorruption='') {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_|ZEROOS_P3_EXT2_(CUT_|ROLLBACK_)'){throw 'Intent recovery guest failure or wrong path'}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($CutWrites -notin @(0,5,11)){throw 'Unsupported intent boundary'}
    $mask=(1 -shl $CutWrites)-1
    $after=if ($CutWrites -eq 11){2047}else{0}
    $restoreWrites=if ($CutWrites -eq 5){7}else{2}
    $markers=if ($Phase -eq 'cut') {@('ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404',"ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=$mask WRITES=$($CutWrites+2) FLUSHES=2")} elseif ($Phase -eq 'recover') {@("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=$mask AFTER=$after WRITES=$restoreWrites FLUSHES=3")} elseif ($Phase -eq 'reject') {@('ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0')} else {throw 'Unsupported intent phase'}
    $patterns+=$markers
    # The header/data rejection paths must stop before any ext2 scan,
    # after exactly 67 GPT reads and one/two journal sector reads.
    $dma=if ($Phase -ne 'reject' -or -not $IntentCorruption){'[1-9][0-9]{3,}'}elseif ($IntentCorruption -eq 'header'){'68'}elseif ($IntentCorruption -eq 'data'){'69'}else{throw 'Unsupported intent corruption evidence'}
    $patterns+=@("ZEROOS_P3_EXT2_INTENT_DMA: $dma",'ZEROOS_P3_EXT2_INTENT_STOP_OK')
    if ($Phase -ne 'cut'){$patterns+='ZEROOS_P3_QUIESCE_STOP_OK'}
    $ready=if ($Phase -eq 'cut') {'CUT'} elseif ($Phase -eq 'reject') {'REJECT'} else {'ROLLBACK'}
    $patterns+="ZEROOS_P3_EXT2_INTENT_$($ready)_READY"
    $last=-1
    foreach ($pattern in $patterns){
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Intent $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    $count=if ($Phase -eq 'cut'){5}else{4}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_INTENT_').Count -ne $count){throw 'Extra intent markers'}
}
function Invoke-ZeroRecoveryTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[int]$CutWrites=5,[switch]$RepeatCut,[switch]$RejectCorruption,[switch]$BinaryIntent,[ValidateSet('header','data')][string]$IntentCorruption) {
    if ($IntentCorruption -and (-not $BinaryIntent -or -not $RejectCorruption)){throw 'Invalid journal corruption mode'}
    if ($BinaryIntent -and ($CutWrites -notin @(0,5,11) -or $RepeatCut -or ($RejectCorruption -and $CutWrites -ne 5))){throw 'Invalid binary intent case'}
    if (-not $BinaryIntent -and ($CutWrites -notin @(1,3,5,10) -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption))){throw 'Unsupported recovery cut count'}
    # Keep the five-sector report name for existing consumers.
    $caseName=if ($RejectCorruption) {'recovery-reject'} elseif ($RepeatCut) {'recovery-repeat'} elseif ($CutWrites -eq 5) {'recovery'} else {"recovery-$CutWrites"}
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    if ($BinaryIntent){
        $caseName=if ($IntentCorruption){"recovery-binary-$IntentCorruption"}elseif ($RejectCorruption){'recovery-binary-reject'}elseif ($CutWrites -eq 0){'recovery-binary-old'}elseif ($CutWrites -eq 11){'recovery-binary-new'}else{'recovery-binary'}
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt";$flash=$null;$proc=$null;$ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','scope=independent_private_raw_nvme_copy',"cut=$($CutWrites)_fua_before_transaction_flush",'termination=host_process_kill', "base_sha256=$($expected.base_disk_sha256)") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_start_lba -ne 143872 -or $expected.disk_size -ne 74727936 -or @($spec.sectors).Count -ne 11 -or $spec.result_sha256 -cne $expected.partition_sha256){throw 'Recovery pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256){throw 'Recovery private base mismatch'}
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private"){throw 'Recovery drive configuration mismatch'}
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        # Construct independent expected partial image from the existing
        # exact sector oracle, not the guest log or actual modified disk.
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
        if ($BinaryIntent){
            $header='5a4f5342494e4a31940100006c74ebf517a2570e'.PadRight(1024,'0')
            $body=@($spec.sectors | Where-Object {$_.lba -eq 2040})
            if ($body.Count -ne 1 -or $body[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid intent oracle'}
            for ($i=0;$i -lt 1024;$i++){if ($bytes[8128*512+$i] -ne 0){throw 'Intent base journal not empty'}}
            for ($i=0;$i -lt 512;$i++){
                $bytes[8128*512+$i]=[Convert]::ToByte($header.Substring($i*2,2),16)
                $bytes[8129*512+$i]=[Convert]::ToByte($body[0].hex.Substring($i*2,2),16)
            }
        }
        $cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)
        $cutLbas=if ($CutWrites -eq 0) {@()} elseif ($CutWrites -eq 3) {@($cutOrder[0],$cutOrder[2],$cutOrder[9])} else {$cutOrder[0..($CutWrites-1)]}
        foreach ($lba in $cutLbas) {
            $row=@($spec.sectors | Where-Object {$_.lba -eq $lba})
            if ($row.Count -ne 1 -or $row[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid cut sector oracle'}
            $offset=([int]$expected.partition_start_lba+$lba)*512
            for($i=0;$i -lt 512;$i++){$bytes[$offset+$i]=[Convert]::ToByte($row[0].hex.Substring($i*2,2),16)}
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {$partialHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
        if ($BinaryIntent -and $CutWrites -eq 5 -and $partialHash -ne 'ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'){throw 'Independent binary intent cut hash mismatch'}
        $recutHash=$null
        if ($RepeatCut) {
            # Independently restore the first two sectors from the untouched fixture.
            $original=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
            foreach ($lba in $cutOrder[0..1]) {
                $offset=([int]$expected.partition_start_lba+$lba)*512
                [Array]::Copy($original,$offset,$bytes,$offset,512)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$recutHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            $original=$null
            if ($recutHash -eq $partialHash -or $recutHash -eq $expected.base_disk_sha256 -or $recutHash -eq $expected.result_disk_sha256){throw 'Recut oracle equals another state'}
            "expected_recut_sha256=$recutHash" | Add-Content -LiteralPath $report
        }
        $rejectHash=$null
        if ($RejectCorruption) {
            # Last sector of the ext2 volume, outside all eleven allowed LBAs.
            # Only the independently allocated private image is modified by host.
            $badOffset=if ($IntentCorruption -eq 'header'){8128*512}elseif ($IntentCorruption -eq 'data'){8129*512}else{([int]$expected.partition_start_lba+2047)*512}
            $badByte=[byte]($bytes[$badOffset] -bxor 1)
            $bytes[$badOffset]=$badByte
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$rejectHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            if ($rejectHash -eq $partialHash -or $rejectHash -eq $expected.base_disk_sha256 -or $rejectHash -eq $expected.result_disk_sha256){throw 'Reject oracle equals another state'}
            if ($BinaryIntent -and -not $IntentCorruption -and $rejectHash -ne '416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'){throw 'Independent binary intent rejection hash mismatch'}
            "expected_reject_sha256=$rejectHash" | Add-Content -LiteralPath $report
        }
        $bytes=$null
        if ($partialHash -eq $expected.base_disk_sha256 -or $partialHash -eq $expected.result_disk_sha256){throw 'Partial oracle equals endpoint'}
        "expected_partial_sha256=$partialHash" | Add-Content -LiteralPath $report
        $phases=if ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}
        foreach ($phase in $phases) {
            if ($phase -eq 'reject') {
                if ($null -ne $proc -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $partialHash){throw 'Reject input not exact interrupted image'}
                $handle=[IO.File]::Open((Resolve-Path -LiteralPath $private).Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {$handle.Position=$badOffset;$handle.WriteByte($badByte);$handle.Flush($true)} finally {$handle.Dispose()}
                if ((Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $rejectHash){throw 'Injected corrupt image differs from oracle'}
                if ($IntentCorruption){"host_journal_corruption=$IntentCorruption" | Add-Content -LiteralPath $report}
                else {'host_corruption_lba=2047' | Add-Content -LiteralPath $report}
            }
            if ($phase -ne 'cut') {
                Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force
                (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false
            }
            $name="$caseName-$phase";$log="logs/$name.serial.log";$err="logs/$name.stderr.log";$out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try {$port=([Net.IPEndPoint]$listener.LocalEndpoint).Port} finally {$listener.Stop()}
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:$($port),server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            "$($phase)_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)){throw "Recovery $phase process handle unavailable"}
            "$($phase)_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew();$ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited){throw "Recovery $phase QEMU exited before boot"}
                $data='';if (Test-Path -LiteralPath $log){try {$data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop)} catch {}}
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED'){throw "Recovery $phase boot failed"}
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$'){$ready=$true;break}
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready){throw "Recovery $phase boot timeout"}
            if ($BinaryIntent){Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites -BinaryIntent}
            else {Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites}
            if ($phase -in @('cut','recut')) {
                if ($proc.HasExited){throw 'Cut QEMU exited before forced kill'}
                $proc.Kill()
                if ($phase -eq 'cut') {'cut_host_kill=1' | Add-Content -LiteralPath $report}
                else {'recut_host_kill=1' | Add-Content -LiteralPath $report}
            } else {"$($phase)_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exited=$proc.WaitForExit(15000)
            "$($phase)_wait_for_exit=$exited" | Add-Content -LiteralPath $report
            if (-not $exited){throw "Recovery $phase exit timeout"}
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode){throw "Recovery $phase exit code unavailable"}
            "$($phase)_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -in @('cut','recut') -and $exitCode -eq 0) -or ($phase -in @('recover','reject') -and $exitCode -ne 0)){throw "Recovery $phase unexpected exit code $exitCode"}
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0){throw "Recovery $phase stderr nonempty"}
            if ($BinaryIntent){Assert-ZeroIntentRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites $IntentCorruption}
            else {Assert-ZeroRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites ([bool]$RepeatCut) ([bool]$RejectCorruption)}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            $want=if ($phase -eq 'cut') {$partialHash} elseif ($phase -eq 'recut') {$recutHash} elseif ($phase -eq 'reject') {$rejectHash} elseif ($BinaryIntent -and $CutWrites -eq 11) {$expected.result_disk_sha256} else {$expected.base_disk_sha256}
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $want){throw "Recovery $phase full disk hash mismatch: $hash"}
            @("$($phase)_disk_sha256=$hash","$($phase)_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "RECOVERY $CutWrites $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch {('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
    finally {
        if ($null -ne $proc){if (-not $proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture){$ok=$false;throw "Recovery protected fixture changed: $fixture"}
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)){$ok=$false;throw 'Recovery EFI changed'}
        } catch {$ok=$false;('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
        finally {
            if ($null -ne $flash){Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue}
            @(('final_status='+$(if ($ok){'PASS'}else{'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}
)))
    $blocks=@([regex]::Matches($Data,('(?m)^(?:zero> )?TASK BLOCK: '+$reader+'\r?
}
function Invoke-ZeroPersistenceTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[switch]$Binary) {
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    $caseName='persistence'
    if ($Binary){
        $caseName='persistence-binary'
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1','mode=two_separate_qemu_processes','scope=private_raw_nvme_copy',"source_sha256=$($expected.base_disk_sha256)","expected_disk_sha256=$($expected.result_disk_sha256)","expected_partition_sha256=$($expected.partition_sha256)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_sha256 -cne $spec.result_sha256 -or $expected.disk_size -ne 74727936 -or $expected.partition_start_lba -ne 143872 -or @($spec.sectors).Count -ne 11) { throw 'Persistence pin mismatch' }
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256) { throw 'Private persistence disk differs from source' }
        # Only the private copy uses snapshot=off; normal FULL remains snapshot=on.
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private") { throw 'Unexpected private drive configuration' }
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        foreach ($phase in @('write','read')) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -eq 'read') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Persistence $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Persistence $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Persistence $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -BinaryPersistence:$Binary
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Persistence $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Persistence $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Persistence $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Persistence $phase QEMU stderr is not empty" }
            $evidence=[string](Get-Content -LiteralPath $log -Raw)
            if ($Binary){Assert-ZeroPersistenceLog $evidence $phase $spec -Journal}
            else {Assert-ZeroPersistenceLog $evidence $phase $spec}
            if ($Binary){Assert-ZeroBinaryMutationLog $evidence $phase}else{Assert-ZeroUserMutationLog $evidence $phase}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $expected.result_disk_sha256) { throw "Persistence $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Persistence protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Persistence EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

# Independent crash-cut gate on a SECOND private raw disk. No change to
# the original two clean persistence boots or their report.
function Assert-ZeroRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites,[bool]$RepeatCut=$false,[bool]$RejectCorruption=$false) {
    if ($CutWrites -notin @(1,3,5,10) -or $Phase -notin @('cut','recut','recover','reject') -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption) -or ($Phase -eq 'recut' -and -not $RepeatCut) -or ($Phase -eq 'reject' -and -not $RejectCorruption)){throw 'Invalid recovery case'}
    $mask=(1 -shl $CutWrites)-1
    if ($CutWrites -eq 3){$mask=517}
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_') {throw "Recovery $Phase guest failure or wrong path"}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'cut') {
        $patterns+=@("ZEROOS_P3_EXT2_CUT_FUA WRITES=$CutWrites MASK=$mask",'ZEROOS_P3_EXT2_CUT_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_CUT_STOP_OK','ZEROOS_P3_EXT2_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_ROLLBACK_') {throw 'Cut ran rollback'}
        $prefix='CUT'
    } elseif ($Phase -eq 'recut') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_' -or $Data -match '(?m)^ZEROOS_P3_QUIESCE_STOP_OK'){throw 'Recut unexpectedly finished recovery'}
        $prefix='ROLLBACK'
    } elseif ($Phase -eq 'reject') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_'){throw 'Reject ran cut'}
        $prefix='ROLLBACK'
    } else {
        if ($RepeatCut){$mask=28}
        $patterns+=@("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=$mask AFTER=0",'ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_') {throw 'Rollback ran cut'}
        $prefix='ROLLBACK'
    }
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Recovery $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    if ([regex]::Matches($Data,('(?m)^ZEROOS_P3_EXT2_'+$prefix+'_')).Count -ne 4){throw "Recovery $Phase unexpected extra evidence"}
}
function Assert-ZeroIntentRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites=5,[string]$IntentCorruption='') {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_|ZEROOS_P3_EXT2_(CUT_|ROLLBACK_)'){throw 'Intent recovery guest failure or wrong path'}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($CutWrites -notin @(0,5,11)){throw 'Unsupported intent boundary'}
    $mask=(1 -shl $CutWrites)-1
    $after=if ($CutWrites -eq 11){2047}else{0}
    $restoreWrites=if ($CutWrites -eq 5){7}else{2}
    $markers=if ($Phase -eq 'cut') {@('ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404',"ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=$mask WRITES=$($CutWrites+2) FLUSHES=2")} elseif ($Phase -eq 'recover') {@("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=$mask AFTER=$after WRITES=$restoreWrites FLUSHES=3")} elseif ($Phase -eq 'reject') {@('ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0')} else {throw 'Unsupported intent phase'}
    $patterns+=$markers
    # The header/data rejection paths must stop before any ext2 scan,
    # after exactly 67 GPT reads and one/two journal sector reads.
    $dma=if ($Phase -ne 'reject' -or -not $IntentCorruption){'[1-9][0-9]{3,}'}elseif ($IntentCorruption -eq 'header'){'68'}elseif ($IntentCorruption -eq 'data'){'69'}else{throw 'Unsupported intent corruption evidence'}
    $patterns+=@("ZEROOS_P3_EXT2_INTENT_DMA: $dma",'ZEROOS_P3_EXT2_INTENT_STOP_OK')
    if ($Phase -ne 'cut'){$patterns+='ZEROOS_P3_QUIESCE_STOP_OK'}
    $ready=if ($Phase -eq 'cut') {'CUT'} elseif ($Phase -eq 'reject') {'REJECT'} else {'ROLLBACK'}
    $patterns+="ZEROOS_P3_EXT2_INTENT_$($ready)_READY"
    $last=-1
    foreach ($pattern in $patterns){
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Intent $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    $count=if ($Phase -eq 'cut'){5}else{4}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_INTENT_').Count -ne $count){throw 'Extra intent markers'}
}
function Invoke-ZeroRecoveryTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[int]$CutWrites=5,[switch]$RepeatCut,[switch]$RejectCorruption,[switch]$BinaryIntent,[ValidateSet('header','data')][string]$IntentCorruption) {
    if ($IntentCorruption -and (-not $BinaryIntent -or -not $RejectCorruption)){throw 'Invalid journal corruption mode'}
    if ($BinaryIntent -and ($CutWrites -notin @(0,5,11) -or $RepeatCut -or ($RejectCorruption -and $CutWrites -ne 5))){throw 'Invalid binary intent case'}
    if (-not $BinaryIntent -and ($CutWrites -notin @(1,3,5,10) -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption))){throw 'Unsupported recovery cut count'}
    # Keep the five-sector report name for existing consumers.
    $caseName=if ($RejectCorruption) {'recovery-reject'} elseif ($RepeatCut) {'recovery-repeat'} elseif ($CutWrites -eq 5) {'recovery'} else {"recovery-$CutWrites"}
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    if ($BinaryIntent){
        $caseName=if ($IntentCorruption){"recovery-binary-$IntentCorruption"}elseif ($RejectCorruption){'recovery-binary-reject'}elseif ($CutWrites -eq 0){'recovery-binary-old'}elseif ($CutWrites -eq 11){'recovery-binary-new'}else{'recovery-binary'}
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt";$flash=$null;$proc=$null;$ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','scope=independent_private_raw_nvme_copy',"cut=$($CutWrites)_fua_before_transaction_flush",'termination=host_process_kill', "base_sha256=$($expected.base_disk_sha256)") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_start_lba -ne 143872 -or $expected.disk_size -ne 74727936 -or @($spec.sectors).Count -ne 11 -or $spec.result_sha256 -cne $expected.partition_sha256){throw 'Recovery pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256){throw 'Recovery private base mismatch'}
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private"){throw 'Recovery drive configuration mismatch'}
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        # Construct independent expected partial image from the existing
        # exact sector oracle, not the guest log or actual modified disk.
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
        if ($BinaryIntent){
            $header='5a4f5342494e4a31940100006c74ebf517a2570e'.PadRight(1024,'0')
            $body=@($spec.sectors | Where-Object {$_.lba -eq 2040})
            if ($body.Count -ne 1 -or $body[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid intent oracle'}
            for ($i=0;$i -lt 1024;$i++){if ($bytes[8128*512+$i] -ne 0){throw 'Intent base journal not empty'}}
            for ($i=0;$i -lt 512;$i++){
                $bytes[8128*512+$i]=[Convert]::ToByte($header.Substring($i*2,2),16)
                $bytes[8129*512+$i]=[Convert]::ToByte($body[0].hex.Substring($i*2,2),16)
            }
        }
        $cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)
        $cutLbas=if ($CutWrites -eq 0) {@()} elseif ($CutWrites -eq 3) {@($cutOrder[0],$cutOrder[2],$cutOrder[9])} else {$cutOrder[0..($CutWrites-1)]}
        foreach ($lba in $cutLbas) {
            $row=@($spec.sectors | Where-Object {$_.lba -eq $lba})
            if ($row.Count -ne 1 -or $row[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid cut sector oracle'}
            $offset=([int]$expected.partition_start_lba+$lba)*512
            for($i=0;$i -lt 512;$i++){$bytes[$offset+$i]=[Convert]::ToByte($row[0].hex.Substring($i*2,2),16)}
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {$partialHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
        if ($BinaryIntent -and $CutWrites -eq 5 -and $partialHash -ne 'ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'){throw 'Independent binary intent cut hash mismatch'}
        $recutHash=$null
        if ($RepeatCut) {
            # Independently restore the first two sectors from the untouched fixture.
            $original=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
            foreach ($lba in $cutOrder[0..1]) {
                $offset=([int]$expected.partition_start_lba+$lba)*512
                [Array]::Copy($original,$offset,$bytes,$offset,512)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$recutHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            $original=$null
            if ($recutHash -eq $partialHash -or $recutHash -eq $expected.base_disk_sha256 -or $recutHash -eq $expected.result_disk_sha256){throw 'Recut oracle equals another state'}
            "expected_recut_sha256=$recutHash" | Add-Content -LiteralPath $report
        }
        $rejectHash=$null
        if ($RejectCorruption) {
            # Last sector of the ext2 volume, outside all eleven allowed LBAs.
            # Only the independently allocated private image is modified by host.
            $badOffset=if ($IntentCorruption -eq 'header'){8128*512}elseif ($IntentCorruption -eq 'data'){8129*512}else{([int]$expected.partition_start_lba+2047)*512}
            $badByte=[byte]($bytes[$badOffset] -bxor 1)
            $bytes[$badOffset]=$badByte
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$rejectHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            if ($rejectHash -eq $partialHash -or $rejectHash -eq $expected.base_disk_sha256 -or $rejectHash -eq $expected.result_disk_sha256){throw 'Reject oracle equals another state'}
            if ($BinaryIntent -and -not $IntentCorruption -and $rejectHash -ne '416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'){throw 'Independent binary intent rejection hash mismatch'}
            "expected_reject_sha256=$rejectHash" | Add-Content -LiteralPath $report
        }
        $bytes=$null
        if ($partialHash -eq $expected.base_disk_sha256 -or $partialHash -eq $expected.result_disk_sha256){throw 'Partial oracle equals endpoint'}
        "expected_partial_sha256=$partialHash" | Add-Content -LiteralPath $report
        $phases=if ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}
        foreach ($phase in $phases) {
            if ($phase -eq 'reject') {
                if ($null -ne $proc -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $partialHash){throw 'Reject input not exact interrupted image'}
                $handle=[IO.File]::Open((Resolve-Path -LiteralPath $private).Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {$handle.Position=$badOffset;$handle.WriteByte($badByte);$handle.Flush($true)} finally {$handle.Dispose()}
                if ((Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $rejectHash){throw 'Injected corrupt image differs from oracle'}
                if ($IntentCorruption){"host_journal_corruption=$IntentCorruption" | Add-Content -LiteralPath $report}
                else {'host_corruption_lba=2047' | Add-Content -LiteralPath $report}
            }
            if ($phase -ne 'cut') {
                Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force
                (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false
            }
            $name="$caseName-$phase";$log="logs/$name.serial.log";$err="logs/$name.stderr.log";$out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try {$port=([Net.IPEndPoint]$listener.LocalEndpoint).Port} finally {$listener.Stop()}
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:$($port),server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            "$($phase)_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)){throw "Recovery $phase process handle unavailable"}
            "$($phase)_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew();$ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited){throw "Recovery $phase QEMU exited before boot"}
                $data='';if (Test-Path -LiteralPath $log){try {$data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop)} catch {}}
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED'){throw "Recovery $phase boot failed"}
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$'){$ready=$true;break}
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready){throw "Recovery $phase boot timeout"}
            if ($BinaryIntent){Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites -BinaryIntent}
            else {Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites}
            if ($phase -in @('cut','recut')) {
                if ($proc.HasExited){throw 'Cut QEMU exited before forced kill'}
                $proc.Kill()
                if ($phase -eq 'cut') {'cut_host_kill=1' | Add-Content -LiteralPath $report}
                else {'recut_host_kill=1' | Add-Content -LiteralPath $report}
            } else {"$($phase)_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exited=$proc.WaitForExit(15000)
            "$($phase)_wait_for_exit=$exited" | Add-Content -LiteralPath $report
            if (-not $exited){throw "Recovery $phase exit timeout"}
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode){throw "Recovery $phase exit code unavailable"}
            "$($phase)_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -in @('cut','recut') -and $exitCode -eq 0) -or ($phase -in @('recover','reject') -and $exitCode -ne 0)){throw "Recovery $phase unexpected exit code $exitCode"}
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0){throw "Recovery $phase stderr nonempty"}
            if ($BinaryIntent){Assert-ZeroIntentRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites $IntentCorruption}
            else {Assert-ZeroRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites ([bool]$RepeatCut) ([bool]$RejectCorruption)}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            $want=if ($phase -eq 'cut') {$partialHash} elseif ($phase -eq 'recut') {$recutHash} elseif ($phase -eq 'reject') {$rejectHash} elseif ($BinaryIntent -and $CutWrites -eq 11) {$expected.result_disk_sha256} else {$expected.base_disk_sha256}
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $want){throw "Recovery $phase full disk hash mismatch: $hash"}
            @("$($phase)_disk_sha256=$hash","$($phase)_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "RECOVERY $CutWrites $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch {('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
    finally {
        if ($null -ne $proc){if (-not $proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture){$ok=$false;throw "Recovery protected fixture changed: $fixture"}
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)){$ok=$false;throw 'Recovery EFI changed'}
        } catch {$ok=$false;('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
        finally {
            if ($null -ne $flash){Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue}
            @(('final_status='+$(if ($ok){'PASS'}else{'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}
)) | Where-Object {$_.Index -gt $begin[0].Index})
    $want=@('700','200','0','18446744073709551614','18446744073709551611','18446744073709551602','18446744073709551602','18446744073709551594','18446744073709551578','18446744073709551594','900','144','18','12','256','5000','256','120','18446744073709551611','18446744073709551521','18446744073709551602','1','2','3','4','18446744073709551592','0','200','0','256','18446744073709551611','0','256','18446744073709551602','256','0','18446744073709551607','5','0','0','0','0','0','18446744073709551607','4294967313','6','0','17','0','0','256','0','18446744073709551607','18446744073709551614','18446744073709551594')
    if ($returns.Count -ne 55 -or $blocks.Count -ne 55){throw 'Mixed read request count'}
    [UInt64]$last=0
    for ($i=0;$i -lt 55;$i++){
        [UInt64]$token=0
        if (-not [UInt64]::TryParse($returns[$i].Groups[1].Value,[ref]$token) -or $token -le $last -or $returns[$i].Groups[2].Value -cne $want[$i] -or $blocks[$i].Index -ge $returns[$i].Index -or ($i -gt 0 -and $blocks[$i].Index -le $returns[$i-1].Index)){throw 'Mixed reader token/result/block order'}
        $last=$token
    }
    $patterns=@('ZEROOS_P3_MIX_WAIT_UI','ZeroOS 0\.30\.7 / Rust x86-64 / UEFI','ZEROOS_P3_MIX_UI_VERSION_OK','ZEROOS_P3_MIX_READER_RESUMED','ZEROOS_P3_MIX_FINAL_FLUSH CID=[0-9]+','ZEROOS_P3_MIX_FINAL_STOP_OK',"ZEROOS_P3_MIX_DONE READER=$reader READS=55 WRITES=17")
    $indexes=@();$prev=$begin[0].Index
    foreach ($pattern in $patterns){
        $m=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?
}
function Invoke-ZeroPersistenceTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[switch]$Binary) {
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    $caseName='persistence'
    if ($Binary){
        $caseName='persistence-binary'
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1','mode=two_separate_qemu_processes','scope=private_raw_nvme_copy',"source_sha256=$($expected.base_disk_sha256)","expected_disk_sha256=$($expected.result_disk_sha256)","expected_partition_sha256=$($expected.partition_sha256)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_sha256 -cne $spec.result_sha256 -or $expected.disk_size -ne 74727936 -or $expected.partition_start_lba -ne 143872 -or @($spec.sectors).Count -ne 11) { throw 'Persistence pin mismatch' }
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256) { throw 'Private persistence disk differs from source' }
        # Only the private copy uses snapshot=off; normal FULL remains snapshot=on.
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private") { throw 'Unexpected private drive configuration' }
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        foreach ($phase in @('write','read')) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -eq 'read') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Persistence $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Persistence $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Persistence $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -BinaryPersistence:$Binary
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Persistence $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Persistence $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Persistence $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Persistence $phase QEMU stderr is not empty" }
            $evidence=[string](Get-Content -LiteralPath $log -Raw)
            if ($Binary){Assert-ZeroPersistenceLog $evidence $phase $spec -Journal}
            else {Assert-ZeroPersistenceLog $evidence $phase $spec}
            if ($Binary){Assert-ZeroBinaryMutationLog $evidence $phase}else{Assert-ZeroUserMutationLog $evidence $phase}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $expected.result_disk_sha256) { throw "Persistence $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Persistence protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Persistence EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

# Independent crash-cut gate on a SECOND private raw disk. No change to
# the original two clean persistence boots or their report.
function Assert-ZeroRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites,[bool]$RepeatCut=$false,[bool]$RejectCorruption=$false) {
    if ($CutWrites -notin @(1,3,5,10) -or $Phase -notin @('cut','recut','recover','reject') -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption) -or ($Phase -eq 'recut' -and -not $RepeatCut) -or ($Phase -eq 'reject' -and -not $RejectCorruption)){throw 'Invalid recovery case'}
    $mask=(1 -shl $CutWrites)-1
    if ($CutWrites -eq 3){$mask=517}
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_') {throw "Recovery $Phase guest failure or wrong path"}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'cut') {
        $patterns+=@("ZEROOS_P3_EXT2_CUT_FUA WRITES=$CutWrites MASK=$mask",'ZEROOS_P3_EXT2_CUT_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_CUT_STOP_OK','ZEROOS_P3_EXT2_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_ROLLBACK_') {throw 'Cut ran rollback'}
        $prefix='CUT'
    } elseif ($Phase -eq 'recut') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_' -or $Data -match '(?m)^ZEROOS_P3_QUIESCE_STOP_OK'){throw 'Recut unexpectedly finished recovery'}
        $prefix='ROLLBACK'
    } elseif ($Phase -eq 'reject') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_'){throw 'Reject ran cut'}
        $prefix='ROLLBACK'
    } else {
        if ($RepeatCut){$mask=28}
        $patterns+=@("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=$mask AFTER=0",'ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_') {throw 'Rollback ran cut'}
        $prefix='ROLLBACK'
    }
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Recovery $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    if ([regex]::Matches($Data,('(?m)^ZEROOS_P3_EXT2_'+$prefix+'_')).Count -ne 4){throw "Recovery $Phase unexpected extra evidence"}
}
function Assert-ZeroIntentRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites=5,[string]$IntentCorruption='') {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_|ZEROOS_P3_EXT2_(CUT_|ROLLBACK_)'){throw 'Intent recovery guest failure or wrong path'}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($CutWrites -notin @(0,5,11)){throw 'Unsupported intent boundary'}
    $mask=(1 -shl $CutWrites)-1
    $after=if ($CutWrites -eq 11){2047}else{0}
    $restoreWrites=if ($CutWrites -eq 5){7}else{2}
    $markers=if ($Phase -eq 'cut') {@('ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404',"ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=$mask WRITES=$($CutWrites+2) FLUSHES=2")} elseif ($Phase -eq 'recover') {@("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=$mask AFTER=$after WRITES=$restoreWrites FLUSHES=3")} elseif ($Phase -eq 'reject') {@('ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0')} else {throw 'Unsupported intent phase'}
    $patterns+=$markers
    # The header/data rejection paths must stop before any ext2 scan,
    # after exactly 67 GPT reads and one/two journal sector reads.
    $dma=if ($Phase -ne 'reject' -or -not $IntentCorruption){'[1-9][0-9]{3,}'}elseif ($IntentCorruption -eq 'header'){'68'}elseif ($IntentCorruption -eq 'data'){'69'}else{throw 'Unsupported intent corruption evidence'}
    $patterns+=@("ZEROOS_P3_EXT2_INTENT_DMA: $dma",'ZEROOS_P3_EXT2_INTENT_STOP_OK')
    if ($Phase -ne 'cut'){$patterns+='ZEROOS_P3_QUIESCE_STOP_OK'}
    $ready=if ($Phase -eq 'cut') {'CUT'} elseif ($Phase -eq 'reject') {'REJECT'} else {'ROLLBACK'}
    $patterns+="ZEROOS_P3_EXT2_INTENT_$($ready)_READY"
    $last=-1
    foreach ($pattern in $patterns){
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Intent $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    $count=if ($Phase -eq 'cut'){5}else{4}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_INTENT_').Count -ne $count){throw 'Extra intent markers'}
}
function Invoke-ZeroRecoveryTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[int]$CutWrites=5,[switch]$RepeatCut,[switch]$RejectCorruption,[switch]$BinaryIntent,[ValidateSet('header','data')][string]$IntentCorruption) {
    if ($IntentCorruption -and (-not $BinaryIntent -or -not $RejectCorruption)){throw 'Invalid journal corruption mode'}
    if ($BinaryIntent -and ($CutWrites -notin @(0,5,11) -or $RepeatCut -or ($RejectCorruption -and $CutWrites -ne 5))){throw 'Invalid binary intent case'}
    if (-not $BinaryIntent -and ($CutWrites -notin @(1,3,5,10) -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption))){throw 'Unsupported recovery cut count'}
    # Keep the five-sector report name for existing consumers.
    $caseName=if ($RejectCorruption) {'recovery-reject'} elseif ($RepeatCut) {'recovery-repeat'} elseif ($CutWrites -eq 5) {'recovery'} else {"recovery-$CutWrites"}
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    if ($BinaryIntent){
        $caseName=if ($IntentCorruption){"recovery-binary-$IntentCorruption"}elseif ($RejectCorruption){'recovery-binary-reject'}elseif ($CutWrites -eq 0){'recovery-binary-old'}elseif ($CutWrites -eq 11){'recovery-binary-new'}else{'recovery-binary'}
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt";$flash=$null;$proc=$null;$ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','scope=independent_private_raw_nvme_copy',"cut=$($CutWrites)_fua_before_transaction_flush",'termination=host_process_kill', "base_sha256=$($expected.base_disk_sha256)") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_start_lba -ne 143872 -or $expected.disk_size -ne 74727936 -or @($spec.sectors).Count -ne 11 -or $spec.result_sha256 -cne $expected.partition_sha256){throw 'Recovery pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256){throw 'Recovery private base mismatch'}
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private"){throw 'Recovery drive configuration mismatch'}
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        # Construct independent expected partial image from the existing
        # exact sector oracle, not the guest log or actual modified disk.
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
        if ($BinaryIntent){
            $header='5a4f5342494e4a31940100006c74ebf517a2570e'.PadRight(1024,'0')
            $body=@($spec.sectors | Where-Object {$_.lba -eq 2040})
            if ($body.Count -ne 1 -or $body[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid intent oracle'}
            for ($i=0;$i -lt 1024;$i++){if ($bytes[8128*512+$i] -ne 0){throw 'Intent base journal not empty'}}
            for ($i=0;$i -lt 512;$i++){
                $bytes[8128*512+$i]=[Convert]::ToByte($header.Substring($i*2,2),16)
                $bytes[8129*512+$i]=[Convert]::ToByte($body[0].hex.Substring($i*2,2),16)
            }
        }
        $cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)
        $cutLbas=if ($CutWrites -eq 0) {@()} elseif ($CutWrites -eq 3) {@($cutOrder[0],$cutOrder[2],$cutOrder[9])} else {$cutOrder[0..($CutWrites-1)]}
        foreach ($lba in $cutLbas) {
            $row=@($spec.sectors | Where-Object {$_.lba -eq $lba})
            if ($row.Count -ne 1 -or $row[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid cut sector oracle'}
            $offset=([int]$expected.partition_start_lba+$lba)*512
            for($i=0;$i -lt 512;$i++){$bytes[$offset+$i]=[Convert]::ToByte($row[0].hex.Substring($i*2,2),16)}
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {$partialHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
        if ($BinaryIntent -and $CutWrites -eq 5 -and $partialHash -ne 'ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'){throw 'Independent binary intent cut hash mismatch'}
        $recutHash=$null
        if ($RepeatCut) {
            # Independently restore the first two sectors from the untouched fixture.
            $original=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
            foreach ($lba in $cutOrder[0..1]) {
                $offset=([int]$expected.partition_start_lba+$lba)*512
                [Array]::Copy($original,$offset,$bytes,$offset,512)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$recutHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            $original=$null
            if ($recutHash -eq $partialHash -or $recutHash -eq $expected.base_disk_sha256 -or $recutHash -eq $expected.result_disk_sha256){throw 'Recut oracle equals another state'}
            "expected_recut_sha256=$recutHash" | Add-Content -LiteralPath $report
        }
        $rejectHash=$null
        if ($RejectCorruption) {
            # Last sector of the ext2 volume, outside all eleven allowed LBAs.
            # Only the independently allocated private image is modified by host.
            $badOffset=if ($IntentCorruption -eq 'header'){8128*512}elseif ($IntentCorruption -eq 'data'){8129*512}else{([int]$expected.partition_start_lba+2047)*512}
            $badByte=[byte]($bytes[$badOffset] -bxor 1)
            $bytes[$badOffset]=$badByte
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$rejectHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            if ($rejectHash -eq $partialHash -or $rejectHash -eq $expected.base_disk_sha256 -or $rejectHash -eq $expected.result_disk_sha256){throw 'Reject oracle equals another state'}
            if ($BinaryIntent -and -not $IntentCorruption -and $rejectHash -ne '416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'){throw 'Independent binary intent rejection hash mismatch'}
            "expected_reject_sha256=$rejectHash" | Add-Content -LiteralPath $report
        }
        $bytes=$null
        if ($partialHash -eq $expected.base_disk_sha256 -or $partialHash -eq $expected.result_disk_sha256){throw 'Partial oracle equals endpoint'}
        "expected_partial_sha256=$partialHash" | Add-Content -LiteralPath $report
        $phases=if ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}
        foreach ($phase in $phases) {
            if ($phase -eq 'reject') {
                if ($null -ne $proc -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $partialHash){throw 'Reject input not exact interrupted image'}
                $handle=[IO.File]::Open((Resolve-Path -LiteralPath $private).Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {$handle.Position=$badOffset;$handle.WriteByte($badByte);$handle.Flush($true)} finally {$handle.Dispose()}
                if ((Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $rejectHash){throw 'Injected corrupt image differs from oracle'}
                if ($IntentCorruption){"host_journal_corruption=$IntentCorruption" | Add-Content -LiteralPath $report}
                else {'host_corruption_lba=2047' | Add-Content -LiteralPath $report}
            }
            if ($phase -ne 'cut') {
                Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force
                (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false
            }
            $name="$caseName-$phase";$log="logs/$name.serial.log";$err="logs/$name.stderr.log";$out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try {$port=([Net.IPEndPoint]$listener.LocalEndpoint).Port} finally {$listener.Stop()}
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:$($port),server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            "$($phase)_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)){throw "Recovery $phase process handle unavailable"}
            "$($phase)_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew();$ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited){throw "Recovery $phase QEMU exited before boot"}
                $data='';if (Test-Path -LiteralPath $log){try {$data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop)} catch {}}
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED'){throw "Recovery $phase boot failed"}
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$'){$ready=$true;break}
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready){throw "Recovery $phase boot timeout"}
            if ($BinaryIntent){Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites -BinaryIntent}
            else {Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites}
            if ($phase -in @('cut','recut')) {
                if ($proc.HasExited){throw 'Cut QEMU exited before forced kill'}
                $proc.Kill()
                if ($phase -eq 'cut') {'cut_host_kill=1' | Add-Content -LiteralPath $report}
                else {'recut_host_kill=1' | Add-Content -LiteralPath $report}
            } else {"$($phase)_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exited=$proc.WaitForExit(15000)
            "$($phase)_wait_for_exit=$exited" | Add-Content -LiteralPath $report
            if (-not $exited){throw "Recovery $phase exit timeout"}
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode){throw "Recovery $phase exit code unavailable"}
            "$($phase)_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -in @('cut','recut') -and $exitCode -eq 0) -or ($phase -in @('recover','reject') -and $exitCode -ne 0)){throw "Recovery $phase unexpected exit code $exitCode"}
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0){throw "Recovery $phase stderr nonempty"}
            if ($BinaryIntent){Assert-ZeroIntentRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites $IntentCorruption}
            else {Assert-ZeroRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites ([bool]$RepeatCut) ([bool]$RejectCorruption)}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            $want=if ($phase -eq 'cut') {$partialHash} elseif ($phase -eq 'recut') {$recutHash} elseif ($phase -eq 'reject') {$rejectHash} elseif ($BinaryIntent -and $CutWrites -eq 11) {$expected.result_disk_sha256} else {$expected.base_disk_sha256}
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $want){throw "Recovery $phase full disk hash mismatch: $hash"}
            @("$($phase)_disk_sha256=$hash","$($phase)_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "RECOVERY $CutWrites $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch {('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
    finally {
        if ($null -ne $proc){if (-not $proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture){$ok=$false;throw "Recovery protected fixture changed: $fixture"}
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)){$ok=$false;throw 'Recovery EFI changed'}
        } catch {$ok=$false;('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
        finally {
            if ($null -ne $flash){Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue}
            @(('final_status='+$(if ($ok){'PASS'}else{'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}
)) | Where-Object {$_.Index -gt $begin[0].Index})
        if ($m.Count -ne 1 -or $m[0].Index -le $prev){throw "Mixed order: $pattern"}
        $prev=$m[0].Index;$indexes+=$prev
    }
    $exit=@([regex]::Matches($Data,("(?m)^TASK ELF EXIT: $reader STATUS: 77\r?$")) | Where-Object {$_.Index -gt $begin[0].Index})
    $reap=@([regex]::Matches($Data,("(?m)^ZEROOS_P3_USER_FILE_REAP PID=$reader HANDLES=1\r?$")))
    # Deterministic alternation of completed requests, not merely two PIDs.
    if ($returns[0].Index -ge $indexes[0] -or $returns[1].Index -le $indexes[2] -or $indexes[2] -ge $Base -or $returns[15].Index -ge $Base -or $indexes[3] -le $CommitReturn -or $returns[16].Index -le $indexes[3] -or $CommitStop -ge $indexes[3]){throw 'Mixed read/write/UI interleave'}
    if ($exit.Count -ne 1 -or $reap.Count -ne 1 -or $returns[54].Index -ge $exit[0].Index -or $exit[0].Index -ge $indexes[4] -or $indexes[6] -ge $reap[0].Index -or $reap[0].Index -ge $Clean){throw 'Mixed cleanup/barrier'}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_MIX_').Count -ne 7){throw 'Unexpected mixed evidence'}
}
function Invoke-ZeroPersistenceTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[switch]$Binary) {
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    $caseName='persistence'
    if ($Binary){
        $caseName='persistence-binary'
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt"
    $flash=$null; $proc=$null; $ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','profile=ram256-cpu1','mode=two_separate_qemu_processes','scope=private_raw_nvme_copy',"source_sha256=$($expected.base_disk_sha256)","expected_disk_sha256=$($expected.result_disk_sha256)","expected_partition_sha256=$($expected.partition_sha256)","efi_sha256=$EfiHash") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_sha256 -cne $spec.result_sha256 -or $expected.disk_size -ne 74727936 -or $expected.partition_start_lba -ne 143872 -or @($spec.sectors).Count -ne 11) { throw 'Persistence pin mismatch' }
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256) { throw 'Private persistence disk differs from source' }
        # Only the private copy uses snapshot=off; normal FULL remains snapshot=on.
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private") { throw 'Unexpected private drive configuration' }
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        foreach ($phase in @('write','read')) {
            # Fresh UEFI VARS and QEMU process, same disk; no disk replacement.
            if ($phase -eq 'read') { Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force; (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false }
            $name="$caseName-$phase"; $log="logs/$name.serial.log"; $err="logs/$name.stderr.log"; $out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try { $port=([Net.IPEndPoint]$listener.LocalEndpoint).Port } finally { $listener.Stop() }
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:${port},server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            # Windows PowerShell may lose ExitCode for a redirected Start-Process
            # unless the Process handle is opened while the child is still alive.
            # Keep the same Process object (and its handle) until Dispose.
            "${phase}_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)) { throw "Persistence $phase process handle unavailable" }
            "${phase}_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew(); $ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited) { throw "Persistence $phase QEMU exited before boot" }
                $data=''; if (Test-Path -LiteralPath $log) { try { $data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop) } catch {} }
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED') { throw "Persistence $phase boot failed" }
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$') { $ready=$true;break }
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready) { throw "Persistence $phase boot timeout" }
            Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -BinaryPersistence:$Binary
            # Invoke-ZeroInputTest returns only after a successful QMP quit reply.
            "${phase}_qmp_quit_ack=1" | Add-Content -LiteralPath $report
            $exitWatch=[Diagnostics.Stopwatch]::StartNew()
            $exited=$proc.WaitForExit(15000)
            @( "${phase}_wait_for_exit=$exited", ("${phase}_exit_wait_ms={0:F2}" -f $exitWatch.Elapsed.TotalMilliseconds) ) | Add-Content -LiteralPath $report
            if (-not $exited) { throw "Persistence $phase QEMU exit timeout (15000ms after QMP quit)" }
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode) {
                "${phase}_exit_code=UNAVAILABLE" | Add-Content -LiteralPath $report
                throw "Persistence $phase QEMU exit code unavailable"
            }
            "${phase}_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if ($exitCode -ne 0) { throw "Persistence $phase QEMU exited with code $exitCode" }
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0) { throw "Persistence $phase QEMU stderr is not empty" }
            $evidence=[string](Get-Content -LiteralPath $log -Raw)
            if ($Binary){Assert-ZeroPersistenceLog $evidence $phase $spec -Journal}
            else {Assert-ZeroPersistenceLog $evidence $phase $spec}
            if ($Binary){Assert-ZeroBinaryMutationLog $evidence $phase}else{Assert-ZeroUserMutationLog $evidence $phase}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $expected.result_disk_sha256) { throw "Persistence $phase full disk SHA256 mismatch: $hash" }
            @("${phase}_disk_sha256=$hash","${phase}_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "PERSISTENCE $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch { ('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
    finally {
        if ($null -ne $proc) { if (-not $proc.HasExited) { $proc.Kill(); $proc.WaitForExit() }; $proc.Dispose() }
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture) { $ok=$false;throw "Persistence protected fixture changed: $fixture" }
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)) { $ok=$false;throw 'Persistence EFI changed' }
        } catch { $ok=$false; ('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report; throw }
        finally {
            if ($null -ne $flash) { Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue }
            @(('final_status='+$(if ($ok) {'PASS'} else {'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}

# Independent crash-cut gate on a SECOND private raw disk. No change to
# the original two clean persistence boots or their report.
function Assert-ZeroRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites,[bool]$RepeatCut=$false,[bool]$RejectCorruption=$false) {
    if ($CutWrites -notin @(1,3,5,10) -or $Phase -notin @('cut','recut','recover','reject') -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption) -or ($Phase -eq 'recut' -and -not $RepeatCut) -or ($Phase -eq 'reject' -and -not $RejectCorruption)){throw 'Invalid recovery case'}
    $mask=(1 -shl $CutWrites)-1
    if ($CutWrites -eq 3){$mask=517}
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_') {throw "Recovery $Phase guest failure or wrong path"}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($Phase -eq 'cut') {
        $patterns+=@("ZEROOS_P3_EXT2_CUT_FUA WRITES=$CutWrites MASK=$mask",'ZEROOS_P3_EXT2_CUT_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_CUT_STOP_OK','ZEROOS_P3_EXT2_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_ROLLBACK_') {throw 'Cut ran rollback'}
        $prefix='CUT'
    } elseif ($Phase -eq 'recut') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_CUT_FUA BEFORE=31 AFTER=28 WRITES=2','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_CUT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_' -or $Data -match '(?m)^ZEROOS_P3_QUIESCE_STOP_OK'){throw 'Recut unexpectedly finished recovery'}
        $prefix='ROLLBACK'
    } elseif ($Phase -eq 'reject') {
        $patterns+=@('ZEROOS_P3_EXT2_ROLLBACK_REJECT_OK WRITES=0 FLUSHES=0','ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_REJECT_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_'){throw 'Reject ran cut'}
        $prefix='ROLLBACK'
    } else {
        if ($RepeatCut){$mask=28}
        $patterns+=@("ZEROOS_P3_EXT2_ROLLBACK_OK BEFORE=$mask AFTER=0",'ZEROOS_P3_EXT2_ROLLBACK_DMA: [1-9][0-9]{3,}','ZEROOS_P3_EXT2_ROLLBACK_STOP_OK','ZEROOS_P3_QUIESCE_STOP_OK','ZEROOS_P3_EXT2_ROLLBACK_READY')
        if ($Data -match '(?m)^ZEROOS_P3_EXT2_CUT_') {throw 'Rollback ran cut'}
        $prefix='ROLLBACK'
    }
    $last=-1
    foreach ($pattern in $patterns) {
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Recovery $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    if ([regex]::Matches($Data,('(?m)^ZEROOS_P3_EXT2_'+$prefix+'_')).Count -ne 4){throw "Recovery $Phase unexpected extra evidence"}
}
function Assert-ZeroIntentRecoveryLog([string]$Data,[string]$Phase,[int]$CutWrites=5,[string]$IntentCorruption='') {
    if ($Data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED|ZEROOS_P3_EXT2_LIFE_(BASE_OK|COMMIT_|RESET_)|ZEROOS_P3_EXT2_PERSIST_|ZEROOS_P3_EXT2_(CUT_|ROLLBACK_)'){throw 'Intent recovery guest failure or wrong path'}
    $patterns=@('BOOT_MODE_DIAGNOSTIC','ZEROOS_KERNEL_READY')
    if ($CutWrites -notin @(0,5,11)){throw 'Unsupported intent boundary'}
    $mask=(1 -shl $CutWrites)-1
    $after=if ($CutWrites -eq 11){2047}else{0}
    $restoreWrites=if ($CutWrites -eq 5){7}else{2}
    $markers=if ($Phase -eq 'cut') {@('ZEROOS_P3_EXT2_INTENT_PREPARED BYTES=404',"ZEROOS_P3_EXT2_INTENT_CUT_FUA MASK=$mask WRITES=$($CutWrites+2) FLUSHES=2")} elseif ($Phase -eq 'recover') {@("ZEROOS_P3_EXT2_INTENT_ROLLBACK_OK BEFORE=$mask AFTER=$after WRITES=$restoreWrites FLUSHES=3")} elseif ($Phase -eq 'reject') {@('ZEROOS_P3_EXT2_INTENT_REJECT_OK WRITES=0 FLUSHES=0')} else {throw 'Unsupported intent phase'}
    $patterns+=$markers
    # The header/data rejection paths must stop before any ext2 scan,
    # after exactly 67 GPT reads and one/two journal sector reads.
    $dma=if ($Phase -ne 'reject' -or -not $IntentCorruption){'[1-9][0-9]{3,}'}elseif ($IntentCorruption -eq 'header'){'68'}elseif ($IntentCorruption -eq 'data'){'69'}else{throw 'Unsupported intent corruption evidence'}
    $patterns+=@("ZEROOS_P3_EXT2_INTENT_DMA: $dma",'ZEROOS_P3_EXT2_INTENT_STOP_OK')
    if ($Phase -ne 'cut'){$patterns+='ZEROOS_P3_QUIESCE_STOP_OK'}
    $ready=if ($Phase -eq 'cut') {'CUT'} elseif ($Phase -eq 'reject') {'REJECT'} else {'ROLLBACK'}
    $patterns+="ZEROOS_P3_EXT2_INTENT_$($ready)_READY"
    $last=-1
    foreach ($pattern in $patterns){
        $hits=@([regex]::Matches($Data,('(?m)^'+$pattern+'\r?$')))
        if ($hits.Count -ne 1 -or $hits[0].Index -le $last){throw "Intent $Phase invalid marker: $pattern"}
        $last=$hits[0].Index
    }
    $count=if ($Phase -eq 'cut'){5}else{4}
    if ([regex]::Matches($Data,'(?m)^ZEROOS_P3_EXT2_INTENT_').Count -ne $count){throw 'Extra intent markers'}
}
function Invoke-ZeroRecoveryTest($Pair,$Pin,[string]$EfiHash,[int]$Timeout,[int]$CutWrites=5,[switch]$RepeatCut,[switch]$RejectCorruption,[switch]$BinaryIntent,[ValidateSet('header','data')][string]$IntentCorruption) {
    if ($IntentCorruption -and (-not $BinaryIntent -or -not $RejectCorruption)){throw 'Invalid journal corruption mode'}
    if ($BinaryIntent -and ($CutWrites -notin @(0,5,11) -or $RepeatCut -or ($RejectCorruption -and $CutWrites -ne 5))){throw 'Invalid binary intent case'}
    if (-not $BinaryIntent -and ($CutWrites -notin @(1,3,5,10) -or (($RepeatCut -or $RejectCorruption) -and $CutWrites -ne 5) -or ($RepeatCut -and $RejectCorruption))){throw 'Unsupported recovery cut count'}
    # Keep the five-sector report name for existing consumers.
    $caseName=if ($RejectCorruption) {'recovery-reject'} elseif ($RepeatCut) {'recovery-repeat'} elseif ($CutWrites -eq 5) {'recovery'} else {"recovery-$CutWrites"}
    $expected=Get-Content -LiteralPath 'tests/ext2-persistence-expected.json' -Raw | ConvertFrom-Json
    $spec=Get-Content -LiteralPath 'tests/ext2-lifecycle-expected.json' -Raw | ConvertFrom-Json
    if ($BinaryIntent){
        $caseName=if ($IntentCorruption){"recovery-binary-$IntentCorruption"}elseif ($RejectCorruption){'recovery-binary-reject'}elseif ($CutWrites -eq 0){'recovery-binary-old'}elseif ($CutWrites -eq 11){'recovery-binary-new'}else{'recovery-binary'}
        $expected=Get-Content -LiteralPath 'tests/ext2-binary-persistence-expected.json' -Raw | ConvertFrom-Json
        $spec=Get-Content -LiteralPath 'tests/ext2-binary-lifecycle-expected.json' -Raw | ConvertFrom-Json
    }
    $report="logs/$caseName-result.txt";$flash=$null;$proc=$null;$ok=$false
    $watch=[Diagnostics.Stopwatch]::StartNew()
    @('status=RUNNING','scope=independent_private_raw_nvme_copy',"cut=$($CutWrites)_fua_before_transaction_flush",'termination=host_process_kill', "base_sha256=$($expected.base_disk_sha256)") | Set-Content -LiteralPath $report
    try {
        if ($expected.base_disk_sha256 -ne $Pin.fixtures.'nvme-ext2-test.img' -or $expected.partition_start_lba -ne 143872 -or $expected.disk_size -ne 74727936 -or @($spec.sectors).Count -ne 11 -or $spec.result_sha256 -cne $expected.partition_sha256){throw 'Recovery pin mismatch'}
        $flash=New-ZeroFlash -Pair $Pair
        $private="$($flash.Folder)/nvme-ext2-test.img"
        if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $expected.base_disk_sha256){throw 'Recovery private base mismatch'}
        if ($flash.Nvme -cne "if=none,id=zero_nvme,format=raw,snapshot=on,file=$private"){throw 'Recovery drive configuration mismatch'}
        $drive=$flash.Nvme.Replace('snapshot=on','snapshot=off')
        # Construct independent expected partial image from the existing
        # exact sector oracle, not the guest log or actual modified disk.
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
        if ($BinaryIntent){
            $header='5a4f5342494e4a31940100006c74ebf517a2570e'.PadRight(1024,'0')
            $body=@($spec.sectors | Where-Object {$_.lba -eq 2040})
            if ($body.Count -ne 1 -or $body[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid intent oracle'}
            for ($i=0;$i -lt 1024;$i++){if ($bytes[8128*512+$i] -ne 0){throw 'Intent base journal not empty'}}
            for ($i=0;$i -lt 512;$i++){
                $bytes[8128*512+$i]=[Convert]::ToByte($header.Substring($i*2,2),16)
                $bytes[8129*512+$i]=[Convert]::ToByte($body[0].hex.Substring($i*2,2),16)
            }
        }
        $cutOrder=@(2032,2040,24,32,35,1040,8,1032,2,1024,40)
        $cutLbas=if ($CutWrites -eq 0) {@()} elseif ($CutWrites -eq 3) {@($cutOrder[0],$cutOrder[2],$cutOrder[9])} else {$cutOrder[0..($CutWrites-1)]}
        foreach ($lba in $cutLbas) {
            $row=@($spec.sectors | Where-Object {$_.lba -eq $lba})
            if ($row.Count -ne 1 -or $row[0].hex -cnotmatch '^[0-9a-f]{1024}$'){throw 'Invalid cut sector oracle'}
            $offset=([int]$expected.partition_start_lba+$lba)*512
            for($i=0;$i -lt 512;$i++){$bytes[$offset+$i]=[Convert]::ToByte($row[0].hex.Substring($i*2,2),16)}
        }
        $sha=[Security.Cryptography.SHA256]::Create()
        try {$partialHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
        if ($BinaryIntent -and $CutWrites -eq 5 -and $partialHash -ne 'ffb58cb63bd8f08ea52241ecec936e41f33cfddefb1f71b87caf71d9beda6be4'){throw 'Independent binary intent cut hash mismatch'}
        $recutHash=$null
        if ($RepeatCut) {
            # Independently restore the first two sectors from the untouched fixture.
            $original=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $private).Path)
            foreach ($lba in $cutOrder[0..1]) {
                $offset=([int]$expected.partition_start_lba+$lba)*512
                [Array]::Copy($original,$offset,$bytes,$offset,512)
            }
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$recutHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            $original=$null
            if ($recutHash -eq $partialHash -or $recutHash -eq $expected.base_disk_sha256 -or $recutHash -eq $expected.result_disk_sha256){throw 'Recut oracle equals another state'}
            "expected_recut_sha256=$recutHash" | Add-Content -LiteralPath $report
        }
        $rejectHash=$null
        if ($RejectCorruption) {
            # Last sector of the ext2 volume, outside all eleven allowed LBAs.
            # Only the independently allocated private image is modified by host.
            $badOffset=if ($IntentCorruption -eq 'header'){8128*512}elseif ($IntentCorruption -eq 'data'){8129*512}else{([int]$expected.partition_start_lba+2047)*512}
            $badByte=[byte]($bytes[$badOffset] -bxor 1)
            $bytes[$badOffset]=$badByte
            $sha=[Security.Cryptography.SHA256]::Create()
            try {$rejectHash=[BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','')} finally {$sha.Dispose()}
            if ($rejectHash -eq $partialHash -or $rejectHash -eq $expected.base_disk_sha256 -or $rejectHash -eq $expected.result_disk_sha256){throw 'Reject oracle equals another state'}
            if ($BinaryIntent -and -not $IntentCorruption -and $rejectHash -ne '416b660df1ffada0c292b8049112f1b1fc2d8675beee69bbf05f74f5cc41973f'){throw 'Independent binary intent rejection hash mismatch'}
            "expected_reject_sha256=$rejectHash" | Add-Content -LiteralPath $report
        }
        $bytes=$null
        if ($partialHash -eq $expected.base_disk_sha256 -or $partialHash -eq $expected.result_disk_sha256){throw 'Partial oracle equals endpoint'}
        "expected_partial_sha256=$partialHash" | Add-Content -LiteralPath $report
        $phases=if ($RepeatCut) {@('cut','recut','recover')} elseif ($RejectCorruption) {@('cut','reject')} else {@('cut','recover')}
        foreach ($phase in $phases) {
            if ($phase -eq 'reject') {
                if ($null -ne $proc -or (Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $partialHash){throw 'Reject input not exact interrupted image'}
                $handle=[IO.File]::Open((Resolve-Path -LiteralPath $private).Path,[IO.FileMode]::Open,[IO.FileAccess]::Write,[IO.FileShare]::None)
                try {$handle.Position=$badOffset;$handle.WriteByte($badByte);$handle.Flush($true)} finally {$handle.Dispose()}
                if ((Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash -ne $rejectHash){throw 'Injected corrupt image differs from oracle'}
                if ($IntentCorruption){"host_journal_corruption=$IntentCorruption" | Add-Content -LiteralPath $report}
                else {'host_corruption_lba=2047' | Add-Content -LiteralPath $report}
            }
            if ($phase -ne 'cut') {
                Copy-Item -LiteralPath $Pair.Vars -Destination "$($flash.Folder)/vars.fd" -Force
                (Get-Item -LiteralPath "$($flash.Folder)/vars.fd").IsReadOnly=$false
            }
            $name="$caseName-$phase";$log="logs/$name.serial.log";$err="logs/$name.stderr.log";$out="logs/$name.stdout.log"
            $listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
            $listener.Start()
            try {$port=([Net.IPEndPoint]$listener.LocalEndpoint).Port} finally {$listener.Stop()}
            $argsLine="-machine q35 -accel tcg -m 256M -smp 1 -drive $($flash.Code) -drive $($flash.Vars) -drive $($flash.Esp) -drive $($flash.Fixture) -device ide-hd,drive=zero_fixture,bus=ide.1 -drive $drive -device nvme,drive=zero_nvme,serial=ZEROOSNVME,addr=05.0 -vga std -device virtio-gpu-pci,disable-legacy=on,addr=06.0,id=zero_gpu -net none -serial file:$log -monitor none -qmp tcp:127.0.0.1:$($port),server=on,wait=off -display none -no-reboot -no-shutdown -cpu qemu64,+xsave,+avx,+xgetbv1,enforce=on -fw_cfg name=opt/zeroos/boot-mode,string=diagnostic -debugcon file:logs/$name.xstate.log -global isa-debugcon.iobase=0xe9"
            $proc=Start-Process -FilePath $Pair.Qemu -ArgumentList $argsLine -WorkingDirectory (Get-Location).Path -RedirectStandardError $err -RedirectStandardOutput $out -PassThru
            "$($phase)_pid=$($proc.Id)" | Add-Content -LiteralPath $report
            $processHandle=$proc.Handle
            if ($null -eq $processHandle -or $processHandle -eq [IntPtr]::Zero -or $processHandle -eq [IntPtr](-1)){throw "Recovery $phase process handle unavailable"}
            "$($phase)_process_handle=retained" | Add-Content -LiteralPath $report
            $timer=[Diagnostics.Stopwatch]::StartNew();$ready=$false
            while ($timer.Elapsed.TotalSeconds -lt $Timeout) {
                if ($proc.HasExited){throw "Recovery $phase QEMU exited before boot"}
                $data='';if (Test-Path -LiteralPath $log){try {$data=[string](Get-Content -LiteralPath $log -Raw -ErrorAction Stop)} catch {}}
                if ($data -match 'ZEROOS PANIC|CPU_FATAL|SELF_TEST_FAILED|SMP [^\r\n]*FAILED'){throw "Recovery $phase boot failed"}
                if ($data -match '(?m)^ZEROOS_KERNEL_READY\r?$'){$ready=$true;break}
                Start-Sleep -Milliseconds 50
            }
            if (-not $ready){throw "Recovery $phase boot timeout"}
            if ($BinaryIntent){Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites -BinaryIntent}
            else {Invoke-ZeroInputTest -Port $port -Log $log -PersistencePhase $phase -RecoveryCutWrites $CutWrites}
            if ($phase -in @('cut','recut')) {
                if ($proc.HasExited){throw 'Cut QEMU exited before forced kill'}
                $proc.Kill()
                if ($phase -eq 'cut') {'cut_host_kill=1' | Add-Content -LiteralPath $report}
                else {'recut_host_kill=1' | Add-Content -LiteralPath $report}
            } else {"$($phase)_qmp_quit_ack=1" | Add-Content -LiteralPath $report}
            $exited=$proc.WaitForExit(15000)
            "$($phase)_wait_for_exit=$exited" | Add-Content -LiteralPath $report
            if (-not $exited){throw "Recovery $phase exit timeout"}
            $exitCode=$proc.ExitCode
            if ($null -eq $exitCode){throw "Recovery $phase exit code unavailable"}
            "$($phase)_exit_code=$exitCode" | Add-Content -LiteralPath $report
            if (($phase -in @('cut','recut') -and $exitCode -eq 0) -or ($phase -in @('recover','reject') -and $exitCode -ne 0)){throw "Recovery $phase unexpected exit code $exitCode"}
            $proc.Dispose();$proc=$null
            if ((Get-Item -LiteralPath $err).Length -ne 0){throw "Recovery $phase stderr nonempty"}
            if ($BinaryIntent){Assert-ZeroIntentRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites $IntentCorruption}
            else {Assert-ZeroRecoveryLog ([string](Get-Content -LiteralPath $log -Raw)) $phase $CutWrites ([bool]$RepeatCut) ([bool]$RejectCorruption)}
            $hash=(Get-FileHash -LiteralPath $private -Algorithm SHA256).Hash
            $want=if ($phase -eq 'cut') {$partialHash} elseif ($phase -eq 'recut') {$recutHash} elseif ($phase -eq 'reject') {$rejectHash} elseif ($BinaryIntent -and $CutWrites -eq 11) {$expected.result_disk_sha256} else {$expected.base_disk_sha256}
            if ((Get-Item -LiteralPath $private).Length -ne $expected.disk_size -or $hash -ne $want){throw "Recovery $phase full disk hash mismatch: $hash"}
            @("$($phase)_disk_sha256=$hash","$($phase)_status=PASS") | Add-Content -LiteralPath $report
            Write-Host "RECOVERY $CutWrites $phase PASS disk SHA256 $hash"
        }
        $ok=$true
    } catch {('reason='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
    finally {
        if ($null -ne $proc){if (-not $proc.HasExited){$proc.Kill();$proc.WaitForExit()};$proc.Dispose()}
        try {
            foreach ($fixture in @('read-test.img','nvme-test.img','nvme-ext2-test.img')) {
                if ((Get-FileHash -LiteralPath "fixtures/$fixture" -Algorithm SHA256).Hash -ne $Pin.fixtures.$fixture){$ok=$false;throw "Recovery protected fixture changed: $fixture"}
            }
            if ((Get-FileHash -LiteralPath 'esp/EFI/BOOT/BOOTX64.EFI' -Algorithm SHA256).Hash -ne $EfiHash -or ($null -ne $flash -and (Get-FileHash -LiteralPath "$($flash.Folder)/esp/EFI/BOOT/BOOTX64.EFI" -Algorithm SHA256).Hash -ne $EfiHash)){$ok=$false;throw 'Recovery EFI changed'}
        } catch {$ok=$false;('integrity_error='+$_.Exception.Message) | Add-Content -LiteralPath $report;throw}
        finally {
            if ($null -ne $flash){Remove-Item -LiteralPath $flash.Folder -Recurse -Force -ErrorAction SilentlyContinue}
            @(('final_status='+$(if ($ok){'PASS'}else{'FAIL'})),('elapsed_seconds={0:F2}' -f $watch.Elapsed.TotalSeconds)) | Add-Content -LiteralPath $report
        }
    }
}
