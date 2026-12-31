# Windows PowerShell 7. Active synthetic Rune window-script on a fresh non-input desktop.
# Only for reviewed synthetic release previews WITHOUT a shell or a sidecar.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$ExpectedSha256,
    [ValidateSet('Dx12','CpuOnly')][string]$Renderer='Dx12',
    [ValidateSet('Transactions','InputScript')][string]$Workload='Transactions',
    [ValidateRange(3,24)][int]$Samples=12,
    [ValidateRange(400,1000)][int]$PeriodMs=600,
    [switch]$VerifyOnly
)
$ErrorActionPreference='Stop'
if (-not $IsWindows -or $PSVersionTable.PSVersion.Major -lt 7) { throw 'Use PowerShell 7 on Windows' }

# Only these freshly staged copies can run. No arbitrary path, arguments or target PID.
$folder=Join-Path $PSScriptRoot '..\target\win-preview-a931'
$exe=Join-Path $folder "PeaksRunePerfActive.exe"
foreach ($path in @((Join-Path $PSScriptRoot '..\target'), $folder, $exe)) {
    if ((Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'A perf staging path cannot be a symbolic link or junction'
    }
}
$exe=(Resolve-Path -LiteralPath $exe).Path
$lock=[IO.File]::OpenRead($exe)
try {
    if ((Get-FileHash -InputStream $lock -Algorithm SHA256).Hash -ne $ExpectedSha256) {
        throw 'Not the expected reviewed synthetic release build'
    }

    if (-not ('PeaksQaActiveDesktop' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

// STARTUPINFO.lpDesktop, unlike -WindowStyle Hidden, keeps *every* HWND of
// the application on a non-input desktop, even if Rune chooses to show one.
public sealed class PeaksQaActiveDesktop : IDisposable {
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
        string name = "PeaksFixture-" + Guid.NewGuid().ToString("N");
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
    if ($VerifyOnly) { return 'Verified staging path, SHA256 and launcher. No application was started.' }

    # Never inherit real user paths, credentials, proxy or graphics overrides.
    $profileDir=Join-Path $folder ('perf-active-run-'+[Guid]::NewGuid().ToString('N'))
    $profileDir=(New-Item -ItemType Directory -Path $profileDir).FullName
    foreach ($subdir in 'roaming','local','temp') {
        $null=New-Item -ItemType Directory -Path (Join-Path $profileDir $subdir)
    }
    $vars=@{
        SystemRoot=$env:SystemRoot; WINDIR=$env:SystemRoot; PATH="$env:SystemRoot\System32;$env:SystemRoot";
        USERPROFILE=$profileDir; HOME=$profileDir; TEMP="$profileDir\temp"; TMP="$profileDir\temp";
        APPDATA="$profileDir\roaming"; LOCALAPPDATA="$profileDir\local"; PEAKS_DEMO='1'; PEAKS_QA_NATIVE_ACTIVE=if($Workload -eq 'Transactions'){'transactions'}else{'1'}
    }
    $vars.RUNE_CPU_FIRST=if ($Renderer -eq 'CpuOnly') { 'only' } else { 'off' }
    $block=(@(foreach ($key in ($vars.Keys | Sort-Object)) { "$key=$($vars[$key])" }) -join [char]0)+[char]0
    $desktop=[PeaksQaActiveDesktop]::new()
    try {
        $fixtureId=$desktop.Start($exe,$profileDir,$block)
        Start-Sleep -Milliseconds 1800
        $probe=Get-Process -Id $fixtureId
        if ($probe.Path -ne $exe) { throw 'Unexpected fixture process' }
        $modules=$probe.Modules.ModuleName
        try {
            $data=& (Join-Path $PSScriptRoot 'measure-process-tree.ps1') -RootProcessId $fixtureId -ExpectedBinary $exe -Scenario observed -Samples $Samples -PeriodMs $PeriodMs | ConvertFrom-Json
        } catch {
            $data=[pscustomobject]@{samples=@();samplingError='Process exited before all process samples were collected'}
        }
        $closed=$desktop.Wait(35000)
        $qaReport=Join-Path $profileDir 'frame-timing.json'
        $trace=Join-Path $profileDir 'native-trace.jsonl'
        $frameHasReport=$closed -and (Test-Path -LiteralPath $qaReport -PathType Leaf)
        $data | Add-Member -NotePropertyMembers @{
            desktop='non-input'; requestedRenderer=$Renderer; workload=$Workload;
            dx12Loaded=($modules -contains 'D3D12Core.dll'); validationLoaded=($modules -contains 'D3D12SDKLayers.dll');
            gracefulClose=$closed; frameReportAvailable=$frameHasReport;
            frameReport=if($frameHasReport){ Get-Content -LiteralPath $qaReport -Raw | ConvertFrom-Json }else{$null};
            traceAvailable=(Test-Path -LiteralPath $trace -PathType Leaf);
            transactions=if(Test-Path (Join-Path $profileDir 'transactions.json')){Get-Content -LiteralPath (Join-Path $profileDir 'transactions.json') -Raw | ConvertFrom-Json}else{$null};
            runName=(Split-Path $profileDir -Leaf)
        }
    } finally { $desktop.Dispose() }
    $data | ConvertTo-Json -Depth 14
} finally { $lock.Dispose() }
