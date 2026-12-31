# Produce the same per-user NSIS identity and updater metadata as Peaks 0.7.x.
param([string]$Package, [string]$BuilderRoot, [switch]$Signed)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Push-Location -LiteralPath $root
try {
    if (!$BuilderRoot) { $BuilderRoot = $root }
    $builder = (Resolve-Path -LiteralPath (Join-Path $BuilderRoot 'node_modules\electron-builder\out\cli\cli.js')).Path
    $packageInfo = Get-Content package.json -Raw | ConvertFrom-Json
    $version = $packageInfo.version
    if (!$Package) {
        & .\scripts\build_rune_daily.ps1 -Signed:$Signed
        $Package = Join-Path (Get-ChildItem release -Directory -Filter 'rune-local-*' | Sort-Object Name -Descending | Select-Object -First 1).FullName 'Peaks Rune'
    }
    $Package = (Resolve-Path -LiteralPath $Package).Path
    & .\.venv\Scripts\python.exe -c 'from scripts.package_rune_windows import inventory; from pathlib import Path; import sys; print(len(inventory(Path(sys.argv[1]))), "files verified")' $Package
    if ($LASTEXITCODE) { throw 'Unexpected files in the native build' }
    $out = Join-Path $root ("release\peaks-$version-" + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    $app = Join-Path $out 'win-unpacked'
    [void](New-Item -ItemType Directory -Path $out)
    Copy-Item -LiteralPath $Package -Destination $app -Recurse
    Rename-Item -LiteralPath (Join-Path $app 'Peaks Rune.exe') -NewName 'Peaks.exe'
    $exe = Join-Path $app 'Peaks.exe'
    if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version) { throw 'Unexpected launcher version' }
    $test = Start-Process -FilePath $exe -ArgumentList '--smoke' -WindowStyle Hidden -PassThru
    if (!($test.WaitForExit(90000)) -or $test.ExitCode -ne 0) { throw 'Packaged launcher smoke failed' }
    $electron = (Get-Content -LiteralPath (Join-Path $BuilderRoot 'node_modules\electron\package.json') -Raw | ConvertFrom-Json).version
    node $builder --win nsis --x64 --prepackaged $app --publish never "-c.nsis.packElevateHelper=false" "-c.directories.output=$out" "-c.electronVersion=$electron"
    if ($LASTEXITCODE) { throw 'NSIS generation failed' }
    if ($Signed -and (Get-AuthenticodeSignature -FilePath (Join-Path $out "Peaks-Setup-$version-x64.exe")).Status -ne 'Valid') {
        throw 'Configure electron-builder signing for the installer too'
    }
    & .\.venv\Scripts\python.exe scripts/verify_update_artifacts.py $out
    if ($LASTEXITCODE) { throw 'Update verification failed' }
    $publish = Join-Path $out 'github'
    [void](New-Item -ItemType Directory -Path $publish)
    foreach ($name in "Peaks-Setup-$version-x64.exe", "Peaks-Setup-$version-x64.exe.blockmap", 'latest.yml', 'installed-files-sha256.json', 'SHA256SUMS.txt') {
        Copy-Item -LiteralPath (Join-Path $out $name) -Destination $publish
    }
    if ($env:GITHUB_ENV) { Add-Content -LiteralPath $env:GITHUB_ENV -Value "PEAKS_WINDOWS_ASSETS=$publish" -Encoding utf8 }
    Write-Output "Verified assets for v$version in $publish"
} finally { Pop-Location }
