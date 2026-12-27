// Tern 창 위에서 누른 오른쪽 드래그를 잡아 stdout에 한 줄씩 쓴다. window.luau가 띄우고, stdin이 닫히면 끝난다.
//   ready       맡은 창을 찾았다
//   size W H    창 안쪽 크기. down 바로 앞에 보낸다
//   down X Y    제스처가 시작된 지점. step 이상 움직였을 때 처음 보낸다
//   move X Y    지나간 지점
//   up          버튼을 놓았다
//   cancel      버튼을 놓았는지 알 수 없어 그만둔다
// 좌표는 Tern 화면의 CSS px이다. step 미만으로 움직였으면 제스처가 아니므로 우클릭을 그대로 돌려보낸다.
using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

static class Gesture
{
    const int LowLevelMouse = 14, MouseMove = 0x200, RightDown = 0x204, RightUp = 0x205;
    const uint RootWindow = 2, SendRightDown = 0x08, SendRightUp = 0x10;
    const int MinSampleDistance = 4;

    static readonly UIntPtr Replayed = new UIntPtr(0x7E3A); // 훅은 우리가 넣은 입력도 다시 받는다. 돌려보낸 우클릭을 이 값으로 알아본다
    static readonly HookProc OnMouseProc = OnMouse; // 훅이 살아 있는 동안 GC가 치우지 못하게 붙잡는다

    static IntPtr window, hook, frontAtPress;
    static int step;
    static bool held;
    static bool drawing;
    static Point start, last;

    static void Main(string[] args)
    {
        step = int.Parse(args[0]);
        SetProcessDpiAwarenessContext(new IntPtr(-4)); // 모니터마다 배율이 달라도 실제 픽셀 좌표를 받는다

        Thread parentWatch = new Thread(ExitWhenParentGone);
        parentWatch.IsBackground = true;
        parentWatch.Start();

        System.Windows.Forms.Timer timer = new System.Windows.Forms.Timer();
        timer.Interval = 100;
        timer.Tick += delegate { FollowWindow(); };
        timer.Start();
        Application.Run();
    }

    static void ExitWhenParentGone()
    {
        while (Console.In.Read() >= 0) { }
        Environment.Exit(0);
    }

    // 맡은 창이 맨 앞이거나 마우스가 그 위에 있을 때만 훅을 건다. 그 밖에는 다른 앱의 마우스에 관여하지 않는다.
    static void FollowWindow()
    {
        if (window == IntPtr.Zero)
        {
            window = FindWindow(null, "tern-gestures-" + Process.GetCurrentProcess().Id);
            if (window != IntPtr.Zero) Console.WriteLine("ready");
            return;
        }
        IntPtr front = GetForegroundWindow();
        if (held && front != frontAtPress) Cancel();
        ScreenPoint cursor;
        GetCursorPos(out cursor);
        bool needed = held || front == window || IsOurs(cursor);
        if (needed && hook == IntPtr.Zero)
        {
            hook = SetWindowsHookEx(LowLevelMouse, OnMouseProc, GetModuleHandle(null), 0);
            if (hook == IntPtr.Zero)
            {
                Console.Error.WriteLine("SetWindowsHookEx failed: " + Marshal.GetLastWin32Error());
                Environment.Exit(1);
            }
        }
        else if (!needed && hook != IntPtr.Zero)
        {
            UnhookWindowsHookEx(hook);
            hook = IntPtr.Zero;
        }
    }

    // 긋는 중에 잠금 화면이나 권한 확인 창이 뜨면 버튼을 놓은 신호가 훅에 오지 않는다. 그대로 두면 다른 앱의 우클릭을 삼킨다.
    static void Cancel()
    {
        if (drawing) Console.WriteLine("cancel");
        held = drawing = false;
    }

    static IntPtr OnMouse(int code, IntPtr message, ref MouseInfo mouse)
    {
        if (code >= 0 && mouse.ExtraInfo != Replayed && TrySwallow((int)message, mouse.Position)) return new IntPtr(1);
        return CallNextHookEx(IntPtr.Zero, code, message, ref mouse);
    }

    static bool TrySwallow(int message, ScreenPoint position)
    {
        switch (message)
        {
            case RightDown:
                Cancel();
                if (!IsOurs(position)) return false;
                held = true;
                frontAtPress = GetForegroundWindow();
                start = last = ToCss(position);
                return true;
            case MouseMove:
                if (held) Follow(ToCss(position));
                return false;
            case RightUp:
                if (!held) return false;
                if (drawing) Console.WriteLine("up");
                else mouse_event(SendRightDown | SendRightUp, 0, 0, 0, Replayed);
                held = drawing = false;
                return true;
            default:
                return false;
        }
    }

    static void Follow(Point point)
    {
        int moved = Math.Max(Math.Abs(point.X - last.X), Math.Abs(point.Y - last.Y));
        if (moved < (drawing ? MinSampleDistance : step)) return;
        if (!drawing)
        {
            drawing = true;
            Rectangle client;
            GetClientRect(window, out client);
            Point size = Unscale(client.Width, client.Height);
            Console.WriteLine("size " + size.X + " " + size.Y);
            Console.WriteLine("down " + start.X + " " + start.Y);
        }
        last = point;
        Console.WriteLine("move " + point.X + " " + point.Y);
    }

    static bool IsOurs(ScreenPoint position)
    {
        return GetAncestor(WindowFromPoint(position), RootWindow) == window;
    }

    static Point ToCss(ScreenPoint position)
    {
        ScreenToClient(window, ref position);
        return Unscale(position.X, position.Y);
    }

    static Point Unscale(int x, int y)
    {
        double scale = GetDpiForWindow(window) / 96.0;
        return new Point((int)(x / scale), (int)(y / scale));
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ScreenPoint { public int X, Y; }

    [StructLayout(LayoutKind.Sequential)]
    struct MouseInfo { public ScreenPoint Position; public uint Data, Flags, Time; public UIntPtr ExtraInfo; }

    delegate IntPtr HookProc(int code, IntPtr message, ref MouseInfo mouse);

    [DllImport("user32.dll", SetLastError = true)]
    static extern IntPtr SetWindowsHookEx(int id, HookProc proc, IntPtr module, uint thread);
    [DllImport("user32.dll")]
    static extern bool UnhookWindowsHookEx(IntPtr hook);
    [DllImport("user32.dll")]
    static extern IntPtr CallNextHookEx(IntPtr hook, int code, IntPtr message, ref MouseInfo mouse);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr GetModuleHandle(string name);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindow(string className, string title);
    [DllImport("user32.dll")]
    static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    static extern bool GetCursorPos(out ScreenPoint point);
    [DllImport("user32.dll")]
    static extern IntPtr WindowFromPoint(ScreenPoint point);
    [DllImport("user32.dll")]
    static extern IntPtr GetAncestor(IntPtr window, uint flags);
    [DllImport("user32.dll")]
    static extern bool ScreenToClient(IntPtr window, ref ScreenPoint point);
    [DllImport("user32.dll")]
    static extern bool GetClientRect(IntPtr window, out Rectangle client); // 왼쪽·위가 늘 0이라 오른쪽·아래 값이 곧 너비·높이다
    [DllImport("user32.dll")]
    static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")]
    static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")]
    static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extraInfo);
}
