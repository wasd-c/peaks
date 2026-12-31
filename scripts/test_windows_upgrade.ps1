# Destructive installation test for a fresh GitHub-hosted Windows VM only.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:PEAKS_TEST_RUNNER -ne 'github-hosted' -or !$IsWindows) {
    throw 'Only run on a disposable GitHub-hosted Windows runner'
}
$app = Join-Path $env:LOCALAPPDATA 'Programs\peaks-desktop'
$data = Join-Path $env:LOCALAPPDATA 'Peaks'
if ((Test-Path -LiteralPath $app) -or (Test-Path -LiteralPath $data)) { throw 'Expected a clean runner' }
$exe = Join-Path $app 'Peaks.exe'
$legacy = Join-Path $env:RUNNER_TEMP 'Peaks-Setup-0.7.6-x64.exe'
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$candidate = Join-Path $env:RUNNER_TEMP "Peaks-Setup-$version-x64.exe"
$manifest = Get-Content (Join-Path $env:RUNNER_TEMP 'installed-files-sha256.json') -Raw | ConvertFrom-Json
if ((Get-FileHash -LiteralPath $legacy).Hash -ne '76efd0c77e733458734eb264742d93096bb9b769c3eaa2b502d621244a5087e7') {
    throw 'Unexpected Electron installer'
}
if ((Get-FileHash -LiteralPath $candidate).Hash -ne $env:EXPECTED_SHA256 -or $manifest.version -ne $version) {
    throw 'Unexpected release candidate'
}

function Invoke-PeaksTestProcess([string]$File, [string[]]$Arguments) {
    $process = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru -WindowStyle Hidden
    if (!$process.WaitForExit(120000) -or $process.ExitCode -ne 0) { throw "Failed to run $File" }
}

Invoke-PeaksTestProcess $legacy @('/S')
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -notmatch '^0\.7\.6(\.0)?$') {
    throw 'Electron was not installed at the expected location'
}
# Let the actual old backend create and lock a synthetic per-user profile.
$bridge = Join-Path $app 'resources\backend\PeaksBridge.exe'
$requests = @(
    '{"id":1,"command":"pin","payload":{"pin":"4612"}}'
    '{"id":2,"command":"pin","payload":{"pin":"4612"}}'
    '{"id":3,"command":"lock","payload":{}}'
)
$responses = @($requests | & $bridge | ForEach-Object { $_ | ConvertFrom-Json })
if ($LASTEXITCODE -or $responses.Count -ne 3 -or $responses[1].result.locked -ne $false -or
    $responses[2].result.locked -ne $true) { throw 'Failed to prepare the Electron test profile' }
$vault = Join-Path $data 'Peaks\vault.json'
$database = Join-Path $data 'Peaks\peaks.sqlite3'
$oldVault = (Get-FileHash -LiteralPath $vault).Hash
$oldDatabase = (Get-FileHash -LiteralPath $database).Hash
Write-Host 'Peaks 0.7.6 installed and synthetic profile locked'

Invoke-PeaksTestProcess $candidate @('--updated', '/S', '--force-run')
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne $version -or (Test-Path -LiteralPath $bridge)) {
    throw 'The old installation was not replaced'
}
foreach ($file in 'Peaks.exe', '_internal/peaks-rune-daily.exe', '_internal/peaks-webdriver.exe', '_internal/packaging/rune.version') {
    if ((Get-FileHash -LiteralPath (Join-Path $app $file)).Hash -ne $manifest.files.$file) {
        throw "Installed file does not match the manifest for $file"
    }
}
Write-Host 'Verified the in-place replacement and installed files'
$deadline = [DateTime]::UtcNow.AddSeconds(60)
do {
    Start-Sleep -Seconds 1
    $ui = Get-Process -Name peaks-rune-daily -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq (Join-Path $app '_internal\peaks-rune-daily.exe') -and $_.MainWindowHandle -ne 0 }
} until ($ui -or [DateTime]::UtcNow -gt $deadline)
if (!$ui) { throw 'No Rune window appeared after the silent update' }
if ((Get-FileHash -LiteralPath (Join-Path $data 'Rune\vault.json')).Hash -ne $oldVault -or
    !(Test-Path -LiteralPath (Join-Path $data 'Rune\peaks.sqlite3')) -or
    (Get-FileHash -LiteralPath $vault).Hash -ne $oldVault -or
    (Get-FileHash -LiteralPath $database).Hash -ne $oldDatabase) { throw 'Profile migration failed' }
Write-Host 'Rune relaunched with a copied vault and preserved the original profile'
$shell = New-Object -ComObject WScript.Shell
foreach ($special in 'DesktopDirectory', 'Programs') {
    $link = Join-Path ([Environment]::GetFolderPath($special)) 'Peaks.lnk'
    if (!(Test-Path -LiteralPath $link) -or $shell.CreateShortcut($link).TargetPath -ne $exe) {
        throw "Broken shortcut in $special"
    }
}
Invoke-PeaksTestProcess $exe @('--smoke')
Write-Host "Peaks $version passed shortcut and installed startup checks"
