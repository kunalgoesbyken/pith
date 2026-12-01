using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Win
{
    const uint INPUT_MOUSE = 0, INPUT_KEYBOARD = 1;
    const uint KEYEVENTF_KEYUP = 2, KEYEVENTF_UNICODE = 4;
    const uint MOUSEEVENTF_LEFTDOWN = 2, MOUSEEVENTF_LEFTUP = 4, MOUSEEVENTF_RIGHTDOWN = 8, MOUSEEVENTF_RIGHTUP = 16;
    const uint PW_RENDERFULLCONTENT = 2;
    const uint SMTO_ABORTIFHUNG = 2;
    const uint BM_GETCHECK = 0x00F0, BM_CLICK = 0x00F5;
    const uint WM_CLOSE = 0x0010, WM_GETTEXT = 0x000D;
    const int FocusedTextChars = 1 << 20;
    const int GWL_STYLE = -16;
    const int SW_MAXIMIZE = 3, SW_RESTORE = 9;
    const int SM_CXSCREEN = 0, SM_CYSCREEN = 1;
    const int KeyGapMs = 30;
    const int HungMs = 15000;
    const uint DISABLE_MAX_PRIVILEGE = 1, LUA_TOKEN = 4;
    const uint TOKEN_ACCESS = 0x0002 | 0x0001 | 0x0008 | 0x0080 | 0x0100;
    const int TokenIntegrityLevel = 25;
    const uint SE_GROUP_INTEGRITY = 0x20;
    const uint WAIT_TIMEOUT = 0x102;
    const uint MediumIntegrityRid = 0x2000;
    const uint LOGON_WITH_PROFILE = 1;

    public const ushort VK_TAB = 0x09, VK_SHIFT = 0x10, VK_CONTROL = 0x11, VK_MENU = 0x12, VK_ESCAPE = 0x1B;

    delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);

    [StructLayout(LayoutKind.Sequential)]
    struct INPUT { public uint type; public INPUTUNION u; }

    [StructLayout(LayoutKind.Explicit)]
    struct INPUTUNION
    {
        [FieldOffset(0)] public MOUSEINPUT mi;
        [FieldOffset(0)] public KEYBDINPUT ki;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct MOUSEINPUT { public int dx, dy; public uint mouseData, dwFlags, time; public UIntPtr extra; }

    [StructLayout(LayoutKind.Sequential)]
    struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public UIntPtr extra; }

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    struct GUITHREADINFO
    {
        public int size;
        public uint flags;
        public IntPtr active, focus, capture, menuOwner, moveSize, caret;
        public RECT caretRect;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct SID_AND_ATTRIBUTES { public IntPtr Sid; public uint Attributes; }

    [StructLayout(LayoutKind.Sequential)]
    struct TOKEN_MANDATORY_LABEL { public SID_AND_ATTRIBUTES Label; }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct STARTUPINFO
    {
        public int cb;
        public string reserved, desktop, title;
        public int x, y, xSize, ySize, xChars, yChars, fill, flags;
        public short showWindow, reserved2;
        public IntPtr reserved3, stdIn, stdOut, stdErr;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct PROCESS_INFORMATION { public IntPtr hProcess, hThread; public uint pid, tid; }

    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr hwnd, int index);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int cmd);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", SetLastError = true)]
    static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessageTimeoutText(IntPtr hwnd, uint msg, IntPtr wparam, StringBuilder lparam, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GUITHREADINFO info);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);

    [DllImport("advapi32.dll", SetLastError = true)] static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool CreateRestrictedToken(IntPtr token, uint flags, uint disableCount, IntPtr disable, uint deleteCount, IntPtr delete, uint restrictCount, IntPtr restrict, out IntPtr result);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool SetTokenInformation(IntPtr token, int cls, IntPtr info, int length);
    [DllImport("advapi32.dll", SetLastError = true)] static extern bool ConvertStringSidToSid(string sid, out IntPtr result);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessWithTokenW(IntPtr token, uint logon, string app, StringBuilder command, uint flags, IntPtr env, string dir, ref STARTUPINFO startup, out PROCESS_INFORMATION info);
    [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out uint code);
    [DllImport("kernel32.dll")] static extern IntPtr LocalFree(IntPtr mem);

    static Win() { SetProcessDPIAware(); }

    static string TextOf(IntPtr hwnd)
    {
        StringBuilder text = new StringBuilder(1024);
        GetWindowText(hwnd, text, text.Capacity);
        return text.ToString();
    }

    static string ClassOf(IntPtr hwnd)
    {
        StringBuilder text = new StringBuilder(256);
        GetClassName(hwnd, text, text.Capacity);
        return text.ToString();
    }

    static string Row(IntPtr hwnd)
    {
        uint pid;
        GetWindowThreadProcessId(hwnd, out pid);
        RECT r;
        GetWindowRect(hwnd, out r);
        return hwnd.ToInt64() + "|" + pid + "|" + ClassOf(hwnd) + "|" + TextOf(hwnd) + "|" + r.Left + "," + r.Top + "," + r.Right + "," + r.Bottom
            + "|style=" + (GetWindowLong(hwnd, GWL_STYLE) & 0xF) + "|visible=" + IsWindowVisible(hwnd) + "|enabled=" + IsWindowEnabled(hwnd);
    }

    public static string[] TopWindows()
    {
        List<string> rows = new List<string>();
        EnumWindows(delegate(IntPtr hwnd, IntPtr l) { if (IsWindowVisible(hwnd)) rows.Add(Row(hwnd)); return true; }, IntPtr.Zero);
        return rows.ToArray();
    }

    public static IntPtr TopByTitle(string contains)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows(delegate(IntPtr hwnd, IntPtr l)
        {
            if (found == IntPtr.Zero && IsWindowVisible(hwnd) && TextOf(hwnd).IndexOf(contains, StringComparison.OrdinalIgnoreCase) >= 0) found = hwnd;
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static IntPtr ByClass(string cls) { return FindWindow(cls, null); }

    public static bool Visible(IntPtr hwnd) { return hwnd != IntPtr.Zero && IsWindowVisible(hwnd); }

    public static bool OverlayVisible() { return Visible(FindWindow("PithGhostText", null)); }

    public static uint PidOf(IntPtr hwnd) { uint pid; GetWindowThreadProcessId(hwnd, out pid); return pid; }

    public static bool Hung(IntPtr hwnd) { return IsHungAppWindow(hwnd); }

    public static string[] Children(IntPtr parent)
    {
        List<string> rows = new List<string>();
        EnumChildWindows(parent, delegate(IntPtr hwnd, IntPtr l) { rows.Add(Row(hwnd)); return true; }, IntPtr.Zero);
        return rows.ToArray();
    }

    public static string FocusedText()
    {
        GUITHREADINFO info = new GUITHREADINFO();
        info.size = Marshal.SizeOf(typeof(GUITHREADINFO));
        if (!GetGUIThreadInfo(0, ref info) || info.focus == IntPtr.Zero) return null;
        StringBuilder text = new StringBuilder(FocusedTextChars);
        IntPtr result;
        if (SendMessageTimeoutText(info.focus, WM_GETTEXT, (IntPtr)FocusedTextChars, text, SMTO_ABORTIFHUNG, HungMs, out result) == IntPtr.Zero) return null;
        return text.ToString();
    }

    public static bool Close(IntPtr hwnd) { return PostMessage(hwnd, WM_CLOSE, IntPtr.Zero, IntPtr.Zero); }

    public static long Click(IntPtr control)
    {
        IntPtr result;
        return Timed(control, BM_CLICK, out result);
    }

    public static int Checked(IntPtr control)
    {
        IntPtr result;
        return Timed(control, BM_GETCHECK, out result) < 0 ? -1 : (int)result;
    }

    static long Timed(IntPtr control, uint message, out IntPtr result)
    {
        DateTime started = DateTime.UtcNow;
        IntPtr sent = SendMessageTimeout(control, message, IntPtr.Zero, IntPtr.Zero, SMTO_ABORTIFHUNG, HungMs, out result);
        if (sent == IntPtr.Zero) return -1;
        return (long)(DateTime.UtcNow - started).TotalMilliseconds;
    }

    public static void CenterClick(IntPtr hwnd)
    {
        RECT r;
        GetWindowRect(hwnd, out r);
        Click((r.Left + r.Right) / 2, (r.Top + r.Bottom) / 2, false);
    }

    public static void Click(int x, int y, bool right)
    {
        SetCursorPos(x, y);
        Thread.Sleep(80);
        Send(Mouse(right ? MOUSEEVENTF_RIGHTDOWN : MOUSEEVENTF_LEFTDOWN), Mouse(right ? MOUSEEVENTF_RIGHTUP : MOUSEEVENTF_LEFTUP));
    }

    public static int[] Bounds(IntPtr hwnd)
    {
        RECT r;
        GetWindowRect(hwnd, out r);
        return new int[] { r.Left, r.Top, r.Right, r.Bottom };
    }

    public static void Focus(IntPtr hwnd, bool maximize)
    {
        if (maximize) ShowWindow(hwnd, SW_MAXIMIZE); else ShowWindow(hwnd, SW_RESTORE);
        Press(VK_MENU);
        SetForegroundWindow(hwnd);
    }

    static INPUT Key(ushort vk, ushort scan, uint flags)
    {
        INPUT input = new INPUT();
        input.type = INPUT_KEYBOARD;
        input.u.ki.vk = vk;
        input.u.ki.scan = scan;
        input.u.ki.flags = flags;
        return input;
    }

    static INPUT Mouse(uint flags)
    {
        INPUT input = new INPUT();
        input.type = INPUT_MOUSE;
        input.u.mi.dwFlags = flags;
        return input;
    }

    static void Send(params INPUT[] inputs)
    {
        SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(INPUT)));
    }

    public static void Press(ushort vk) { Send(Key(vk, 0, 0), Key(vk, 0, KEYEVENTF_KEYUP)); }

    public static void Chord(ushort modifier, ushort vk)
    {
        Send(Key(modifier, 0, 0), Key(vk, 0, 0), Key(vk, 0, KEYEVENTF_KEYUP), Key(modifier, 0, KEYEVENTF_KEYUP));
    }

    public static void TypeText(string text)
    {
        foreach (char c in text)
        {
            Send(Key(0, c, KEYEVENTF_UNICODE), Key(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            Thread.Sleep(KeyGapMs);
        }
    }

    public static void ShotWindow(IntPtr hwnd, string path)
    {
        RECT r;
        GetWindowRect(hwnd, out r);
        int w = Math.Max(1, r.Right - r.Left), h = Math.Max(1, r.Bottom - r.Top);
        using (Bitmap bitmap = new Bitmap(w, h))
        {
            using (Graphics g = Graphics.FromImage(bitmap))
            {
                IntPtr dc = g.GetHdc();
                PrintWindow(hwnd, dc, PW_RENDERFULLCONTENT);
                g.ReleaseHdc(dc);
            }
            bitmap.Save(path, ImageFormat.Png);
        }
    }

    public static void ShotScreen(string path)
    {
        int w = GetSystemMetrics(SM_CXSCREEN), h = GetSystemMetrics(SM_CYSCREEN);
        using (Bitmap bitmap = new Bitmap(w, h))
        {
            using (Graphics g = Graphics.FromImage(bitmap)) g.CopyFromScreen(0, 0, 0, 0, bitmap.Size);
            bitmap.Save(path, ImageFormat.Png);
        }
    }

    static IntPtr LimitedToken()
    {
        IntPtr current, limited, sid;
        if (!OpenProcessToken(GetCurrentProcess(), TOKEN_ACCESS, out current)) throw new Exception("open token " + Marshal.GetLastWin32Error());
        if (!CreateRestrictedToken(current, DISABLE_MAX_PRIVILEGE | LUA_TOKEN, 0, IntPtr.Zero, 0, IntPtr.Zero, 0, IntPtr.Zero, out limited)) throw new Exception("restrict token " + Marshal.GetLastWin32Error());
        CloseHandle(current);
        if (!ConvertStringSidToSid("S-1-16-" + MediumIntegrityRid, out sid)) throw new Exception("integrity sid " + Marshal.GetLastWin32Error());
        TOKEN_MANDATORY_LABEL label = new TOKEN_MANDATORY_LABEL();
        label.Label.Sid = sid;
        label.Label.Attributes = SE_GROUP_INTEGRITY;
        int size = Marshal.SizeOf(typeof(TOKEN_MANDATORY_LABEL));
        IntPtr buffer = Marshal.AllocHGlobal(size);
        Marshal.StructureToPtr(label, buffer, false);
        bool set = SetTokenInformation(limited, TokenIntegrityLevel, buffer, size);
        int error = Marshal.GetLastWin32Error();
        Marshal.FreeHGlobal(buffer);
        LocalFree(sid);
        if (!set) throw new Exception("integrity label " + error);
        return limited;
    }

    static PROCESS_INFORMATION Spawn(string exe, string args, string dir)
    {
        IntPtr token = LimitedToken();
        STARTUPINFO startup = new STARTUPINFO();
        startup.cb = Marshal.SizeOf(typeof(STARTUPINFO));
        startup.desktop = @"winsta0\default";
        PROCESS_INFORMATION info;
        StringBuilder command = new StringBuilder("\"" + exe + "\" " + args);
        bool made = CreateProcessWithTokenW(token, LOGON_WITH_PROFILE, null, command, 0, IntPtr.Zero, dir, ref startup, out info);
        int error = Marshal.GetLastWin32Error();
        CloseHandle(token);
        if (!made) throw new Exception("create process " + error);
        return info;
    }

    public static uint StartLimited(string exe, string args, string dir)
    {
        PROCESS_INFORMATION info = Spawn(exe, args, dir);
        CloseHandle(info.hThread);
        CloseHandle(info.hProcess);
        return info.pid;
    }

    public static long RunLimited(string exe, string args, string dir, int timeoutMs)
    {
        PROCESS_INFORMATION info = Spawn(exe, args, dir);
        CloseHandle(info.hThread);
        uint waited = WaitForSingleObject(info.hProcess, (uint)timeoutMs);
        uint code = 0;
        GetExitCodeProcess(info.hProcess, out code);
        CloseHandle(info.hProcess);
        return waited == WAIT_TIMEOUT ? -1L : (long)code;
    }
}
