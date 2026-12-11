# Actual Windows PowerShell preflight: same route planner used by every VM.
# No QEMU, disk images, or fabricated runtime results.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/../desktop-persistence.ps1"
$originalHome=Get-Variable -Name HOME -ValueOnly
$pin=Get-Content -LiteralPath 'tests/p03-baseline.json' -Raw | ConvertFrom-Json
# mode | report | pin file | selector | phases | boot mode
$routes=@(
    'none|desktop-document|document|root|write,read|two_separate_qemu_processes',
    'old|desktop-document-cut-old|document|old|cut,reject,recover|two_separate_qemu_processes',
    'new|desktop-document-cut-new|document|new|cut,recover|two_separate_qemu_processes',
    'files|desktop-files|files|root|write,read|two_separate_qemu_processes',
    'files-old|desktop-files-cut-old|files|old|cut,reject,recover|two_separate_qemu_processes',
    'files-new|desktop-files-cut-new|files|new|cut,recover|two_separate_qemu_processes',
    'home|desktop-home|home|home|write,read|two_separate_qemu_processes',
    'home-doc|desktop-home-doc|home|home-doc|read|single_qemu_seeded_recovery',
    'home-files|desktop-home-files|home|home-files|read|single_qemu_seeded_recovery',
    'home-reject|desktop-home-reject|home|home-reject|read|single_qemu_seeded_recovery'
)
foreach($row in $routes){
    $mode,$name,$family,$selector,$phaseList,$boot=$row.Split('|')
    $expected=Get-Content -LiteralPath "tests/desktop-$family-expected.json" -Raw | ConvertFrom-Json
    $endpoint=if ($family -eq 'home'){$expected.cases.$selector}elseif ($selector -eq 'root'){$expected}else{$expected.cuts.$selector}
    $plan=Get-ZeroDesktopPersistencePlan -Cut $mode
    $expectedFilesCut=$mode -in @('files-old','files-new')
    $expectedCutName=if ($expectedFilesCut){$selector}else{$mode}
    if ($plan.CaseName -cne $name -or ($plan.Phases -join ',') -cne $phaseList -or $plan.BootMode -cne $boot -or
        $plan.IsHome -ne ($family -eq 'home') -or $plan.FilesCut -ne $expectedFilesCut -or $plan.CutName -cne $expectedCutName -or
        $plan.Expected.base -cne $pin.fixtures.'nvme-ext2-test.img' -or $plan.Expected.bytes -ne 74727936 -or
        $plan.CasePin.initial -cne $endpoint.initial -or $plan.CasePin.final -cne $endpoint.final -or
        $plan.CasePin.partial -cne $endpoint.partial -or $plan.CasePin.reject -cne $endpoint.reject){throw "Desktop persistence plan mismatch: $mode"}
    Write-Output "PASS desktop persistence plan: $mode"
}
$invalidRejected=$false
try { $null=Get-ZeroDesktopPersistencePlan -Cut 'unknown-mode' } catch [System.Management.Automation.ParameterBindingException] { $invalidRejected=$true }
if (-not $invalidRejected -or (Get-Variable -Name HOME -ValueOnly) -cne $originalHome){throw 'Desktop persistence invalid mode or automatic HOME mutation'}
Write-Output 'PASS: 10 desktop persistence plans, invalid mode rejected, HOME unchanged (host preflight only)'
