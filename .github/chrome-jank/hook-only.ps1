Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Hooks {
  public delegate void Proc(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
  [StructLayout(LayoutKind.Sequential)] public struct MSG { public IntPtr h; public uint m; public IntPtr w; public IntPtr l; public uint t; public int x, y; }
  [DllImport("user32.dll")] public static extern IntPtr SetWinEventHook(uint a, uint b, IntPtr mod, Proc p, uint pid, uint tid, uint flags);
  [DllImport("user32.dll")] public static extern int GetMessage(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
  public static long Count;
  static Proc keep;
  static void On(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time) {
    Count++;
    if (hwnd != IntPtr.Zero) GetAncestor(hwnd, 2);
    GetForegroundWindow();
  }
  public static void Run() {
    keep = On;
    foreach (uint ev in new uint[] { 0x8005, 0x800E, 0x8014, 0x800B, 0x0003 })
      SetWinEventHook(ev, ev, IntPtr.Zero, keep, 0, 0, 3);
    MSG m;
    while (GetMessage(out m, IntPtr.Zero, 0, 0) > 0) { }
  }
}
"@
[Hooks]::Run()
