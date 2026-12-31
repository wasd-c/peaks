# Host preparation only. Reads a known synthetic bundle and writes a new
# ignored target directory. Does not launch Windows Sandbox or PeaksBridge.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..\..\..')).Path
$target = Join-Path $root 'native\rune\target'
$stage = Join-Path $target 'preview-packaged-bridge-lab\qa-fcbaeeb0b41e4723b86dc24f4984da86'
$backend = (Resolve-Path -LiteralPath (Join-Path $stage 'resources\backend')).Path
$proof = Join-Path $stage 'verification.json'
if ((Get-FileHash -LiteralPath $proof).Hash -cne 'F10C2F42EBB2A11BF07E09B6756BAE28474CFF499A5536278BDB7C8E8C248C49') { throw 'B7 attestation changed' }
$bundle = (Get-Content -Raw -LiteralPath $proof | ConvertFrom-Json).packaged_files
$entries = @($bundle.PSObject.Properties | Sort-Object Name -CaseSensitive)
$all = @(Get-ChildItem -LiteralPath $backend -Recurse -Force)
if ($entries.Count -ne 405 -or @($all | Where-Object { -not $_.PSIsContainer }).Count -ne 405 -or @($all | Where-Object { $_.Attributes -band [IO.FileAttributes]::ReparsePoint }).Count -ne 0) { throw 'Wrong B7 package tree' }
foreach ($file in $entries) {
    if ($file.Name -cnotmatch '^backend/(?:[A-Za-z0-9._+ -]+/)*[A-Za-z0-9._+ -]+$' -or @($file.Name.Split('/') | Where-Object { $_ -in @('.', '..') -or $_.EndsWith('.') -or $_.EndsWith(' ') }).Count -ne 0) { throw 'Unsafe manifest path' }
    $rel = $file.Name.Substring('backend/'.Length)
    if ((Get-FileHash -LiteralPath (Join-Path $backend $rel)).Hash -ine $file.Value) { throw 'B7 package changed' }
}
$lines = @($entries | ForEach-Object { $_.Value.ToUpperInvariant() + ' ' + $_.Name })
$data = ([string]::Join([char]10,$lines)) + [char]10
$sha = [Security.Cryptography.SHA256]::Create()
try { $digest = [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($data))).Replace('-','') }
finally { $sha.Dispose() }
if ($digest -cne 'D5E41EF85DE726139B7AB47DBA49E6E5DD4A175551062073C507B0E5151FD2DD') { throw 'Unexpected guest manifest' }
$run = Join-Path $target ('b7-sandbox-vault-' + [Guid]::NewGuid().ToString('N'))
$guestProof = Join-Path $run 'readonly-proof'
$null = New-Item -ItemType Directory -Path $guestProof
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'Invoke-B7VaultGuest.ps1') -Destination $guestProof
[IO.File]::WriteAllText((Join-Path $guestProof 'backend-sha256.txt'), $data, [Text.UTF8Encoding]::new($false))
[xml]$config = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'b7-vault.wsb.template')
$maps = @($config.Configuration.MappedFolders.MappedFolder)
if ($maps.Count -ne 2 -or $maps[0].ReadOnly -cne 'true' -or $maps[1].ReadOnly -cne 'true' -or $config.Configuration.Networking -cne 'Disable' -or $config.Configuration.ProtectedClient -cne 'Enable' -or $config.Configuration.ClipboardRedirection -cne 'Disable') { throw 'Unsafe Sandbox template' }
$maps[0].HostFolder = $backend
$maps[1].HostFolder = $guestProof
$out = Join-Path $run 'B7-SyntheticVault.wsb'
$config.Save($out)
Write-Output $out
