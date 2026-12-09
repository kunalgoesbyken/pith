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
"@

function Describe-Foreground {
    $h = [Win]::GetForegroundWindow()
    $id = [Win]::Pid($h)
    $name = ""
    try { $name = (Get-Process -Id $id -ErrorAction Stop).ProcessName } catch {}
    @{ pid = [int]$id; name = $name; title = [Win]::Title($h); class = [Win]::Class($h) }
}

switch ($Action) {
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
