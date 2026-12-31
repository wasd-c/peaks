# Windows PowerShell 7. Only a sealed QA restore binary, never the user's preview.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha256,
    [ValidateSet('Keep','Release')][string]$Policy='Keep',
    [switch]$VerifyOnly
)
$ErrorActionPreference='Stop'
if (-not $IsWindows -or $PSVersionTable.PSVersion.Major -lt 7) { throw 'Use PowerShell 7 on Windows' }
$folder=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\target\win-preview-a931')).Path
$sealedDir=Join-Path $folder 'restore-sealed'
$exe=Join-Path $sealedDir 'PeaksRunePerfRestore.exe'
foreach($p in @($folder,$sealedDir,$exe)){
    if ((Get-Item -LiteralPath $p).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Restore lab paths cannot be links or junctions'
    }
}
$exe=(Resolve-Path -LiteralPath $exe).Path
$lock=[IO.File]::OpenRead($exe)
try {
    if ((Get-FileHash -InputStream $lock -Algorithm SHA256).Hash -ne $ExpectedSha256) {
        throw 'Unexpected synthetic restore binary hash'
    }
    if (-not ('PeaksQaRestoreDesktop' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

// STARTUPINFO.lpDesktop, unlike -WindowStyle Hidden, keeps *every* HWND of
// the application on a non-input desktop, even if Rune chooses to show one.
public sealed class PeaksQaRestoreDesktop : IDisposable {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Startup {
        public uint Size;
        public string Reserved, Desktop, Title;
        public uint X, Y, Width, Height, Cols, Rows, Fill, Flags;
        public ushort Show, ReservedSize;
        public IntPtr ReservedPtr, Stdin, Stdout, Stderr;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Child {
        public IntPtr Process, Thread;
        public uint Pid, Tid;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr sa);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool CreateProcess(string app, IntPtr args, IntPtr ps, IntPtr ts, bool inherit, uint flags,
                                     IntPtr env, string cwd, ref Startup si, out Child child);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint timeout);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool TerminateProcess(IntPtr h, uint code);
    IntPtr desktop;
    Child child;

    public int Start(string exe, string cwd, string environment) {
        if (desktop != IntPtr.Zero) throw new InvalidOperationException();
        string name = "PeaksRestoreFixture-" + Guid.NewGuid().ToString("N");
        // READOBJECTS | CREATEWINDOW | ENUMERATE | WRITEOBJECTS. No SWITCHDESKTOP.
        desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0xC3, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Win32Exception(Marshal.GetLastWin32Error());
        Startup si = new Startup { Size=(uint)Marshal.SizeOf<Startup>(), Desktop=name, Flags=1, Show=4 };
        IntPtr env = Marshal.StringToHGlobalUni(environment);
        try {
            // CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT; no inherited handles.
            if (!CreateProcess(exe, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, false,
                    0x08000400, env, cwd, ref si, out child))
                throw new Win32Exception(Marshal.GetLastWin32Error());
            CloseHandle(child.Thread);
            return (int)child.Pid;
        } finally { Marshal.FreeHGlobal(env); }
    }

    public bool Wait(uint max) { return child.Process != IntPtr.Zero && WaitForSingleObject(child.Process, max) == 0; }

    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool GetNamedPipeClientProcessId(Microsoft.Win32.SafeHandles.SafePipeHandle pipe, out uint pid);
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left,Top,Right,Bottom; }
    delegate bool Callback(IntPtr window, IntPtr data);
    [DllImport("user32.dll", SetLastError=true)] static extern bool EnumDesktopWindows(IntPtr d, Callback callback, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out Rect rect);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr w);
    [DllImport("kernel32.dll",SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr h, out uint exit);

    public void VerifyClient(Microsoft.Win32.SafeHandles.SafePipeHandle pipe) {
        uint pid;
        if (!GetNamedPipeClientProcessId(pipe,out pid) || pid!=child.Pid || Wait(0))
            throw new InvalidOperationException("The pipe peer is not our live fixture");
    }
    public bool OwnWindow(IntPtr w) {
        uint pid;
        return IsWindow(w) && GetWindowThreadProcessId(w,out pid)!=0 && pid==child.Pid;
    }
    public bool OwnVisible(IntPtr w) { return OwnWindow(w) && IsWindowVisible(w); }
    public IntPtr FindOwnVisible() {
        IntPtr found=IntPtr.Zero;
        bool multiple=false;
        if (!EnumDesktopWindows(desktop, (hwnd,_) => {
            if (OwnVisible(hwnd) && GetClientRect(hwnd,out var rect)
                && rect.Right-rect.Left>=240 && rect.Bottom-rect.Top>=160) {
                 if (found!=IntPtr.Zero) multiple=true;
                 found=hwnd;
            }
            return true;
        },IntPtr.Zero)) {
            int error=Marshal.GetLastWin32Error();
            if (error!=0) throw new Win32Exception(error);
        }
        if (multiple) throw new InvalidOperationException("More than one visible fixture window");
        return found;
    }
    public int[] Geometry(IntPtr w) {
        if (!OwnVisible(w) || !GetClientRect(w,out var rect)) throw new InvalidOperationException();
        int dpi=(int)GetDpiForWindow(w);
        if(dpi<=0) throw new InvalidOperationException("Fixture DPI unknown");
        return new[] {rect.Right-rect.Left, rect.Bottom-rect.Top,dpi};
    }
    public uint ExitCode() {
        if(!Wait(0) || !GetExitCodeProcess(child.Process,out uint code)) throw new InvalidOperationException();
        return code;
    }

    public void Dispose() {
        try {
            if (child.Process != IntPtr.Zero) {
                try {
                    // Disposable synthetic process only, by the original kernel handle:
                    // no raw PID lookup, account data, UI events or application-wide quit.
                    if (WaitForSingleObject(child.Process, 0) == 258) {
                        if (!TerminateProcess(child.Process, 0) && WaitForSingleObject(child.Process, 0) != 0)
                            throw new Win32Exception(Marshal.GetLastWin32Error());
                        if (WaitForSingleObject(child.Process, 5000) != 0)
                            throw new InvalidOperationException("Fixture process exit was not confirmed");
                    }
                } finally { CloseHandle(child.Process); child.Process = IntPtr.Zero; }
            }
        } finally {
            if (desktop != IntPtr.Zero) { CloseDesktop(desktop); desktop = IntPtr.Zero; }
        }
    }
}

"@
    }
    if($VerifyOnly) { return 'Verified synthetic staged SHA and private launcher; no process started.' }

    function Assert-NoGame {
        if(Get-Process -Name VALORANT-Win64-Shipping -ErrorAction SilentlyContinue){throw 'Game active; restore experiment stopped'}
    }
    function Wait-Until($TimeoutMs,[scriptblock]$Test) {
        $clk=[Diagnostics.Stopwatch]::StartNew()
        do {
            $value=& $Test
            if ($value) { return $value }
            Start-Sleep -Milliseconds 18
        } while($clk.ElapsedMilliseconds -lt $TimeoutMs)
        throw 'Timed out waiting for the own native host'
    }
    function Receive-Byte($Pipe,[byte]$Expected,$TimeoutMs) {
        $cancel=[Threading.CancellationTokenSource]::new($TimeoutMs)
        try {
            $buf=[byte[]]::new(1)
            $count=$Pipe.ReadAsync($buf,0,1,$cancel.Token).GetAwaiter().GetResult()
            if($count -ne 1 -or $buf[0] -ne $Expected) {
                if($buf[0] -eq [byte][char]'E'){ throw 'Fixture app completed with an error; see pinned run folder' }
                throw "Unexpected fixture protocol receipt: $($buf[0])"
            }
        } finally { $cancel.Dispose() }
    }
    function Sum-Counter($Rows,$Key) {
        if(-not $Rows.Count){return $null}
        $v=[uint64]0
        foreach($row in $Rows){
            if($null -eq $row.$Key){return $null}
            $v+=[uint64]$row.$Key
        }
        return $v
    }
    function Capture-One($Id,$ExpectedPath,$Birth) {
        $p=Get-Process -Id $Id
        if($p.Path -ne $ExpectedPath -or $p.StartTime.ToUniversalTime().Ticks -ne $Birth){
            throw 'Unexpected process or PID reuse'
        }
        $desc=@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$Id" -Property ProcessId,CreationDate,Name |
            Where-Object { $_.CreationDate.ToUniversalTime().Ticks -ge $Birth })
        $tree=@($p)
        if($desc.Count) {
            if($desc.Count -ne 1 -or $desc[0].Name -ne 'conhost.exe'){
                throw ("Unexpected private-fixture descendant: "+($desc.Name -join ', '))
            }
            $child=Get-Process -Id $desc[0].ProcessId
            $systemConsole=Join-Path $env:SystemRoot 'System32\conhost.exe'
            if($child.Path -ne $systemConsole -or $child.StartTime.ToUniversalTime().Ticks -lt $Birth){
                throw 'The sole allowed descendant is the verified system console host'
            }
            if(@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($child.Id)" -Property ProcessId,CreationDate |
                Where-Object { $_.CreationDate.ToUniversalTime().Ticks -ge $child.StartTime.ToUniversalTime().Ticks }).Count) {
                throw 'Unexpected console-host child'
            }
            $tree+=@($child)
        }
        $ids=[int[]]$tree.Id
        $idsSet=[Collections.Generic.HashSet[int]]::new()
        foreach($i in $ids){$null=$idsSet.Add($i)}
        $wmi=(@(foreach($i in $ids){"IDProcess=$i"}) -join ' OR ')
        $wmiGpu=(@(foreach($i in $ids){"Name LIKE 'pid_${i}_%'"}) -join ' OR ')
        $mem=@(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter $wmi -Property IDProcess,WorkingSetPrivate,WorkingSet,PrivateBytes |
            Where-Object { $idsSet.Contains([int]$_.IDProcess) })
        if($mem.Count -ne $ids.Count -or -not $idsSet.SetEquals([int[]]$mem.IDProcess) -or
           @($mem | Where-Object { $null -eq $_.WorkingSetPrivate -or $null -eq $_.PrivateBytes }).Count){
            throw 'Missing private tree counter; never replace it with total WS'
        }
        $gpu=@()
        try {
            $gpu=@(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Filter $wmiGpu -Property Name,DedicatedUsage,SharedUsage,TotalCommitted |
                Where-Object { $_.Name -match '^pid_([0-9]+)_' -and $idsSet.Contains([int]$Matches[1]) })
        } catch { $gpu=@() }
        [ordered]@{
            privateWorkingSetBytes=Sum-Counter $mem WorkingSetPrivate
            privateCommitBytes=Sum-Counter $mem PrivateBytes
            totalWorkingSetBytes=Sum-Counter $mem WorkingSet
            gpuDedicatedBytes=Sum-Counter $gpu DedicatedUsage
            gpuSharedBytes=Sum-Counter $gpu SharedUsage
            gpuCommittedBytes=Sum-Counter $gpu TotalCommitted
            gpuAttributed=$gpu.Count -gt 0
            processCount=$ids.Count; systemConhostIncluded=($ids.Count -eq 2)
            cpuTotalMs=($tree | ForEach-Object {$_.TotalProcessorTime.TotalMilliseconds} | Measure-Object -Sum).Sum
        }
    }

    Assert-NoGame
    $token=[Guid]::NewGuid().ToString('N')
    $profileDir=(New-Item -ItemType Directory -Path (Join-Path $folder "restore-run-$token")).FullName
    foreach($part in 'local','roaming','temp'){ $null=New-Item -ItemType Directory -Path (Join-Path $profileDir $part) }
    $vars=@{
        SystemRoot=$env:SystemRoot; WINDIR=$env:SystemRoot; PATH="$env:SystemRoot\System32;$env:SystemRoot"
        USERPROFILE=$profileDir; HOME=$profileDir; TEMP="$profileDir\temp"; TMP="$profileDir\temp"
        APPDATA="$profileDir\roaming"; LOCALAPPDATA="$profileDir\local"
        PEAKS_DEMO='1'; PEAKS_QA_RESTORE_TOKEN=$token; PEAKS_QA_RESTORE_POLICY=$Policy.ToLowerInvariant()
        RUNE_CPU_FIRST='off'
    }
    $block=(@(foreach ($key in ($vars.Keys | Sort-Object)) { "$key=$($vars[$key])" }) -join [char]0)+[char]0
    $opts=[IO.Pipes.PipeOptions]::Asynchronous -bor [IO.Pipes.PipeOptions]::CurrentUserOnly
    $pipe=[IO.Pipes.NamedPipeServerStream]::new("PeaksRuneRestore-$token",[IO.Pipes.PipeDirection]::InOut,1,[IO.Pipes.PipeTransmissionMode]::Byte,$opts)
    $desktop=[PeaksQaRestoreDesktop]::new()
    try {
        $id=$desktop.Start($exe,$profileDir,$block)
        $cancel=[Threading.CancellationTokenSource]::new(12000)
        try { $pipe.WaitForConnectionAsync($cancel.Token).GetAwaiter().GetResult() } finally { $cancel.Dispose() }
        $desktop.VerifyClient($pipe.SafePipeHandle)
        $process=Get-Process -Id $id
        if($process.Path -ne $exe){throw 'The fixture is not the pinned executable'}
        $birth=$process.StartTime.ToUniversalTime().Ticks
        $pipe.WriteByte([byte][char]'B')
        Receive-Byte $pipe ([byte][char]'V') 18000
        $w0=Wait-Until 5000 { $w=$desktop.FindOwnVisible(); if($w -ne [IntPtr]::Zero){$w} }
        [int[]]$geometry0=$desktop.Geometry($w0)
        $dll0=(Get-Process -Id $id).Modules.ModuleName
        if($dll0 -notcontains 'D3D12Core.dll' -or $dll0 -contains 'D3D12SDKLayers.dll'){
            throw 'No verified release DX12 renderer at the initial frame'
        }
        $baseline=Capture-One $id $exe $birth
        $pipe.WriteByte([byte][char]'H')
        $null=Wait-Until 8000 {
            if($Policy -eq 'Release') {
                (-not $desktop.OwnWindow($w0)) -and ($desktop.FindOwnVisible() -eq [IntPtr]::Zero)
            } else {
                $desktop.OwnWindow($w0) -and (-not $desktop.OwnVisible($w0))
            }
        }
        $hidden=[Diagnostics.Stopwatch]::StartNew()
        $samples=@(foreach($phase in 10,60){
            $sleepMs=[int][Math]::Max(0,$phase*1000-$hidden.Elapsed.TotalMilliseconds-100)
            if($sleepMs){ Start-Sleep -Milliseconds $sleepMs }
            Assert-NoGame
            if($desktop.FindOwnVisible() -ne [IntPtr]::Zero){throw 'Own fixture was not hidden during sampling'}
            $begin=$hidden.Elapsed.TotalMilliseconds
            $sample=Capture-One $id $exe $birth
            if($sample.processCount -ne $baseline.processCount) { throw "Process tree changed while hidden" }
            $end=$hidden.Elapsed.TotalMilliseconds
            if(($end-$begin -gt 2500) -or ([math]::Abs(($begin+$end)/2.0-$phase*1000) -gt 2500) -or
                $desktop.FindOwnVisible() -ne [IntPtr]::Zero){throw 'Counter query missed the verified hidden interval'}
            $sample.afterSec=$phase
            $sample.beginMs=[math]::Round($begin,2)
            $sample.endMs=[math]::Round($end,2)
            $sample
        })
        Assert-NoGame
        $pipe.WriteByte([byte][char]'S')
        $w1=Wait-Until 12000 { $w=$desktop.FindOwnVisible(); if($w -ne [IntPtr]::Zero){$w} }
        [int[]]$geometry1=$desktop.Geometry($w1)
        if($Policy -eq 'Keep' -and $w1 -ne $w0){throw 'Retained control recreated the native window'}
        if(Compare-Object $geometry0 $geometry1 -SyncWindow 0){throw 'Native geometry/DPI drift at restore'}
        Receive-Byte $pipe ([byte][char]'D') 18000
        if(-not $desktop.OwnVisible($w1)){throw 'Own restored native HWND disappeared before the response'}
        $dll1=(Get-Process -Id $id).Modules.ModuleName
        if($dll1 -notcontains 'D3D12Core.dll' -or $dll1 -contains 'D3D12SDKLayers.dll'){
            throw 'No verified release DX12 renderer at the restored view'
        }
        $report=Get-Content -LiteralPath (Join-Path $profileDir 'frame-restore.json') -Raw | ConvertFrom-Json
        $pipe.WriteByte([byte][char]'Q')
        if(-not $desktop.Wait(6000) -or $desktop.ExitCode() -ne 0){ throw 'No verified graceful fixture exit' }
        $rows=@($report.restoreFrames)
        $first=@($rows | Where-Object { $_.correct -and $_.runeVisible -and $_.gpuAdapter } | Select-Object -First 1)
        if(-not $report.before.correct -or -not $report.before.gpuAdapter -or $first.Count -ne 1 -or
           [Math]::Abs([double]$report.before.scrollPt-[double]$first[0].scrollPt) -gt 0.75 -or
           -not $report.response -or -not $report.response.gpuAdapter -or $report.response.submitUs -lt $first[0].submitUs){
            throw 'Incomplete first matching frame/scroll response evidence'
        }
        $result=[ordered]@{
            schema=1; kind='native-own-window-diagnostic'; scope='non-input private desktop, synthetic League Profile'
            binarySha256=$ExpectedSha256.ToLowerInvariant(); renderer='DX12'; policy=$Policy.ToLowerInvariant()
            runName=(Split-Path $profileDir -Leaf); cleanExit=$true
            attestedNativeHide=if($Policy -eq 'Release'){'old HWND retired'}else{'same HWND hidden'}
            nativeGeometryBefore=$geometry0; nativeGeometryAfter=$geometry1
            baseline=$baseline; hiddenSamples=$samples
            firstFrameAlreadyCorrect=($rows.Count -ge 1 -and $rows[0].correct -and $rows[0].runeVisible -and $rows[0].gpuAdapter)
            showToFirstCorrectSubmitUs=$first[0].submitUs-$report.showUs
            sameFrameDxgiUs=$null; frame=$report
        }
        $json=$result | ConvertTo-Json -Depth 20
        [IO.File]::WriteAllText((Join-Path $profileDir 'restore-verified.json'),$json+[char]10,[Text.UTF8Encoding]::new($false))
        $json
    } finally { $pipe.Dispose(); $desktop.Dispose() }
} finally { $lock.Dispose() }
