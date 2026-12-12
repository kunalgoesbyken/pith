Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Gui {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct INFO {
    public int cb; public int flags; public IntPtr active, focus, capture, menu, move, caret; public RECT rc;
  }
  [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint t, ref INFO i);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static string Read() {
    INFO i = new INFO(); i.cb = Marshal.SizeOf(typeof(INFO));
    if (!GetGUIThreadInfo(0, ref i)) return "fail";
    StringBuilder s = new StringBuilder(256);
    GetClassName(i.focus, s, 256);
    return i.flags + "|" + i.focus + "|" + s + "|" + i.caret + "|" + (i.rc.b - i.rc.t);
  }
}
"@
while ($true) {
  [Console]::Out.WriteLine([Gui]::Read())
  [Console]::Out.Flush()
  Start-Sleep -Milliseconds 100
}
