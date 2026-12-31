# Run in pwsh. No external test framework, CIM access or applications required.
$ErrorActionPreference='Stop'
$sampler=Join-Path $PSScriptRoot 'measure-process-tree.ps1'
$start=[datetime]'2026-01-01T00:00:00Z'
$state=@{ tick=0; mode='Normal' }
function Assert($condition, [string]$reason) {
    if (-not $condition) { throw $reason }
}
function Start-Sleep($Milliseconds) { $state.tick++ }
function Get-Process([int[]]$Id, $ErrorAction) {
    foreach ($number in $Id) {
        $born=$start.AddSeconds($number-100)
        if ($state.tick -and $state.mode -eq 'Reuse' -and $number -eq 100) {
            $born=$born.AddSeconds(1)
        }
        [pscustomobject]@{
            Id=$number; Path=$sampler; StartTime=$born
            TotalProcessorTime=[timespan]::FromMilliseconds(10*$state.tick)
        }
    }
}
function Get-CimInstance($ClassName, $Filter, $Property) {
    $tick=$state.tick
    switch ($ClassName) {
        'Win32_Process' {
            if ($Filter -eq 'ParentProcessId=100' -and ($state.mode -ne 'Churn' -or -not $tick)) {
                [pscustomobject]@{ ParentProcessId=100; ProcessId=101; CreationDate=$start.AddSeconds(1) }
            }
            if ($Filter -eq 'ParentProcessId=101') {
                # A child with a recycled parent ID, born after root but before the current parent.
                [pscustomobject]@{ ParentProcessId=101; ProcessId=102; CreationDate=$start.AddMilliseconds(10) }
            }
        }
        'Win32_PerfFormattedData_PerfProc_Process' {
            [pscustomobject]@{ IDProcess=100; WorkingSetPrivate=100; PrivateBytes=300; WorkingSet=250 }
            if ($Filter -match 'IDProcess=101' -and $state.mode -ne 'Missing') {
                $ws=if ($state.mode -ne 'MissingField') { 20 }
                [pscustomobject]@{ IDProcess=101; WorkingSetPrivate=$ws; PrivateBytes=60; WorkingSet=50 }
            }
        }
        'Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory' {
            if ($state.mode -eq 'NoGpu') { throw 'Unsupported counter' }
            foreach ($target in 100,101,999) {
                [pscustomobject]@{ Name="pid_$($target)_adapter"; DedicatedUsage=10; SharedUsage=2; TotalCommitted=18 }
            }
        }
        'Win32_PerfRawData_GPUPerformanceCounters_GPUEngine' {
            if ($state.mode -eq 'NoGpu') { return }
            $time=10000000*$tick
            $work=if ($state.mode -eq 'Reset' -and $tick) { 0 } else { 20000+$tick*1000 }
            foreach ($target in 100,101,999) {
                [pscustomobject]@{ Name="pid_$($target)_adapter_engine1"; RunningTime=$work; Timestamp_Sys100NS=$time }
                [pscustomobject]@{ Name="pid_$($target)_adapter_engine2"; RunningTime=10*$tick; Timestamp_Sys100NS=$time }
            }
        }
        default { throw "Unexpected counter class $ClassName" }
    }
}
function Read-Fixture($mode) {
    $state.mode=$mode
    $state.tick=0
    $json=& $sampler -RootProcessId 100 -ExpectedBinary $sampler -Scenario observed -Samples 3
    Assert (-not $json.Contains($sampler)) 'Report should not expose paths'
    return ($json | ConvertFrom-Json).samples
}

$rows=Read-Fixture Normal
Assert ($rows.Count -eq 3 -and $rows[0].processCount -eq 2) 'Count correct descendants'
Assert ($null -eq $rows[0].gpuBusiestEnginePct -and $null -eq $rows[0].cpuDeltaMs) 'Counters require two samples'
Assert ($rows[1].cpuDeltaMs -eq 20 -and $rows[1].gpuBusiestEnginePct -eq 0.02) 'Sum same engines across children, not different engines'
Assert ($rows[1].privateWorkingSetBytes -eq 120 -and $rows[1].workingSetBytes -eq 300 -and $rows[1].privateCommitBytes -eq 360) 'Keep private residency, working set and commit separate'
Assert ($rows[1].gpuCommittedBytes -eq 36 -and $rows[1].gpuDedicatedBytes -eq 20 -and $rows[1].gpuSharedBytes -eq 4) 'Keep reported GPU metrics separate'
Assert ($null -eq (Read-Fixture Missing)[0].privateCommitBytes) 'Missing process cannot imply zero'
$partial=(Read-Fixture MissingField)[0]
Assert ($null -eq $partial.privateWorkingSetBytes -and $partial.privateCommitBytes -eq 360) 'Missing field cannot imply zero'
$cpu=(Read-Fixture NoGpu)[1]
Assert ($null -eq $cpu.gpuBusiestEnginePct -and $null -eq $cpu.gpuCommittedBytes) 'Missing GPU counters are null'
Assert ($null -eq (Read-Fixture Reset)[1].gpuBusiestEnginePct) 'Negative counter delta invalidates one interval'
$churn=Read-Fixture Churn
Assert ($null -eq $churn[1].cpuDeltaMs -and $churn[2].cpuDeltaMs -eq 10) 'Child exit invalidates one interval'
$rejected=$false
try { $null=Read-Fixture Reuse } catch { $rejected=$_.Exception.Message -like '*PID was reused*' }
Assert $rejected 'Reused root PID must stop the sampler'
'Sampler fixtures passed'
