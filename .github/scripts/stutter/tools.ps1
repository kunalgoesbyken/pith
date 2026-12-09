param(
    [Parameter(Mandatory)][string]$Action,
    [string]$Spec = ""
)

$ErrorActionPreference = "Stop"

Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Win {
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, int cmd);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc p, IntPtr l);

  public static string Title(IntPtr h) { StringBuilder s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
  public static string Class(IntPtr h) { StringBuilder s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  public static uint Pid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }

  public static List<IntPtr> Find(string cls, string titlePart) {
    List<IntPtr> found = new List<IntPtr>();
    EnumWindows(delegate (IntPtr h, IntPtr l) {
      if (IsWindowVisible(h) && GetWindow(h, 4) == IntPtr.Zero && Class(h) == cls && Title(h).Contains(titlePart)) found.Add(h);
      return true;
    }, IntPtr.Zero);
    return found;
  }

  public static void Raise(IntPtr h) {
    uint ignored;
    uint theirs = GetWindowThreadProcessId(GetForegroundWindow(), out ignored);
    uint mine = GetCurrentThreadId();
    AttachThreadInput(mine, theirs, true);
    ShowWindow(h, 5);
    BringWindowToTop(h);
    SetForegroundWindow(h);
    AttachThreadInput(mine, theirs, false);
  }
}

public static class Limited {
  [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool CreateRestrictedToken(IntPtr existing, uint flags, uint disableCount, IntPtr disable, uint deleteCount, IntPtr del, uint restrictCount, IntPtr restrict, out IntPtr created);
  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)] static extern bool ConvertStringSidToSidW(string sid, out IntPtr psid);
  [StructLayout(LayoutKind.Sequential)] struct SID_AND_ATTRIBUTES { public IntPtr Sid; public uint Attributes; }
  [StructLayout(LayoutKind.Sequential)] struct TOKEN_MANDATORY_LABEL { public SID_AND_ATTRIBUTES Label; }
  [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(IntPtr token, int infoClass, ref TOKEN_MANDATORY_LABEL info, int length);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct STARTUPINFO {
    public int cb; public string lpReserved; public string lpDesktop; public string lpTitle;
    public int dwX; public int dwY; public int dwXSize; public int dwYSize; public int dwXCountChars; public int dwYCountChars; public int dwFillAttribute; public int dwFlags;
    public short wShowWindow; public short cbReserved2; public IntPtr lpReserved2; public IntPtr hStdInput; public IntPtr hStdOutput; public IntPtr hStdError;
  }
  [StructLayout(LayoutKind.Sequential)] struct PROCESS_INFORMATION { public IntPtr hProcess; public IntPtr hThread; public int dwProcessId; public int dwThreadId; }
  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool CreateProcessWithTokenW(IntPtr token, uint logon, string app, StringBuilder cmd, uint flags, IntPtr env, string cwd, ref STARTUPINFO si, out PROCESS_INFORMATION pi);

  static Exception Fail(string what) { return new Exception(what + ": win32 error " + Marshal.GetLastWin32Error()); }

  public static int Start(string cmd, string[] env) {
    IntPtr current;
    if (!OpenProcessToken(GetCurrentProcess(), 0x18B, out current)) throw Fail("open token");
    IntPtr limited;
    if (!CreateRestrictedToken(current, 5, 0, IntPtr.Zero, 0, IntPtr.Zero, 0, IntPtr.Zero, out limited)) throw Fail("restrict token");
    IntPtr sid;
    if (!ConvertStringSidToSidW("S-1-16-8192", out sid)) throw Fail("integrity sid");
    TOKEN_MANDATORY_LABEL label = new TOKEN_MANDATORY_LABEL();
    label.Label.Sid = sid;
    label.Label.Attributes = 0x20;
    if (!SetTokenInformation(limited, 25, ref label, Marshal.SizeOf(typeof(TOKEN_MANDATORY_LABEL)))) throw Fail("integrity label");
    IntPtr block = IntPtr.Zero;
    uint flags = 0;
    if (env != null && env.Length > 0) {
      block = Marshal.StringToHGlobalUni(string.Join("\0", env) + "\0\0");
      flags = 0x400;
    }
    STARTUPINFO si = new STARTUPINFO();
    si.cb = Marshal.SizeOf(typeof(STARTUPINFO));
    PROCESS_INFORMATION pi;
    bool ok = CreateProcessWithTokenW(limited, 0, null, new StringBuilder(cmd), flags, block, null, ref si, out pi);
    int error = Marshal.GetLastWin32Error();
    if (block != IntPtr.Zero) Marshal.FreeHGlobal(block);
    CloseHandle(current);
    CloseHandle(limited);
    if (!ok) throw new Exception("create process: win32 error " + error);
    CloseHandle(pi.hProcess);
    CloseHandle(pi.hThread);
    return pi.dwProcessId;
  }
}
"@

function Describe-Foreground {
    $h = [Win]::GetForegroundWindow()
    $id = [Win]::Pid($h)
    $name = ""
    try { $name = (Get-Process -Id $id -ErrorAction Stop).ProcessName } catch {}
    @{ pid = [int]$id; name = $name; title = [Win]::Title($h); class = [Win]::Class($h) }
}

switch ($Action) {
    "launch" {
        $spec = Get-Content -Raw $Spec | ConvertFrom-Json
        $pairs = New-Object System.Collections.Generic.List[string]
        $merged = @{}
        foreach ($entry in [Environment]::GetEnvironmentVariables().GetEnumerator()) { $merged[[string]$entry.Key] = [string]$entry.Value }
        if ($spec.env) { foreach ($property in $spec.env.PSObject.Properties) { $merged[$property.Name] = [string]$property.Value } }
        foreach ($key in $merged.Keys) { $pairs.Add("$key=$($merged[$key])") }
        $pairs.Sort([StringComparer]::OrdinalIgnoreCase)
        $parts = @($spec.exe) + @($spec.args)
        $command = ($parts | ForEach-Object { '"' + $_ + '"' }) -join " "
        $useEnv = $null
        if ($spec.withEnv) { $useEnv = $pairs.ToArray() }
        $id = [Limited]::Start($command, $useEnv)
        @{ pid = $id } | ConvertTo-Json -Compress
    }
    "foreground" {
        $before = Describe-Foreground
        $windows = [Win]::Find("Chrome_WidgetWin_1", "stutter")
        $raised = $false
        if ($windows.Count -gt 0) {
            [Win]::Raise($windows[0])
            $raised = $true
            Start-Sleep -Milliseconds 400
        }
        @{ before = $before; after = (Describe-Foreground); windows = $windows.Count; raised = $raised } | ConvertTo-Json -Compress
    }
    "status" {
        $fg = Describe-Foreground
        $chrome = (Get-Process -Name chrome -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
        $fg["isChrome"] = ($chrome -contains $fg.pid)
        $fg | ConvertTo-Json -Compress
    }
    "cpu" {
        $stamp = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $result = @{ t = $stamp }
        foreach ($name in @("chrome", "pith")) {
            $total = 0.0
            $count = 0
            foreach ($process in (Get-Process -Name $name -ErrorAction SilentlyContinue)) {
                try { $total += $process.TotalProcessorTime.TotalMilliseconds; $count++ } catch {}
            }
            $result[$name] = $total
            $result["$($name)Procs"] = $count
        }
        $result | ConvertTo-Json -Compress
    }
    "uia" {
        Add-Type -AssemblyName UIAutomationClient
        Add-Type -AssemblyName UIAutomationTypes
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $element = [System.Windows.Automation.AutomationElement]::FocusedElement
        $took = $watch.Elapsed.TotalMilliseconds
        $info = @{ ms = $took; name = $element.Current.Name; type = $element.Current.ControlType.ProgrammaticName; pid = $element.Current.ProcessId }
        $info | ConvertTo-Json -Compress
    }
    default { throw "unknown action $Action" }
}
