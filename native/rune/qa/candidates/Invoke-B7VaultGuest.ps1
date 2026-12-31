# Windows Sandbox guest only. Opens synthetic non-demo vault under fresh SID.
# No host profile, install, UI automation, or response/raw PIN logging.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$step = 'GUEST_GUARD'
$bridge = $null
$good = $null
$wrong = $null
$passed = $false
$manifestSha = 'D5E41EF85DE726139B7AB47DBA49E6E5DD4A175551062073C507B0E5151FD2DD'
$exeSha = '7293BFACCB82EC2EB64066DE66863FAFB7022A0AB0C1F18FBE1222BE6F0A02C4'
$root = 'C:\Lab\Backend'
$exe = Join-Path $root 'PeaksBridge.exe'
$manifest = 'C:\Lab\Proof\backend-sha256.txt'

function Assert-True([bool]$condition) {
    if (-not $condition) { throw 'Synthetic vault check failed' }
}
function Require-Hash([string]$path, [string]$expected) {
    Assert-True ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ieq $expected)
}
function New-GuestPin {
    [byte[]]$pin = [byte[]]::new(4)
    [byte[]]$b = [byte[]]::new(1)
    $rng = [Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        for ($i = 0; $i -lt 4; $i++) {
            do { $rng.GetBytes($b) } while ($b[0] -ge 250)
            $pin[$i] = 48 + ($b[0] % 10)
        }
    } finally { [Array]::Clear($b, 0, $b.Length); $rng.Dispose() }
    return ,$pin
}
function Launch-B7 {
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = $exe
    $psi.WorkingDirectory = $root
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardInput = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.EnvironmentVariables.Clear()
    # Read inherited values only after guest guard; add no PEAKS/PYTHON,
    # keyring override, RGAPI, proxy or platformdirs override.
    foreach ($name in @('SystemRoot','windir','ComSpec','SystemDrive','USERNAME','USERPROFILE','LOCALAPPDATA','APPDATA','TEMP','TMP','HOMEDRIVE','HOMEPATH','ProgramData')) {
        $value = [Environment]::GetEnvironmentVariable($name)
        if (-not [string]::IsNullOrWhiteSpace($value)) { $psi.EnvironmentVariables[$name] = $value }
    }
    $psi.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    $process = [Diagnostics.Process]::Start($psi)
    try {
        # Drain to null, not a logfile. StandardError remains redirected.
        $drain = $process.StandardError.BaseStream.CopyToAsync([System.IO.Stream]::Null)
        return @{
            Process = $process
            Stderr = $drain
            NextId = 0
        }
    } catch {
        if (-not $process.HasExited) { $process.Kill() }
        $process.Dispose()
        throw 'Bridge startup failed'
    }
}
function Close-B7($child) {
    $p = $child.Process
    try {
        $p.StandardInput.Close()
        Assert-True ($p.WaitForExit(8000))
        Assert-True ($p.ExitCode -eq 0)
        $tail = $p.StandardOutput.ReadLine()
        Assert-True ($null -eq $tail)
    } finally {
        if (-not $p.HasExited) { $p.Kill(); $null = $p.WaitForExit(3000) }
        $p.Dispose()
    }
}
function Request($child, [ValidateSet('state','pin','lock')][string]$command, [byte[]]$pin = $null) {
    $child.NextId += 1
    $id = $child.NextId
    $prefix = [Text.Encoding]::ASCII.GetBytes(('{{"id":{0},"command":"{1}","payload":' -f $id, $command))
    $suffix = if ($command -eq 'pin') { [Text.Encoding]::ASCII.GetBytes('"}}' + [char]10) } else { [Text.Encoding]::ASCII.GetBytes('{}}' + [char]10) }
    $w = $child.Process.StandardInput.BaseStream
    if ($command -eq 'pin') {
        Assert-True ($null -ne $pin -and $pin.Length -eq 4 -and @($pin | Where-Object { $_ -lt 48 -or $_ -gt 57 }).Count -eq 0)
    } else { Assert-True ($null -eq $pin) }
    $w.Write($prefix, 0, $prefix.Length)
    if ($command -eq 'pin') {
        $key = [Text.Encoding]::ASCII.GetBytes('{"pin":"')
        $w.Write($key, 0, $key.Length)
        $w.Write($pin, 0, $pin.Length)
    }
    $w.Write($suffix, 0, $suffix.Length)
    $w.Flush()
    $pending = $child.Process.StandardOutput.ReadLineAsync()
    Assert-True ($pending.Wait(15000))
    $line = $pending.Result
    Assert-True ($null -ne $line -and $line.Length -le 16384)
    $row = $line | ConvertFrom-Json
    Assert-True ($null -ne $row -and $row.PSObject.Properties['id'] -and $row.id -is [int] -and $row.id -eq $id)
    return $row
}
function Assert-State($row, [bool]$locked, [string]$mode, [bool]$hasPass) {
    Assert-True ($null -eq $row.PSObject.Properties['error'] -and $null -ne $row.PSObject.Properties['result'])
    $s = $row.result
    Assert-True ($s.locked -is [bool] -and $s.locked -eq $locked -and $s.pinMode -ceq $mode -and $s.hasPasscode -is [bool] -and $s.hasPasscode -eq $hasPass)
    Assert-True ($s.accounts -is [array] -and $s.accounts.Count -eq 0 -and $s.followed -is [array] -and $s.followed.Count -eq 0 -and $s.searchHistory -is [array] -and $s.searchHistory.Count -eq 0)
    Assert-True ($null -ne $s.PSObject.Properties['activeAccountId'] -and $null -eq $s.activeAccountId -and @($s.currentMatch.PSObject.Properties).Count -eq 0)
    Assert-True ($s.gameDetected -is [bool] -and -not $s.gameDetected -and $s.riotClient.detected -is [bool] -and -not $s.riotClient.detected)
    Assert-True ($s.settings.riotApiConfigured -is [bool] -and -not $s.settings.riotApiConfigured)
}
function Assert-Wrong($row) {
    Assert-True ($null -eq $row.PSObject.Properties['result'] -and $row.errorType -ceq 'ValueError' -and $row.error -is [string])
}
function Vault-Header([string]$vault) {
    # Only the freshly created synthetic guest vault is read; never print it.
    $f = Get-Item -LiteralPath $vault
    Assert-True ($f.Length -ge 64 -and $f.Length -le 8192 -and -not ($f.Attributes -band [IO.FileAttributes]::ReparsePoint))
    $header = Get-Content -Raw -LiteralPath $vault | ConvertFrom-Json
    Assert-True ($header.version -eq 1 -and $header.salt -is [string] -and $header.nonce -is [string] -and $header.ciphertext -is [string])
    return $header
}
function Cipher-IsSame($before, $after) {
    Assert-True ($before.salt -ceq $after.salt -and $before.nonce -ceq $after.nonce -and $before.ciphertext -ceq $after.ciphertext)
}
try {
    # A config file alone does not attest effective policy. Multiple
    # positive guest-only conditions before any profile lookup/spawn.
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    Assert-True ($identity.Name -ieq "$env:COMPUTERNAME\WDAGUtilityAccount" -and $env:USERNAME -ieq 'WDAGUtilityAccount')
    Assert-True ($env:USERPROFILE -ieq "$env:SystemDrive\Users\WDAGUtilityAccount" -and $env:USERDOMAIN -ieq $env:COMPUTERNAME)
    $vm = Get-CimInstance -ClassName Win32_ComputerSystem -OperationTimeoutSec 5
    Assert-True ($vm.Manufacturer -ieq 'Microsoft Corporation' -and $vm.Model -match 'Virtual Machine')
    Assert-True ($PSScriptRoot -ieq 'C:\Lab\Proof')
    $step = 'OFFLINE'
    $routes = @(Get-NetRoute -ErrorAction Stop | Where-Object { $_.DestinationPrefix -in @('0.0.0.0/0','::/0') })
    Assert-True ($routes.Count -eq 0)
    Assert-True (@(Get-NetAdapter -ErrorAction Stop | Where-Object Status -eq 'Up').Count -eq 0)
    Assert-True (@(Get-Process -Name 'RiotClient*','LeagueClient*','VALORANT*','Peaks*','msedge','chrome' -ErrorAction SilentlyContinue).Count -eq 0)

    $step = 'PACKAGE_PIN'
    Require-Hash $manifest $manifestSha
    Require-Hash $exe $exeSha
    $entries = @(Get-Content -LiteralPath $manifest)
    Assert-True ($entries.Count -eq 405)
    $all = @(Get-ChildItem -Recurse -Force -LiteralPath $root)
    Assert-True (@($all | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count -eq 0)
    Assert-True (@($all | Where-Object { -not $_.PSIsContainer }).Count -eq $entries.Count)
    foreach ($entry in $entries) {
        Assert-True ($entry -cmatch '^([0-9A-F]{64}) (backend/(?:[A-Za-z0-9._+ -]+/)*[A-Za-z0-9._+ -]+)$')
        $hash = $Matches[1]
        $name = $Matches[2]
        $parts = @($name.Split('/'))
        Assert-True (@($parts | Where-Object { $_ -in @('.', '..') -or $_.EndsWith('.') -or $_.EndsWith(' ') }).Count -eq 0)
        $rel = $name.Substring('backend/'.Length)
        Require-Hash (Join-Path $root $rel) $hash
    }

    $step = 'CLEAN_GUEST_PROFILE'
    $local = [Environment]::GetFolderPath('LocalApplicationData')
    Assert-True ($local -ieq "$env:USERPROFILE\AppData\Local" -and $env:LOCALAPPDATA -ieq $local)
    Assert-True ($env:APPDATA -ieq "$env:USERPROFILE\AppData\Roaming")
    Assert-True ($env:TEMP -ieq "$local\Temp" -and $env:TMP -ieq "$local\Temp")
    $guestProfile = Join-Path $local 'Peaks\Peaks'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $local 'Peaks')))
    $vault = Join-Path $guestProfile 'vault.json'
    $good = New-GuestPin
    $wrong = $good.Clone()
    $wrong[3] = 48 + (($wrong[3] - 48 + 1) % 10)

    $step = 'FRESH_START'
    $bridge = Launch-B7
    Assert-State (Request $bridge state) $true create $false
    Assert-True ((Test-Path -LiteralPath (Join-Path $guestProfile 'peaks.sqlite3') -PathType Leaf) -and -not (Test-Path -LiteralPath $vault))

    $step = 'CONFIRM_MISMATCH'
    Assert-State (Request $bridge pin $good) $true confirm $true
    Assert-Wrong (Request $bridge pin $wrong)
    Assert-State (Request $bridge state) $true create $false
    Assert-True (-not (Test-Path -LiteralPath $vault))

    $step = 'CREATE_LOCK'
    Assert-State (Request $bridge pin $good) $true confirm $true
    Assert-State (Request $bridge pin $good) $false unlock $true
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $guestProfile '.vault-pepper')))
    $before = Vault-Header $vault
    Assert-True ($before.failed_attempts -eq 0)
    Assert-State (Request $bridge lock) $true unlock $true
    Close-B7 $bridge
    $bridge = $null

    $step = 'COLD_WRONG_PIN'
    $bridge = Launch-B7
    Assert-State (Request $bridge state) $true unlock $true
    Assert-Wrong (Request $bridge pin $wrong)
    Assert-State (Request $bridge state) $true unlock $true
    $failed = Vault-Header $vault
    Assert-True ($failed.failed_attempts -eq 1 -and $failed.next_attempt_at -gt 0)
    Cipher-IsSame $before $failed

    $step = 'BACKOFF_RECOVER_RELOCK'
    Start-Sleep -Seconds 2 # default first backoff is one second (do not retry blindly)
    Assert-State (Request $bridge pin $good) $false unlock $true
    $recovered = Vault-Header $vault
    Assert-True ($recovered.failed_attempts -eq 0 -and $recovered.next_attempt_at -eq 0)
    Cipher-IsSame $before $recovered
    Assert-State (Request $bridge lock) $true unlock $true
    Close-B7 $bridge
    $bridge = $null
    Assert-True (@(Get-Process -Name 'RiotClient*','LeagueClient*','VALORANT*','Peaks*','msedge','chrome' -ErrorAction SilentlyContinue).Count -eq 0)
    $passed = $true
} catch {
    # Intentionally do not stringify $_, child raw output, paths/sids or PIN.
} finally {
    if ($bridge -and $bridge.Process) {
        try {
            if (-not $bridge.Process.HasExited) { $bridge.Process.Kill(); $null = $bridge.Process.WaitForExit(3000) }
            $bridge.Process.Dispose()
        } catch { }
    }
    if ($good) { [Array]::Clear($good, 0, $good.Length) }
    if ($wrong) { [Array]::Clear($wrong, 0, $wrong.Length) }
}
if ($passed) {
    Write-Output 'B7_SANDBOX_VAULT PASS fresh mismatch create lock cold-restart wrong backoff correct relock'
    $global:LASTEXITCODE = 0
} else {
    Write-Output ('B7_SANDBOX_VAULT STOP ' + $step)
    $global:LASTEXITCODE = 1
}
