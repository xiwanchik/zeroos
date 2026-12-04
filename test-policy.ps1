# SMART reduces the matrix only for a known source baseline plus explicitly allowed graphics changes.
# Missing or unreadable baseline, new files, changed kernel/ABI/storage/build config: FULL.
function Resolve-ZeroTestMode([string]$Requested) {
    if ($Requested -ne 'SMART') { return $Requested }
    try {
        $manifest = Get-Content -LiteralPath 'tests/smart-baseline.json' -Raw | ConvertFrom-Json
        $versionLine = Select-String -LiteralPath 'Cargo.toml' -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+)"$' | Select-Object -First 1
        if (-not $versionLine) { throw 'Cannot identify version' }
        $version = $versionLine.Matches[0].Groups[1].Value
        $allowed = @('src/graphics.rs','src/desktop.rs','src/windows.rs','src/screen.rs')
        $paths = @('Cargo.toml','Cargo.lock','build.ps1','build.sh','firmware.ps1','run.ps1','run.sh')
        $root = (Get-Location).Path.TrimEnd([char[]]@('\','/')) + [IO.Path]::DirectorySeparatorChar
        foreach ($dir in @('src','apps','fixtures','.cargo')) {
            $paths += @(Get-ChildItem -LiteralPath $dir -File -Recurse -Force | ForEach-Object { $_.FullName.Substring($root.Length).Replace('\','/') })
        }
        $paths = @($paths | Where-Object { $_ -ne 'apps/native.elf' -and $allowed -cnotcontains $_ } | Sort-Object)
        $expected = @($manifest.PSObject.Properties.Name | Sort-Object)
        if (($paths -join '|') -cne ($expected -join '|')) { throw 'Core file inventory changed' }
        $sha = [Security.Cryptography.SHA256]::Create()
        try {
            foreach ($path in $paths) {
                if ($path -match '\.(rs|toml|lock)$') {
                    $bytes = [Text.Encoding]::UTF8.GetBytes([IO.File]::ReadAllText((Join-Path $root $path)).Replace($version,'@ZEROOS_VERSION@'))
                    $actual = ([BitConverter]::ToString($sha.ComputeHash($bytes))).Replace('-','')
                } else { $actual = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash }
                if ($actual -ne $manifest.PSObject.Properties[$path].Value) { throw "Core file changed: $path" }
            }
        } finally { $sha.Dispose() }
        Write-Host 'SMART: core baseline matches; full regression on representative 2-vCPU VM.'
        return 'SMART'
    } catch {
        Write-Host ('SMART escalated to FULL: ' + $_.Exception.Message)
        return 'FULL'
    }
}
