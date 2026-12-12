Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Cap {
  public delegate void Proc(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
  [StructLayout(LayoutKind.Sequential)] public struct MSG { public IntPtr h; public uint m; public IntPtr w; public IntPtr l; public uint t; public int x, y; }
  [StructLayout(LayoutKind.Sequential)] public struct CI { public int cb; public int flags; public IntPtr cur; public int x, y; }
  [DllImport("user32.dll")] public static extern IntPtr SetWinEventHook(uint a, uint b, IntPtr mod, Proc p, uint pid, uint tid, uint flags);
  [DllImport("user32.dll")] public static extern int GetMessage(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetCursorInfo(ref CI c);
  [DllImport("user32.dll")] public static extern IntPtr LoadCursor(IntPtr i, IntPtr n);
  static Proc keep;
  static IntPtr ibeam;
  static string Class(IntPtr h) { StringBuilder s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  static void On(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time) {
    CI c = new CI(); c.cb = Marshal.SizeOf(typeof(CI)); GetCursorInfo(ref c);
    string root = hwnd == IntPtr.Zero ? "" : Class(GetAncestor(hwnd, 2));
    Console.Out.WriteLine("EVENT 0x" + ev.ToString("X") + " class=" + Class(hwnd) + " root=" + root + " obj=" + obj + " child=" + child + " ibeam=" + (c.cur == ibeam));
    Console.Out.Flush();
  }
  public static void Run() {
    keep = On;
    ibeam = LoadCursor(IntPtr.Zero, (IntPtr)32513);
    foreach (uint ev in new uint[] { 0x0008, 0x0009 })
      SetWinEventHook(ev, ev, IntPtr.Zero, keep, 0, 0, 3);
    MSG m;
    while (GetMessage(out m, IntPtr.Zero, 0, 0) > 0) { }
  }
}
"@
[Cap]::Run()
