// Interop for the owning PowerShell driver only. No input hooks or desktop-wide changes.
using System;
using System.Runtime.InteropServices;
using System.Drawing;
using System.Threading;
using Microsoft.Win32.SafeHandles;
using System.IO;

// The lease must survive verifier death. Only a verified normal cleanup marks
// the exact open file for deletion, without reopening a replaceable path.
public static class DesktopLeaseFile {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern SafeFileHandle CreateFileW(string file, uint access, uint share,
        IntPtr security, uint creation, uint flags, IntPtr template);
    [DllImport("kernel32.dll", SetLastError=true)]
    static extern bool SetFileInformationByHandle(SafeFileHandle handle, int kind, ref int info, uint size);

    public static FileStream Acquire(string file) {
        // GENERIC_READ | GENERIC_WRITE | DELETE, FILE_SHARE_READ, CREATE_NEW
        var handle = CreateFileW(file, 0xC0010000, 1, IntPtr.Zero, 1, 0x80, IntPtr.Zero);
        try {
            if (handle.IsInvalid) throw new System.ComponentModel.Win32Exception();
            return new FileStream(handle, FileAccess.ReadWrite);
        } catch {
            handle.Dispose();
            throw;
        }
    }

    public static void Complete(FileStream stream) {
        int delete = 1;
        // FileDispositionInfo, FILE_DISPOSITION_INFO.DeleteFile
        if (!SetFileInformationByHandle(stream.SafeFileHandle, 4, ref delete, sizeof(int)))
            throw new System.ComponentModel.Win32Exception();
    }
}

// A hung fixture can block the calling thread inside PrintWindow.
public sealed class FixtureDeadline : IDisposable {
    private readonly Timer timer;
    public volatile bool Expired;
    public string Error;

    public FixtureDeadline(System.Diagnostics.Process child, int milliseconds) {
        timer = new Timer(_ => {
            try {
                if (child.HasExited) return;
                Expired = true;
                child.Kill();
            } catch (Exception ex) { Error = ex.Message; }
        }, null, milliseconds, Timeout.Infinite);
    }

    public void Dispose() {
        if (!timer.DisposeAsync().AsTask().Wait(5000)) Error = "Timer disposal timeout";
    }
}

public static class FixtureWindow {
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int cmd);
  [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr hwnd);
  [DllImport("user32.dll")] private static extern bool AllowSetForegroundWindow(uint pid);

  // A human coordinator can only delegate to one pinned verifier process.
  // In particular, no signed-to-unsigned conversion may select ASFW_ANY.
  public static bool PermitVerifier(System.Diagnostics.Process verifier) {
    return verifier.Id > 0 && !verifier.HasExited && AllowSetForegroundWindow((uint)verifier.Id);
  }

  // Only the owner terminal -> newly shown/restored fixture transition.
  // Recheck the two identities and the input sample at the Win32 call.
  public static bool ActivateFixture(IntPtr terminal, uint terminalPid, IntPtr target,
                                    uint childPid, uint stamp, string size) {
    uint source = 0, destination = 0;
    var info = new DesktopState.Info { cb = Marshal.SizeOf<DesktopState.Info>() };
    uint thread = GetWindowThreadProcessId(terminal, out source);
    return thread != 0 && source == terminalPid && terminal != target &&
           DesktopState.GetGUIThreadInfo(thread, ref info) && info.active == terminal &&
           info.menu == IntPtr.Zero && info.move == IntPtr.Zero && info.capture == IntPtr.Zero &&
           IsWindowVisible(target) && !IsIconic(target) && Size(target) == size &&
           GetDpiForWindow(target) == 120 &&
           GetWindowThreadProcessId(target, out destination) != 0 && destination == childPid &&
           stamp != 0 && DesktopState.LastInput() == stamp &&
           DesktopState.GetForegroundWindow() == terminal && SetForegroundWindow(target);
  }
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowDpiAwarenessContext(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern IntPtr GetDpiAwarenessContextForProcess(IntPtr process);
  [DllImport("user32.dll")] public static extern bool AreDpiAwarenessContextsEqual(IntPtr a,IntPtr b);
  [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr hwnd,IntPtr dc);
  [DllImport("gdi32.dll")] public static extern int GetDeviceCaps(IntPtr dc, int index);
  [DllImport("kernel32.dll")] public static extern uint GetActiveProcessorCount(ushort group);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr order,int x,int y,int w,int height,uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd,out RECT rect);
  public static bool Resize(IntPtr hwnd,int dx,int dy=0){
    RECT r;
    return GetWindowRect(hwnd,out r) && SetWindowPos(hwnd,IntPtr.Zero,0,0,r.right-r.left+dx,r.bottom-r.top+dy,22);
  }
  public static string Context(IntPtr c){for(int i=-1;i>=-5;i--){if(AreDpiAwarenessContextsEqual(c,(IntPtr)i))return i.ToString();}return "unknown";}

  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr value);
  public static string Size(IntPtr hwnd){
    RECT rect;if(!GetClientRect(hwnd,out rect))throw new Exception("GetClientRect");return rect.right+"x"+rect.bottom;
  }
  [DllImport("user32.dll",SetLastError=true)] public static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll")] private static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
  private static extern int GetWindowTextW(IntPtr hwnd, System.Text.StringBuilder text, int size);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
  private static extern int GetClassNameW(IntPtr hwnd, System.Text.StringBuilder text, int size);

  // Query the bound window itself. Never return a potentially private caption.
  public static string IdentityError(IntPtr hwnd) {
    if (!IsWindowVisible(hwnd)) return "not visible";
    if (GetAncestor(hwnd, 3) != hwnd) return "not an unowned root"; // GA_ROOTOWNER
    var text = new System.Text.StringBuilder(128);
    if (GetWindowTextW(hwnd, text, text.Capacity) <= 0 || text.ToString() != "F1tExt R")
        return "caption changed";
    text.Clear();
    if (GetClassNameW(hwnd, text, text.Capacity) <= 0 || text.ToString() != "Window Class")
        return "unexpected winit class";
    return "";
  }
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd,out RECT rect);
  [StructLayout(LayoutKind.Sequential)] public struct RECT {public int left,top,right,bottom;}
}

public static class DesktopState {
 [StructLayout(LayoutKind.Sequential)] public struct Info {public int cb,flags;public IntPtr active,focus,capture,menu,move,caret; public Rectangle rect;}
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int l,t,r,b;}
 [StructLayout(LayoutKind.Sequential)] public struct Monitor {public int cb; public Rect bounds,work;public uint flags;}
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point pt);
 [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point pt);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [StructLayout(LayoutKind.Sequential)] public struct Last {public uint cb,stamp;}
 [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref Last info);
 [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint flags,bool inherit,uint access);
 [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
 public static bool Interactive(){
    var desktop=OpenInputDesktop(0,false,1);
    return desktop!=IntPtr.Zero && CloseDesktop(desktop);
 }
 public static uint LastInput(){
    Last info=new Last{cb=(uint)Marshal.SizeOf<Last>()};
    if(!GetLastInputInfo(ref info))throw new Exception("idle check");
    return info.stamp;
 }
 public static bool Quiet(uint stamp,long ticks){
    long elapsed=(long)(uint)ticks-stamp;
    return stamp!=0 && elapsed>=10000 && elapsed<int.MaxValue;
 }
 [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint th,ref Info info);
 [DllImport("user32.dll")] public static extern IntPtr MonitorFromWindow(IntPtr h,int flags);
 [DllImport("user32.dll")] public static extern bool GetMonitorInfoW(IntPtr mon,ref Monitor m);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect rect);
 public static string Check(IntPtr h,uint thread,int x,int y,bool require) {
    var m=new Monitor{cb=Marshal.SizeOf<Monitor>()};
    var f=new Info{cb=Marshal.SizeOf<Info>()};
    var origin=new Point(0,0);
    if(!GetMonitorInfoW(MonitorFromWindow(h,2),ref m)||!GetGUIThreadInfo(thread,ref f)||!ClientToScreen(h,ref origin))throw new Exception("geometry");
    if(!FixtureWindow.IsIconic(h) && (f.focus!=h || f.active!=h || GetForegroundWindow()!=h))
        throw new Exception("BLOCKED fixture lost keyboard focus or activation");
    var pt=new Point(origin.X+x,origin.Y+y);
    bool visible=m.work.l<=pt.X && m.work.r>pt.X && m.work.t<=pt.Y && m.work.b>pt.Y && WindowFromPoint(pt)==h;
    string text="origin="+origin.X+","+origin.Y+" work="+m.work.l+","+m.work.t+","+m.work.r+","+m.work.b+" bounds="+m.bounds.l+","+m.bounds.t+","+m.bounds.r+","+m.bounds.b+" screen="+pt.X+","+pt.Y+" visible="+visible+" foreground="+(GetForegroundWindow()==h)+" focus="+(f.focus==h)+" active="+(f.active==h);
    if(require && !visible) throw new Exception("BLOCKED hidden or obstructed target "+text);
    return text;
 }
}
