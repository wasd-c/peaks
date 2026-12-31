[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateRange(1,2147483647)][int]$RootProcessId,
    [Parameter(Mandatory)][string]$ExpectedBinary,
    [Parameter(Mandatory)][ValidateSet('cold','warm','idle-window','idle-tray','search','lock','observed')][string]$Scenario,
    [ValidateRange(3,120)][int]$Samples=5,
    [ValidateRange(400,2000)][int]$PeriodMs=750
)

$ErrorActionPreference='Stop'
function Sum-Complete($Items, $Property) {
    if (-not $Items.Count) { return $null }
    $sum=[uint64]0
    foreach ($item in $Items) {
        if ($null -eq $item.$Property) { return $null }
        $sum+=[uint64]$item.$Property
    }
    return $sum
}

$root=Get-Process -Id $RootProcessId
$binary=(Resolve-Path -LiteralPath $ExpectedBinary).Path
if ($root.Path -ne $binary) { throw 'Expected an exact binary path for the requested PID' }
$started=$root.StartTime.ToUniversalTime().Ticks
$clock=[Diagnostics.Stopwatch]::StartNew()
$logical=[Environment]::ProcessorCount
$cpuBefore=@{}
$enginesBefore=@{}
$previousAt=$null
$rows=@()

for ($sample=0; $sample -lt $Samples; $sample++) {
    $root=Get-Process -Id $RootProcessId
    if ($root.StartTime.ToUniversalTime().Ticks -ne $started) { throw 'Target PID was reused' }
    # Query descendant metadata, not command lines or unrelated running applications.
    $ids=[Collections.Generic.HashSet[int]]::new()
    $null=$ids.Add($RootProcessId)
    $birth=@{}
    $birth[$RootProcessId]=$started
    $frontier=@($RootProcessId)
    while ($frontier.Count) {
        $filter=(@(foreach ($id in $frontier) { "ParentProcessId=$id" }) -join ' OR ')
        $children=Get-CimInstance Win32_Process -Filter $filter -Property ProcessId,ParentProcessId,CreationDate
        $frontier=@(foreach ($proc in $children) {
            $id=[int]$proc.ProcessId
            $born=$proc.CreationDate.ToUniversalTime().Ticks
            if ($born -ge $birth[[int]$proc.ParentProcessId] -and $ids.Add($id)) {
                $birth[$id]=$born
                $id
            }
        })
    }

    # Query only this tree. Commit, working set and GPU counters overlap and are not additive.
    $pidFilter=(@(foreach ($id in $ids) { "IDProcess=$id" }) -join ' OR ')
    $gpuFilter=(@(foreach ($id in $ids) { "Name LIKE 'pid_$($id)_%'" }) -join ' OR ')
    $memory=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $pidFilter -Property IDProcess,WorkingSetPrivate,WorkingSet,PrivateBytes)
    $privateWs=$privateBytes=$ws=$null
    if ($memory.Count -eq $ids.Count -and $ids.SetEquals([int[]]$memory.IDProcess)) {
        $privateWs=Sum-Complete $memory WorkingSetPrivate
        $privateBytes=Sum-Complete $memory PrivateBytes
        $ws=Sum-Complete $memory WorkingSet
    }

    $dedicated=$shared=$gpuCommit=$null
    try {
        $video=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $gpuFilter -Property Name,DedicatedUsage,SharedUsage,TotalCommitted |
            Where-Object { $_.Name -match '^pid_([0-9]+)_' -and $ids.Contains([int]$Matches[1]) })
        $dedicated=Sum-Complete $video DedicatedUsage
        $shared=Sum-Complete $video SharedUsage
        $gpuCommit=Sum-Complete $video TotalCommitted
    } catch { $dedicated=$shared=$gpuCommit=$null }

    # Formatted utilization rounds short draws down to 0%; sample raw engine time in 100 ns.
    $enginesNow=@{}
    $gpuByEngine=@{}
    $gpuBusy=$null
    $gpuSupported=$true
    try {
        $gpuRows=@(Get-CimInstance Win32_PerfRawData_GPUPerformanceCounters_GPUEngine -Filter $gpuFilter -Property Name,RunningTime,Timestamp_Sys100NS)
        foreach ($engine in $gpuRows) {
            if ($engine.Name -match '^pid_([0-9]+)_(.+)$' -and $ids.Contains([int]$Matches[1])) {
                $key=$Matches[2]
                $enginesNow[$engine.Name]=$engine
                $prior=$enginesBefore[$engine.Name]
                if ($null -eq $prior -or $null -eq $engine.RunningTime -or $null -eq $prior.RunningTime -or
                    $null -eq $engine.Timestamp_Sys100NS -or $null -eq $prior.Timestamp_Sys100NS -or
                    $engine.Timestamp_Sys100NS -le $prior.Timestamp_Sys100NS -or $engine.RunningTime -lt $prior.RunningTime) {
                    $gpuSupported=$false
                    continue
                }
                $load=100.0*($engine.RunningTime-$prior.RunningTime)/($engine.Timestamp_Sys100NS-$prior.Timestamp_Sys100NS)
                $gpuByEngine[$key]=[math]::Min(100.0,[double]$gpuByEngine[$key]+$load)
            }
        }
    } catch { $gpuSupported=$false; $enginesNow=@{} }
    if ($gpuSupported -and $enginesNow.Count -eq $enginesBefore.Count -and $gpuByEngine.Count -gt 0) {
        $gpuBusy=[math]::Round(($gpuByEngine.Values | Measure-Object -Maximum).Maximum,5)
    }
    $enginesBefore=$enginesNow

    $cpuNow=@{}
    $tree=@(Get-Process -Id @($ids) -ErrorAction SilentlyContinue)
    foreach ($child in $tree) {
        try {
            $identity="$($child.Id):$($child.StartTime.ToUniversalTime().Ticks)"
            $cpuNow[$identity]=$child.TotalProcessorTime.TotalSeconds
        } catch { }
    }
    $at=$clock.Elapsed.TotalSeconds
    $cpuPct=$cpuMs=$null
    if ($null -ne $previousAt -and $cpuNow.Count -eq $cpuBefore.Count -and $cpuNow.Count -eq $ids.Count) {
        $change=0.0
        $unchanged=$true
        foreach ($key in $cpuNow.Keys) {
            if (-not $cpuBefore.ContainsKey($key)) { $unchanged=$false; break }
            $change += $cpuNow[$key]-$cpuBefore[$key]
        }
        if ($unchanged -and $at -gt $previousAt) {
            $cpuMs=[math]::Round(1000*$change,4)
            $cpuPct=[math]::Round(100*$change/($at-$previousAt)/$logical,4)
        }
    }
    if ($null -eq $cpuMs) { $gpuBusy=$null }
    $rows += [ordered]@{
        offsetMs=[math]::Round(1000*$at,1); processCount=$ids.Count;
        privateWorkingSetBytes=$privateWs; privateCommitBytes=$privateBytes; workingSetBytes=$ws;
        cpuPctSystem=$cpuPct; cpuDeltaMs=$cpuMs;
        gpuDedicatedBytes=$dedicated; gpuSharedBytes=$shared; gpuCommittedBytes=$gpuCommit;
        gpuBusiestEnginePct=$gpuBusy; gpuHasAttributedEngine=($enginesNow.Count -gt 0)
    }
    $cpuBefore=$cpuNow
    $previousAt=$at
    if ($sample+1 -lt $Samples) { Start-Sleep -Milliseconds $PeriodMs }
}

[ordered]@{
    schema=2; scenario=$Scenario; generatedUtc=[DateTime]::UtcNow.ToString('o');
    binarySha256=(Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash;
    logicalProcessorCount=$logical; samples=$rows
} | ConvertTo-Json -Depth 4
