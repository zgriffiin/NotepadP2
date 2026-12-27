// The Windows calls for scripts/test-installer.ps1: windows and their buttons, and what
// Explorer does with a file.
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Win
{
    delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Each each, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr wide, StringBuilder text, uint flags, uint milliseconds, out IntPtr result);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr wide, IntPtr low);

    static string Text(IntPtr window)
    {
        var text = new StringBuilder(2048);
        IntPtr result;
        SendMessageTimeoutW(window, 0x000D /* WM_GETTEXT */, (IntPtr)text.Capacity, text, 2, 2000, out result);
        return text.ToString();
    }

    [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, uint data, IntPtr extra);

    /// Clicks the title bar with the mouse, so what is typed next goes to this window. Windows lets
    /// no program bring another one's window to the front without the user.
    public static void ClickTitleBar(IntPtr window)
    {
        Rect rect;
        GetWindowRect(window, out rect);
        SetCursorPos(rect.Left + 400, rect.Top + 15);
        mouse_event(2 /* left button down */, 0, 0, 0, IntPtr.Zero);
        mouse_event(4 /* and up */, 0, 0, 0, IntPtr.Zero);
    }

    [DllImport("ntdll.dll")] static extern int NtSuspendProcess(IntPtr process);
    [DllImport("ntdll.dll")] static extern int NtResumeProcess(IntPtr process);
    public static void Suspend(IntPtr process) { NtSuspendProcess(process); }
    public static void Resume(IntPtr process) { NtResumeProcess(process); }

    /// The visible windows whose title starts with `title`.
    public static IntPtr[] Find(string title)
    {
        var found = new List<IntPtr>();
        EnumWindows((w, _) => { if (IsWindowVisible(w) && Text(w).StartsWith(title)) found.Add(w); return true; }, IntPtr.Zero);
        return found.ToArray();
    }

    /// The visible text in a window.
    public static string[] Texts(IntPtr window)
    {
        var texts = new List<string>();
        EnumChildWindows(window, (w, _) => { var t = Text(w); if (t != "" && IsWindowVisible(w)) texts.Add(t); return true; }, IntPtr.Zero);
        return texts.ToArray();
    }

    /// Clicks the button with this text. False when the window has none that can be clicked.
    public static bool Click(IntPtr window, string button)
    {
        var clicked = false;
        EnumChildWindows(window, (w, _) =>
        {
            if (!IsWindowVisible(w) || !IsWindowEnabled(w) || Text(w).Replace("&", "") != button) return true;
            clicked = PostMessageW(w, 0x00F5 /* BM_CLICK */, IntPtr.Zero, IntPtr.Zero);
            return false;
        }, IntPtr.Zero);
        return clicked;
    }
}

public static class Shell
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct ExecuteInfo
    {
        public int Size; public uint Mask; public IntPtr Window; public string Verb, File, Parameters, Folder;
        public int Show; public IntPtr Instance, IdList; public string Class; public IntPtr ClassKey;
        public uint HotKey; public IntPtr Icon, Process;
    }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool ShellExecuteExW(ref ExecuteInfo info);

    /// Opens a file as Explorer does when the user's default for it is `progId`.
    public static void Open(string file, string progId)
    {
        var info = new ExecuteInfo { Mask = 1 /* SEE_MASK_CLASSNAME */, Verb = "open", File = file, Class = progId, Show = 1 };
        info.Size = Marshal.SizeOf(info);
        if (!ShellExecuteExW(ref info)) throw new System.ComponentModel.Win32Exception();
    }

    [ComImport, Guid("973810ae-9599-4b88-9e4d-6ee98c9552da"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IEnumAssocHandlers { [PreserveSig] int Next(uint count, out IAssocHandler handler, out uint fetched); }
    [ComImport, Guid("F04061AC-1659-4a3f-A954-775AA57FC083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAssocHandler { [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string name); }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)] static extern void SHAssocEnumHandlers(string extension, int filter, out IEnumAssocHandlers handlers);

    /// The programs in the "Open with" list of an extension, such as ".txt".
    public static string[] OpenWith(string extension)
    {
        var names = new List<string>();
        IEnumAssocHandlers handlers; IAssocHandler handler; uint fetched;
        SHAssocEnumHandlers(extension, 0, out handlers);
        // GetName fails for a Store app, which has no path.
        while (handlers.Next(1, out handler, out fetched) == 0 && fetched == 1) { string name; if (handler.GetName(out name) == 0) names.Add(name); }
        return names.ToArray();
    }
}
