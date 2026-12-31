# Windows x64, Rust MSVC and the Rune Python environment. No publication.
param([switch]$OriginalArt, [switch]$CompressOnDisk, [switch]$Signed, [switch]$Distribution)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Push-Location -LiteralPath $root
$oldTarget = $env:CARGO_TARGET_DIR
$oldHome = $env:CARGO_HOME
$oldBridge = $env:PEAKS_BRIDGE_TARGET
$oldProfile = $env:PEAKS_DAILY_PROFILE
$oldArtPython = $env:PEAKS_ART_PYTHON
$oldSigned = $env:PEAKS_RUNE_SIGNED
try {
    $out = Join-Path $root ('release\rune-local-' + (Get-Date -Format 'yyyyMMdd-HHmmss'))
    if (Test-Path -LiteralPath $out) { throw 'Output already exists' }
    if ($Signed -and (!$env:PEAKS_SIGN_CERT_BASE64 -or !$env:PEAKS_SIGN_CERT_PASSWORD)) {
        throw 'A signed build requires the Windows release signing configuration.'
    }
    $env:PEAKS_ART_PYTHON = (Resolve-Path -LiteralPath '.\.venv\Scripts\python.exe').Path
    $env:PEAKS_RUNE_SIGNED = if ($Signed) { '1' } else { '0' }
    $env:CARGO_TARGET_DIR = Join-Path $root 'native\rune\webdriver\target'
    cargo build --manifest-path native/rune/webdriver/Cargo.toml --release --locked
    if ($LASTEXITCODE) { throw 'Browser helper build failed' }
    $env:CARGO_TARGET_DIR = Join-Path $root 'native\rune\target\win-preview-a931'
    $cache = Join-Path $env:CARGO_TARGET_DIR 'cargo-home'
    if (Test-Path -LiteralPath (Join-Path $cache 'git\checkouts')) {
        $env:CARGO_HOME = $cache
    }
    $env:PEAKS_DAILY_PROFILE = 'daily-size'
    $features = if ($OriginalArt) { 'daily' } else { 'daily,compact-art' }
    cargo build --locked --manifest-path native/rune/Cargo.toml --target x86_64-pc-windows-msvc --no-default-features --features $features --bin peaks-rune-daily --profile $env:PEAKS_DAILY_PROFILE
    if ($LASTEXITCODE) { throw 'Rune UI build failed' }
    $env:PEAKS_BRIDGE_TARGET = 'rune-daily'
    if ($Signed) {
        # Sign copies first, then embed the hashes of the signed binaries.
        # Do not change the cached Cargo executables or re-sign the bundle.
        $staged = Join-Path $root 'build\daily\PeaksBridge\signed-rune'
        [void](New-Item -ItemType Directory -Force -Path $staged)
        Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "x86_64-pc-windows-msvc\$env:PEAKS_DAILY_PROFILE\peaks-rune-daily.exe") -Destination $staged
        Copy-Item -LiteralPath 'native\rune\webdriver\target\release\peaks-webdriver.exe' -Destination $staged
        foreach ($name in 'peaks-rune-daily.exe', 'peaks-webdriver.exe') {
            & (Join-Path $root 'packaging\sign.ps1') (Join-Path $staged $name)
        }
    }
    & .\.venv\Scripts\python.exe -m PyInstaller --distpath $out --workpath build/daily --log-level WARN packaging/PeaksBridge.spec
    if ($LASTEXITCODE) { throw 'Packaging failed' }
    $folder = Join-Path $out 'Peaks Rune'
    $exe = Join-Path $folder 'Peaks Rune.exe'
    if ($Signed) { & (Join-Path $root 'packaging\sign.ps1') $exe }
    $version = (Get-Content -LiteralPath 'packaging\rune.version' -Raw).Trim()
    if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version) {
        throw 'Launcher and release versions disagree'
    }
    $files = Get-ChildItem -LiteralPath $folder -Recurse -File
    if ($files.Name -like '_avif*.pyd') { throw 'Unexpected AVIF decoder in Rune QR runtime' }
    Write-Output ('Rune package size {0:N2} MiB' -f (($files | Measure-Object Length -Sum).Sum / 1MB))
    if ($CompressOnDisk) {
        # Windows transparently decompresses these files when read. Limit
        # compression to this new build and run the smoke test afterwards.
        Push-Location -LiteralPath $folder
        try {
            & "$env:SystemRoot\System32\compact.exe" /C /S /A /EXE:LZX /Q '*' | Select-Object -Last 3
            if ($LASTEXITCODE) { throw 'Windows compression failed' }
        } finally {
            Pop-Location
        }
    }
    $process = Start-Process -FilePath $exe -ArgumentList '--smoke' -WindowStyle Hidden -PassThru
    if (-not $process.WaitForExit(60000)) { throw 'Rune smoke timed out' }
    if ($process.ExitCode -ne 0) { throw 'Rune smoke failed. Check smoke-error.log in the build folder.' }
    Write-Output "Verified $exe"
    if ($Distribution) {
        $options = @()
        if ($Signed) { $options += '--signed' }
        & .\.venv\Scripts\python.exe -m scripts.package_rune_windows $folder @options
        if ($LASTEXITCODE) { throw 'Rune setup or portable package validation failed' }
    }
} finally {
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:CARGO_HOME = $oldHome
    $env:PEAKS_BRIDGE_TARGET = $oldBridge
    $env:PEAKS_DAILY_PROFILE = $oldProfile
    $env:PEAKS_ART_PYTHON = $oldArtPython
    $env:PEAKS_RUNE_SIGNED = $oldSigned
    Pop-Location
}
