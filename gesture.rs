// Tern 창 위에서 누른 오른쪽 드래그와, 누른 채 굴린 휠을 잡아 stdout에 한 줄씩 쓴다. window.luau가 띄우고, stdin이 닫히면 끝난다.
//   ready       맡은 창을 찾았다
//   size W H    창 안쪽 크기. down 바로 앞에 보낸다
//   down X Y    제스처가 시작된 지점. step 이상 움직였을 때 처음 보낸다
//   move X Y    지나간 지점
//   up          버튼을 놓았다
//   cancel      그리던 제스처를 그만둔다. 버튼을 놓았는지 알 수 없거나, 긋다가 휠을 굴렸다
//   wheel up    오른쪽 버튼을 누른 채 휠을 위로 한 칸 굴렸다. 아래로 굴리면 wheel down이다
// 좌표는 Tern 화면의 CSS px이다. step 미만으로 움직였으면 제스처가 아니므로 오른쪽 클릭을 그대로 돌려보낸다.
// 휠을 굴린 누름은 휠 동작으로 끝난다. 놓아도 오른쪽 클릭을 돌려보내지 않고 up도 보내지 않는다.
// 판단은 모두 Gesture가 하고, mod os는 운영체제를 부르기만 한다. 윈도우는 build.cmd, 맥은 build.sh로 만든다.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::cell::RefCell;
use std::io::{self, Write};
use std::time::Duration;
use std::{env, mem, process, thread};

const MIN_SAMPLE_DISTANCE: f64 = 4.0;
/// 맡을 창을 찾고, 누르는 중에 놓은 신호를 놓쳤는지 살피는 간격.
const TICK: Duration = Duration::from_millis(100);
/// 휠 한 칸. 윈도우가 쓰는 값(WHEEL_DELTA)이고 맥의 값도 여기에 맞춘다. 정밀 휠은 이보다 작은 값을 여러 번 보낸다.
const NOTCH: i32 = 120;

type Point = (f64, f64);

/// 맡은 창의 안쪽이 화면에서 차지하는 자리.
struct Frame {
    origin: Point,
    /// CSS 1px이 화면 좌표로 얼마인가.
    scale: f64,
    css_size: Point,
}

impl Frame {
    fn to_css(&self, at: Point) -> Point {
        ((at.0 - self.origin.0) / self.scale, (at.1 - self.origin.1) / self.scale)
    }
}

trait Window {
    /// 이 자리에서 맨 위에 있는 창이 맡은 창이면 그 자리를 준다.
    fn frame_under(&self, at: Point) -> Option<Frame>;
    /// 지금 맨 앞에 있는 창이나 앱. 바뀌었는지만 본다.
    fn front(&self) -> isize;
    /// 오른쪽 버튼이 지금 실제로 눌려 있는가. 조금이라도 의심스러우면 false다.
    fn is_button_held(&mut self) -> bool;
    /// 휠 신호를 받기 시작하거나 그만둔다. 처음에는 받지 않는다.
    fn listen_to_wheel(&mut self, is_on: bool);
}

#[derive(Clone, Copy, PartialEq)]
enum Mouse {
    Down,
    Move,
    Up,
    /// 세로로 굴린 양. 위가 양수다. 가로로 굴렸거나 관성으로 도는 중이면 0이다.
    Wheel(i32),
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Pass,
    Swallow,
    /// 제스처가 아니었다. 삼켜 둔 오른쪽 클릭을 돌려준다.
    ReturnClick,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Pressed,
    Drawing,
    /// 휠을 굴렸다. 아직 한 칸이 되지 않은 양을 모은다.
    Rolling(i32),
}

struct Stroke {
    frame: Frame,
    front: isize,
    start: Point,
    last: Point,
    phase: Phase,
    /// 누르고 있는지 의심한 적이 있다. 다시 눌린 것처럼 보여도 이 누름으로는 휠을 막지 않는다.
    is_doubted: bool,
}

struct Gesture<W, O> {
    window: W,
    out: O,
    step: f64,
    stroke: Option<Stroke>,
}

impl<W: Window, O: Write> Gesture<W, O> {
    fn on_mouse(&mut self, mouse: Mouse, at: Point) -> Verdict {
        match mouse {
            Mouse::Down => {
                self.cancel();
                let Some(frame) = self.window.frame_under(at) else { return Verdict::Pass };
                let start = frame.to_css(at);
                let front = self.window.front();
                self.set_stroke(Some(Stroke { frame, front, start, last: start, phase: Phase::Pressed, is_doubted: false }));
                Verdict::Swallow
            }
            Mouse::Move => {
                let Some(stroke) = &mut self.stroke else { return Verdict::Pass };
                let at = stroke.frame.to_css(at);
                let moved = (at.0 - stroke.last.0).abs().max((at.1 - stroke.last.1).abs());
                let needed = match stroke.phase {
                    Phase::Pressed => self.step,
                    Phase::Drawing => MIN_SAMPLE_DISTANCE,
                    Phase::Rolling(_) => return Verdict::Swallow,
                };
                if moved >= needed {
                    if stroke.phase == Phase::Pressed {
                        stroke.phase = Phase::Drawing;
                        say(&mut self.out, "size", stroke.frame.css_size);
                        say(&mut self.out, "down", stroke.start);
                    }
                    stroke.last = at;
                    say(&mut self.out, "move", at);
                }
                Verdict::Swallow
            }
            Mouse::Up => match self.set_stroke(None).map(|stroke| stroke.phase) {
                None => Verdict::Pass,
                Some(Phase::Pressed) => Verdict::ReturnClick,
                Some(Phase::Drawing) => {
                    writeln!(self.out, "up").unwrap();
                    Verdict::Swallow
                }
                Some(Phase::Rolling(_)) => Verdict::Swallow,
            },
            Mouse::Wheel(amount) => {
                // 놓은 신호를 놓쳤을 수 있어 기억해 둔 누름만 믿지 않는다. 의심스러우면 휠을 원래 앱에 넘기고 누름을 푼다.
                self.check_press();
                let Some(stroke) = &mut self.stroke else { return Verdict::Pass };
                if stroke.is_doubted {
                    self.cancel();
                    return Verdict::Pass;
                }
                if amount == 0 {
                    return Verdict::Pass;
                }
                let gathered = match stroke.phase {
                    Phase::Pressed => 0,
                    Phase::Drawing => {
                        writeln!(self.out, "cancel").unwrap();
                        0
                    }
                    // 방향을 바꾸면 남은 양을 버린다. 그러지 않으면 되돌린 첫 칸에 탭이 넘어가지 않는다.
                    Phase::Rolling(rest) if rest.signum() == -amount.signum() => 0,
                    Phase::Rolling(rest) => rest,
                } + amount;
                for _ in 0..(gathered / NOTCH).abs() {
                    writeln!(self.out, "wheel {}", if amount > 0 { "up" } else { "down" }).unwrap();
                }
                stroke.phase = Phase::Rolling(gathered % NOTCH);
                Verdict::Swallow
            }
        }
    }

    /// 놓은 신호를 놓쳤는지 TICK마다, 그리고 휠을 막기 직전에 살핀다. 긋는 중에 잠금 화면이나 권한 확인 창이 뜨면 그 신호가 오지 않는다.
    fn check_press(&mut self) {
        let is_held = self.window.is_button_held();
        let Some(stroke) = &mut self.stroke else { return };
        if stroke.front != self.window.front() {
            self.cancel(); // 그대로 두면 다른 앱의 오른쪽 클릭을 삼킨다
        } else {
            // 놓은 신호가 아직 오는 중일 수 있어 제스처는 그대로 두고 휠만 놓는다
            stroke.is_doubted |= !is_held;
            self.window.listen_to_wheel(!stroke.is_doubted);
        }
    }

    /// 맥의 휠 탭이 받은 것. None이면 맥이 탭을 끊은 것이고, 그때도 아직 누르고 있을 때만 다시 받는다.
    #[cfg(any(target_os = "macos", test))]
    fn on_wheel_tap(&mut self, scroll: Option<Scroll>) -> Verdict {
        let Some(scroll) = scroll else {
            self.check_press();
            return Verdict::Swallow; // 넘길 휠이 없다
        };
        self.on_mouse(Mouse::Wheel(scroll.amount()), (0.0, 0.0)) // 휠은 자리를 보지 않는다
    }

    fn cancel(&mut self) {
        if self.set_stroke(None).is_some_and(|stroke| stroke.phase == Phase::Drawing) {
            writeln!(self.out, "cancel").unwrap();
        }
    }

    /// 누름은 여기서만 바꾼다. 휠을 받는 것도 함께 바뀐다.
    fn set_stroke(&mut self, stroke: Option<Stroke>) -> Option<Stroke> {
        let is_held = stroke.is_some() && self.window.is_button_held();
        self.window.listen_to_wheel(is_held);
        mem::replace(&mut self.stroke, stroke)
    }
}

/// 맥의 스크롤 신호에서 읽은 값.
#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
struct Scroll {
    /// 칸이 있는 휠이 굴린 줄. 빨리 굴릴수록 커지고 천천히 굴리면 1보다 작다.
    lines: f64,
    /// 트랙패드와 매직 마우스가 굴린 px.
    px: i64,
    is_continuous: bool,
    /// 손을 뗀 뒤 관성으로 도는 중이다.
    is_momentum: bool,
    /// "자연스러운 스크롤"을 켜서 맥이 방향을 뒤집어 보냈다.
    is_inverted: bool,
}

#[cfg(any(target_os = "macos", test))]
impl Scroll {
    /// 손이 세로로 굴린 양.
    fn amount(&self) -> i32 {
        /// 트랙패드와 매직 마우스는 칸 없이 px로 굴린다. 이만큼(세 줄)을 한 칸으로 친다.
        // ponytail: 어림값이다. 진짜 기기로 굴려 보고 탭이 너무 빨리 넘어가면 키운다.
        const PX_PER_NOTCH: i64 = 30;
        let amount = if self.is_momentum {
            0
        } else if self.is_continuous {
            (self.px * NOTCH as i64 / PX_PER_NOTCH) as i32
        } else if self.lines == 0.0 {
            0
        } else {
            NOTCH * self.lines.signum() as i32 // 한 칸에 신호가 하나 와서 방향만 쓴다
        };
        if self.is_inverted { -amount } else { amount }
    }
}

/// 휠 탭을 켜거나 끈다. 탭은 켜진 채로 만들어지므로 처음 켤 때까지 만들지 않는다.
#[cfg(any(target_os = "macos", test))]
fn switch_tap<T>(tap: &mut Option<T>, is_on: bool, start: impl FnOnce() -> T, enable: impl FnOnce(&T, bool)) {
    match tap {
        Some(tap) => enable(tap, is_on),
        None if is_on => *tap = Some(start()),
        None => {}
    }
}

fn say(out: &mut impl Write, kind: &str, (x, y): Point) {
    writeln!(out, "{kind} {} {}", x as i32, y as i32).unwrap();
}

type Live = Gesture<os::Tern, io::Stdout>;

// 운영체제가 부르는 함수에는 값을 넘길 수 없어 여기에 둔다. 모두 메인 스레드에서 불린다.
thread_local!(static GESTURE: RefCell<Option<Live>> = const { RefCell::new(None) });

fn with_gesture<T>(act: impl FnOnce(&mut Live) -> T) -> T {
    GESTURE.with_borrow_mut(|gesture| act(gesture.as_mut().unwrap()))
}

/// window.luau가 창을 찾으라고 잠깐 바꿔 두는 제목.
fn marker() -> String {
    format!("tern-gestures-{}", process::id())
}

fn main() {
    let step = env::args().nth(1).expect("거리 기준(px)이 없다").parse().expect("거리 기준은 숫자다");
    thread::spawn(|| {
        let _ = io::copy(&mut io::stdin(), &mut io::sink());
        process::exit(0)
    });
    GESTURE.set(Some(Gesture { window: os::Tern::default(), out: io::stdout(), step, stroke: None }));
    os::run();
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::ptr::{null, null_mut};
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, mouse_event};
    use windows_sys::Win32::UI::Input::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const RETURN_CLICK: u32 = WM_APP;
    const RETURNED: usize = 0x7E3A; // 훅은 우리가 넣은 입력도 다시 받는다. 돌려보낸 클릭을 이 값으로 알아본다
    /// 보조 프로그램이 이보다 오래 멈췄으면 그사이 쌓인 버튼 신호가 넘쳐 사라졌을 수 있다. 평소에는 TICK마다 읽는다.
    const STALL: Duration = Duration::from_millis(300);

    /// 진짜 마우스를 읽는 곳. 시험은 여기만 바꿔 끼우고 나머지는 실제 코드를 그대로 지난다.
    pub struct Device {
        /// 쌓인 원시 입력을 꺼내 앞에서부터 채우고 개수를 준다. 실패하면 u32::MAX다.
        pub read: fn(&mut [RAWINPUT]) -> u32,
        pub pointer: fn() -> Point,
        pub is_swapped: fn() -> bool,
        pub is_connected: fn(HANDLE) -> bool,
    }

    impl Default for Device {
        fn default() -> Self {
            Device {
                read: |inputs| {
                    let mut size = size_of_val(inputs) as u32;
                    unsafe { GetRawInputBuffer(inputs.as_mut_ptr(), &mut size, size_of::<RAWINPUTHEADER>() as u32) }
                },
                pointer: || {
                    let mut at = POINT::default();
                    unsafe { GetCursorPos(&mut at) };
                    (at.x.into(), at.y.into())
                },
                is_swapped: || unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0,
                // 장치를 뽑았다는 알림(RIDEV_DEVNOTIFY)은 GetRawInputBuffer가 버튼과 함께 꺼내 버려서 쓰지 못한다. 직접 묻는다.
                is_connected: |device| unsafe { GetRawInputDeviceInfoW(device, RIDI_DEVICEINFO, null_mut(), &mut 0) } != u32::MAX,
            }
        }
    }

    #[derive(Default)]
    pub struct Tern {
        handle: HWND,
        hook: HHOOK,
        raw_target: HWND,
        pub device: Device,
        /// 오른쪽 버튼을 누르고 있는 마우스. 의심스러우면 비우고, 다시 누를 때까지 채우지 않는다.
        held_by: Option<HANDLE>,
        pub read_at: Option<Instant>,
        /// 훅이 마지막으로 본 자리.
        hooked_at: Point,
        /// 지난번 살핀 포인터 자리.
        cursor: Point,
    }

    impl Tern {
        /// 훅이 막은 누름은 윈도우의 버튼 상태(GetAsyncKeyState)에 남지 않는다. 훅이 막거나 놓쳐도 들어오는 원시 입력으로 실제 버튼을 안다.
        /// 훅을 건 동안만 받는다.
        pub fn listen_to_button(&mut self, is_on: bool) {
            const MOUSE: (u16, u16) = (1, 2); // HID 용도 번호. 키보드는 받지 않는다
            self.held_by = None; // 받지 않는 동안 바뀌었을 수 있다
            unsafe {
                if self.raw_target.is_null() {
                    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
                    self.raw_target = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null());
                }
                let (flags, target) = if is_on { (RIDEV_INPUTSINK, self.raw_target) } else { (RIDEV_REMOVE, null_mut()) };
                let mouse = RAWINPUTDEVICE { usUsagePage: MOUSE.0, usUsage: MOUSE.1, dwFlags: flags, hwndTarget: target };
                let is_done = RegisterRawInputDevices(&mouse, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0;
                assert!(is_done, "RegisterRawInputDevices failed: {}", io::Error::last_os_error());
            }
        }

        /// 훅이 신호를 받을 때마다 부른다. 새 자리를 적기 전에 살펴야, 훅이 모르게 움직였다가 돌아온 포인터를 놓치지 않는다.
        fn on_hooked(&mut self, at: Point) {
            self.look();
            self.hooked_at = at;
        }

        /// 실제 버튼과 포인터를 읽고, 의심스러우면 누르고 있지 않은 것으로 친다.
        /// 훅 안에서 불러도 다른 메시지를 처리하지 않는다. 누르지 않는 동안에도 읽어야 원시 입력이 쌓이지 않는다.
        fn look(&mut self) {
            let was_stalled = self.read_at.replace(Instant::now()).is_some_and(|read_at| read_at.elapsed() > STALL);
            // 원시 입력은 왼손잡이용으로 버튼을 바꿔 두어도 바꾸기 전 버튼으로 온다
            let (down, up) = if (self.device.is_swapped)() {
                (RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP)
            } else {
                (RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP)
            };
            let mut inputs = [RAWINPUT::default(); 64];
            let is_read = loop {
                let count = (self.device.read)(&mut inputs);
                if count == 0 || count == u32::MAX {
                    break count == 0;
                }
                for input in &inputs[..count as usize] {
                    let changed = u32::from(unsafe { input.data.mouse.Anonymous.Anonymous.usButtonFlags });
                    if changed & up != 0 {
                        self.held_by = None;
                    } else if changed & down != 0 {
                        self.held_by = Some(input.header.hDevice);
                    }
                }
            };
            // 훅이 모르는 새 포인터가 움직였으면 놓은 신호도 놓쳤을 수 있다. 관리자 권한으로 띄운 창 위에서는 신호가 오지 않는다.
            // 포인터는 훅이 끝난 뒤에 움직이므로, 훅이 본 자리에 있거나 아직 지난번 자리에 있어야 한다.
            let cursor = (self.device.pointer)();
            let is_explained = cursor == self.cursor || cursor == self.hooked_at || cursor == on_screen(self.hooked_at);
            self.cursor = cursor;
            if was_stalled || !is_read || !is_explained {
                self.held_by = None;
            }
        }

        /// 누르고 있던 마우스가 뽑혔다. 놓은 신호는 오지 않는다.
        fn is_unplugged(&self) -> bool {
            // 프로그램이 넣은 입력에는 장치가 없다
            self.held_by.is_some_and(|device| !device.is_null() && !(self.device.is_connected)(device))
        }
    }

    /// 화면 끝에서 더 밀면 훅은 화면 밖의 자리를 받고, 포인터는 가장 가까운 화면의 끝에 멈춘다.
    pub fn on_screen(at: Point) -> Point {
        let at = POINT { x: at.0 as i32, y: at.1 as i32 };
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info) };
        let RECT { left, top, right, bottom } = info.rcMonitor;
        (at.x.min(right - 1).max(left).into(), at.y.min(bottom - 1).max(top).into())
    }

    impl Window for Tern {
        fn frame_under(&self, at: Point) -> Option<Frame> {
            let at = POINT { x: at.0 as i32, y: at.1 as i32 };
            if unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) } != self.handle {
                return None;
            }
            let mut origin = POINT::default();
            let mut client = RECT::default(); // 왼쪽·위가 늘 0이라 오른쪽·아래 값이 곧 너비·높이다
            let dpi = unsafe {
                ClientToScreen(self.handle, &mut origin);
                GetClientRect(self.handle, &mut client);
                GetDpiForWindow(self.handle)
            };
            let scale = dpi as f64 / 96.0;
            Some(Frame {
                origin: (origin.x.into(), origin.y.into()),
                scale,
                css_size: (client.right as f64 / scale, client.bottom as f64 / scale),
            })
        }

        fn front(&self) -> isize {
            unsafe { GetForegroundWindow() as isize }
        }

        fn is_button_held(&mut self) -> bool {
            self.look();
            self.held_by.is_some() && !self.is_unplugged()
        }

        // 마우스 훅은 신호를 골라 받지 못한다. 누르지 않은 휠은 on_mouse가 바로 넘긴다.
        fn listen_to_wheel(&mut self, _is_on: bool) {}
    }

    pub fn run() {
        let mut message = MSG::default();
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); // 모니터마다 배율이 달라도 실제 픽셀 좌표를 받는다
            SetTimer(null_mut(), 0, TICK.as_millis() as u32, None);
            // 원시 입력(WM_INPUT)은 look이 모아서 읽으므로 꺼내지 않는다
            while GetMessageW(&mut message, null_mut(), WM_INPUT + 1, WM_APP) > 0 {
                match message.message {
                    WM_TIMER => with_gesture(follow_window),
                    RETURN_CLICK => mouse_event(MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_RIGHTUP, 0, 0, 0, RETURNED),
                    _ => {}
                }
            }
        }
    }

    // 맡은 창이 맨 앞이거나 마우스가 그 위에 있을 때만 훅을 건다. 그 밖에는 다른 앱의 마우스에 관여하지 않는다.
    fn follow_window(gesture: &mut Live) {
        if gesture.window.handle.is_null() {
            gesture.window.handle = find_window();
            if !gesture.window.handle.is_null() {
                println!("ready");
            }
            return;
        }
        check(gesture);
        let needed = gesture.stroke.is_some()
            || gesture.window.front() == gesture.window.handle as isize
            || gesture.window.frame_under(gesture.window.cursor).is_some();
        if needed == !gesture.window.hook.is_null() {
            return;
        }
        gesture.window.listen_to_button(needed);
        let hook = &mut gesture.window.hook;
        if needed {
            *hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), null_mut(), 0) };
            assert!(!hook.is_null(), "SetWindowsHookEx failed: {}", io::Error::last_os_error());
        } else {
            unsafe { UnhookWindowsHookEx(*hook) };
            *hook = null_mut();
        }
    }

    pub fn check(gesture: &mut Live) {
        gesture.check_press();
        if gesture.window.is_unplugged() {
            gesture.cancel();
        }
    }

    fn find_window() -> HWND {
        const DIALOG: u32 = 32770; // 윈도우가 대화 상자에 붙이는 클래스 번호
        let title: Vec<u16> = marker().encode_utf16().chain([0]).collect();
        let mut window = null_mut();
        loop {
            window = unsafe { FindWindowExW(null_mut(), window, null(), title.as_ptr()) };
            // Tern이 켜지면서 띄우는 대화 상자는 창 제목을 물려받아 표식까지 같다
            if window.is_null() || unsafe { GetClassLongW(window, GCW_ATOM) } != DIALOG {
                return window;
            }
        }
    }

    pub unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, info: LPARAM) -> LRESULT {
        if code >= 0
            && let MSLLHOOKSTRUCT { pt, mouseData, dwExtraInfo, .. } = unsafe { *(info as *const MSLLHOOKSTRUCT) }
            && dwExtraInfo != RETURNED
            && let Some(mouse) = match message as u32 {
                WM_RBUTTONDOWN => Some(Mouse::Down),
                WM_MOUSEMOVE => Some(Mouse::Move),
                WM_RBUTTONUP => Some(Mouse::Up),
                WM_MOUSEWHEEL => Some(Mouse::Wheel(((mouseData >> 16) as i16).into())), // 굴린 양은 위쪽 16비트에 있다
                WM_MOUSEHWHEEL => Some(Mouse::Wheel(0)),
                _ => None,
            }
        {
            let at = (pt.x.into(), pt.y.into());
            let verdict = with_gesture(|gesture| {
                gesture.window.on_hooked(at);
                gesture.on_mouse(mouse, at)
            });
            match verdict {
                Verdict::Swallow if mouse != Mouse::Move => return 1, // 움직임까지 막으면 포인터가 멈춘다
                Verdict::Swallow | Verdict::Pass => {}
                Verdict::ReturnClick => {
                    // 훅 안에서 바로 넣으면 윈도우는 훅이 끝나기를, 훅은 입력이 들어가기를 기다린다. 훅이 끝난 뒤에 넣는다.
                    unsafe { PostThreadMessageW(GetCurrentThreadId(), RETURN_CLICK, 0, 0) };
                    return 1;
                }
            }
        }
        unsafe { CallNextHookEx(null_mut(), code, message, info) }
    }
}

// 오른쪽 버튼을 가로채려면 시스템 설정 › 개인정보 보호 및 보안 › 손쉬운 사용에서 Tern을 허용해야 한다.
#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use objc2::MainThreadMarker;
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{NSApplication, NSEvent, NSWindow, NSWorkspace};
    use objc2_application_services::*;
    use objc2_core_foundation::*;
    use objc2_core_graphics::*;
    use std::ffi::c_void;
    use std::os::unix::process::parent_id;
    use std::ptr::{NonNull, null, null_mut};

    unsafe extern "C" {
        // 창 번호를 알려 주는 공개 함수가 없다
        fn _AXUIElementGetWindow(window: &AXUIElement, number: &mut u32) -> AXError;
    }

    // 탭이 켜져 있으면 모든 앱의 신호가 여기를 거쳐 늦어진다. 휠은 따로 받아 누르고 있는 동안만 켠다.
    const BUTTON_EVENTS: CGEventMask =
        1 << CGEventType::RightMouseDown.0 | 1 << CGEventType::RightMouseDragged.0 | 1 << CGEventType::RightMouseUp.0;
    const WHEEL_EVENTS: CGEventMask = 1 << CGEventType::ScrollWheel.0;
    const _: () = assert!(BUTTON_EVENTS & WHEEL_EVENTS == 0, "늘 켜 두는 탭이 휠까지 받는다");

    #[derive(Default)]
    pub struct Tern {
        number: u32,
        button_tap: Option<CFRetained<CFMachPort>>,
        pub wheel_tap: Option<CFRetained<CFMachPort>>,
        press: Option<CFRetained<CGEvent>>, // 삼켜 둔 누름. 제스처가 아니면 그대로 돌려준다
    }

    impl Window for Tern {
        fn frame_under(&self, at: Point) -> Option<Frame> {
            // 마우스 신호는 화면 왼쪽 위가 원점이고 AppKit은 왼쪽 아래가 원점이다
            let from_bottom = CGPoint::new(at.0, CGDisplayBounds(CGMainDisplayID()).size.height - at.1);
            let top = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(from_bottom, 0, main_thread());
            if top != self.number as isize {
                return None;
            }
            let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, self.number)?;
            let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
            let bounds = list.get(0)?.get(unsafe { kCGWindowBounds })?.downcast::<CFDictionary>().ok()?;
            let mut rect = CGRect::default();
            unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &mut rect) }.then_some(Frame {
                origin: (rect.origin.x, rect.origin.y),
                scale: 1.0, // 맥의 화면 좌표는 레티나 배율이 이미 빠진 값이다
                css_size: (rect.size.width, rect.size.height),
            })
        }

        fn front(&self) -> isize {
            autoreleasepool(|_| {
                let app = NSWorkspace::sharedWorkspace().frontmostApplication();
                app.map_or(0, |app| app.processIdentifier() as isize)
            })
        }

        fn is_button_held(&mut self) -> bool {
            CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, CGMouseButton::Right)
        }

        fn listen_to_wheel(&mut self, is_on: bool) {
            switch_tap(&mut self.wheel_tap, is_on, || start_tap(WHEEL_EVENTS, on_wheel), |tap, is_on| CGEvent::tap_enable(tap, is_on));
        }
    }

    fn main_thread() -> MainThreadMarker {
        MainThreadMarker::new().unwrap()
    }

    pub fn run() {
        NSApplication::sharedApplication(main_thread()); // 창 번호를 묻는 AppKit 함수는 창 서버에 연결되어 있어야 한다
        wait_for_permission();
        unsafe {
            let timer = CFRunLoopTimer::new(None, 0.0, TICK.as_secs_f64(), 0, 0, Some(on_tick), null_mut());
            CFRunLoop::main().unwrap().add_timer(timer.as_deref(), kCFRunLoopCommonModes);
        }
        CFRunLoop::run();
    }

    // 허용하기 전이면 맥이 허용 창을 띄운다. 허용하면 Tern을 다시 켜지 않아도 이어서 시작한다.
    fn wait_for_permission() {
        unsafe {
            let ask = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
            if !AXIsProcessTrustedWithOptions(Some(ask.as_opaque())) {
                while !AXIsProcessTrusted() {
                    thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }

    unsafe extern "C-unwind" fn on_tick(_timer: *mut CFRunLoopTimer, _info: *mut c_void) {
        with_gesture(|gesture| {
            if gesture.window.button_tap.is_some() {
                gesture.check_press();
            } else if let Some(number) = find_window() {
                gesture.window.number = number;
                println!("ready");
                gesture.window.button_tap = Some(start_tap(BUTTON_EVENTS, on_button));
            }
        })
    }

    fn find_window() -> Option<u32> {
        let tern = unsafe { AXUIElement::new_application(parent_id() as i32) };
        // 창 목록에는 지금 보이는 데스크탑의 창만 나온다. Tern이 다른 데스크탑에 있으면 주 창으로 찾는다.
        let listed = attribute::<CFArray>(&tern, "AXWindows");
        let listed = listed.iter().flat_map(|windows| unsafe { windows.cast_unchecked::<AXUIElement>() }.iter());
        listed.chain(attribute::<AXUIElement>(&tern, "AXMainWindow")).find_map(|window| {
            let title = attribute::<CFString>(&window, "AXTitle")?;
            let mut number = 0;
            let found = title.to_string() == marker() && unsafe { _AXUIElementGetWindow(&window, &mut number) } == AXError::Success;
            found.then_some(number)
        })
    }

    fn attribute<T: ConcreteType>(element: &AXUIElement, name: &'static str) -> Option<CFRetained<T>> {
        let mut value: *const CFType = null();
        unsafe { element.copy_attribute_value(&CFString::from_static_str(name), NonNull::from(&mut value)) };
        let value = unsafe { CFRetained::from_raw(NonNull::new(value.cast_mut())?) };
        value.downcast().ok()
    }

    type OnEvent = unsafe extern "C-unwind" fn(CGEventTapProxy, CGEventType, NonNull<CGEvent>, *mut c_void) -> *mut CGEvent;

    fn start_tap(events: CGEventMask, on_event: OnEvent) -> CFRetained<CFMachPort> {
        let (place, order) = (CGEventTapLocation::SessionEventTap, CGEventTapPlacement::HeadInsertEventTap);
        unsafe {
            let tap = CGEvent::tap_create(place, order, CGEventTapOptions::Default, events, Some(on_event), null_mut());
            let tap = tap.expect("CGEventTapCreate failed");
            let source = CFMachPort::new_run_loop_source(None, Some(&tap), 0);
            CFRunLoop::main().unwrap().add_source(source.as_deref(), kCFRunLoopCommonModes);
            tap
        }
    }

    pub fn read_scroll(event: &CGEvent) -> Scroll {
        let read = |field| CGEvent::integer_value_field(Some(event), field);
        Scroll {
            lines: CGEvent::double_value_field(Some(event), CGEventField::ScrollWheelEventFixedPtDeltaAxis1),
            px: read(CGEventField::ScrollWheelEventPointDeltaAxis1),
            is_continuous: read(CGEventField::ScrollWheelEventIsContinuous) != 0,
            is_momentum: read(CGEventField::ScrollWheelEventMomentumPhase) != 0,
            is_inverted: autoreleasepool(|_| NSEvent::eventWithCGEvent(event).is_some_and(|event| event.isDirectionInvertedFromDevice())),
        }
    }

    // 판단은 모두 on_wheel_tap이 한다. 맥이 탭을 끊었다는 알림에는 스크롤이 없다.
    pub unsafe extern "C-unwind" fn on_wheel(_proxy: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _info: *mut c_void) -> *mut CGEvent {
        let scroll = (kind == CGEventType::ScrollWheel).then(|| read_scroll(unsafe { event.as_ref() }));
        match with_gesture(|gesture| gesture.on_wheel_tap(scroll)) {
            Verdict::Swallow => null_mut(),
            Verdict::Pass | Verdict::ReturnClick => event.as_ptr(),
        }
    }

    unsafe extern "C-unwind" fn on_button(proxy: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _info: *mut c_void) -> *mut CGEvent {
        with_gesture(|gesture| {
            let mouse = match kind {
                CGEventType::RightMouseDown => Mouse::Down,
                CGEventType::RightMouseDragged => Mouse::Move,
                CGEventType::RightMouseUp => Mouse::Up,
                _ => {
                    // 응답이 늦으면 맥이 가로채기를 끈다. 그사이 버튼을 놓은 신호를 놓쳤을 수 있다.
                    gesture.cancel();
                    CGEvent::tap_enable(gesture.window.button_tap.as_ref().unwrap(), true);
                    return null_mut();
                }
            };
            let signal = Some(unsafe { event.as_ref() });
            let at = CGEvent::location(signal);
            match gesture.on_mouse(mouse, (at.x, at.y)) {
                Verdict::Pass => event.as_ptr(),
                Verdict::Swallow => {
                    if mouse == Mouse::Down {
                        gesture.window.press = CGEvent::new_copy(signal);
                    }
                    null_mut()
                }
                Verdict::ReturnClick => {
                    unsafe { CGEvent::tap_post_event(proxy, gesture.window.press.as_deref()) };
                    event.as_ptr()
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Mouse::*;
    use super::*;
    use std::cell::Cell;

    /// 화면의 (1000, 500)에 놓인 800x600 창.
    struct FakeWindow {
        front: isize,
        scale: f64,
        is_button_held: bool,
        wheel_tap: Option<Cell<bool>>,
    }

    impl FakeWindow {
        fn hears_wheel(&self) -> bool {
            self.wheel_tap.as_ref().is_some_and(Cell::get)
        }
    }

    impl Window for FakeWindow {
        fn frame_under(&self, at: Point) -> Option<Frame> {
            let is_inside = (1000.0..1800.0).contains(&at.0) && (500.0..1100.0).contains(&at.1);
            is_inside.then_some(Frame { origin: (1000.0, 500.0), scale: self.scale, css_size: (800.0 / self.scale, 600.0 / self.scale) })
        }
        fn front(&self) -> isize {
            self.front
        }
        fn is_button_held(&mut self) -> bool {
            self.is_button_held
        }
        fn listen_to_wheel(&mut self, is_on: bool) {
            switch_tap(&mut self.wheel_tap, is_on, || Cell::new(true), Cell::set);
        }
    }

    fn gesture() -> Gesture<FakeWindow, Vec<u8>> {
        let window = FakeWindow { front: 1, scale: 1.0, is_button_held: false, wheel_tap: None };
        Gesture { window, out: vec![], step: 16.0, stroke: None }
    }

    /// 신호를 놓치지 않았을 때처럼 실제 버튼도 함께 바꾼다.
    fn send(gesture: &mut Gesture<FakeWindow, Vec<u8>>, mouse: Mouse, at: Point) -> Verdict {
        match mouse {
            Down => gesture.window.is_button_held = true,
            Up => gesture.window.is_button_held = false,
            Move | Wheel(_) => {}
        }
        gesture.on_mouse(mouse, at)
    }

    fn play(events: &[(Mouse, f64, f64)]) -> (Vec<Verdict>, String) {
        let mut gesture = gesture();
        let verdicts = events.iter().map(|&(mouse, x, y)| send(&mut gesture, mouse, (x, y))).collect();
        (verdicts, String::from_utf8(gesture.out).unwrap())
    }

    #[test]
    fn a_15px_wobble_is_returned_as_a_click() {
        let (verdicts, lines) = play(&[(Down, 1100.0, 600.0), (Move, 1115.0, 600.0), (Up, 1115.0, 600.0)]);
        assert_eq!(verdicts, [Verdict::Swallow, Verdict::Swallow, Verdict::ReturnClick]);
        assert_eq!(lines, "");
    }

    #[test]
    fn a_16px_drag_is_recorded_from_where_it_started() {
        let (verdicts, lines) = play(&[(Down, 1100.0, 600.0), (Move, 1100.0, 616.0), (Up, 1100.0, 616.0)]);
        assert_eq!(verdicts, [Verdict::Swallow, Verdict::Swallow, Verdict::Swallow]);
        assert_eq!(lines, "size 800 600\ndown 100 100\nmove 100 116\nup\n");
    }

    #[test]
    fn a_screen_scaled_to_150_percent_needs_24_screen_px() {
        let mut gesture = gesture();
        gesture.window.scale = 1.5;
        for (mouse, x) in [(Down, 1150.0), (Move, 1173.0), (Move, 1174.0)] {
            gesture.on_mouse(mouse, (x, 650.0));
        }
        assert_eq!(String::from_utf8(gesture.out).unwrap(), "size 533 400\ndown 100 100\nmove 116 100\n");
    }

    #[test]
    fn samples_closer_than_4px_are_skipped() {
        let (_, lines) = play(&[(Down, 1100.0, 600.0), (Move, 1120.0, 600.0), (Move, 1123.0, 600.0), (Move, 1124.0, 600.0)]);
        assert_eq!(lines, "size 800 600\ndown 100 100\nmove 120 100\nmove 124 100\n");
    }

    #[test]
    fn a_press_on_another_window_is_left_alone() {
        let (verdicts, lines) = play(&[(Down, 10.0, 10.0), (Move, 1100.0, 600.0), (Up, 1100.0, 600.0)]);
        assert_eq!(verdicts, [Verdict::Pass, Verdict::Pass, Verdict::Pass]);
        assert_eq!(lines, "");
    }

    #[test]
    fn a_new_press_cancels_the_stroke_whose_release_was_lost() {
        let (verdicts, lines) = play(&[(Down, 1100.0, 600.0), (Move, 1140.0, 600.0), (Down, 10.0, 10.0), (Up, 10.0, 10.0)]);
        assert_eq!(verdicts[2..], [Verdict::Pass, Verdict::Pass]);
        assert_eq!(lines, "size 800 600\ndown 100 100\nmove 140 100\ncancel\n");
    }

    #[test]
    fn a_wheel_without_the_right_button_is_left_alone() {
        let (verdicts, lines) = play(&[
            (Wheel(120), 1100.0, 600.0),
            (Down, 1100.0, 600.0),
            (Up, 1100.0, 600.0),
            (Wheel(-120), 1100.0, 600.0),
            (Down, 10.0, 10.0), // 다른 창에서 누른 버튼
            (Wheel(120), 1100.0, 600.0),
        ]);
        assert_eq!(verdicts[0], Verdict::Pass);
        assert_eq!(verdicts[3..], [Verdict::Pass, Verdict::Pass, Verdict::Pass]);
        assert_eq!(lines, "");
    }

    #[test]
    fn the_wheel_is_heard_only_while_the_right_button_is_held() {
        let mut gesture = gesture();
        let inside = (1100.0, 600.0);
        for (mouse, at, hears_wheel) in [
            (Move, inside, false),
            (Down, (10.0, 10.0), false), // 다른 창에서 누른 버튼
            (Up, (10.0, 10.0), false),
            (Down, inside, true),
            (Up, inside, false), // 클릭
            (Down, inside, true),
            (Move, (1140.0, 600.0), true),
            (Up, (1140.0, 600.0), false), // 제스처
            (Down, inside, true),
            (Wheel(120), inside, true),
            (Up, inside, false), // 휠
            (Down, inside, true),
            (Down, inside, true), // 놓은 신호를 놓치고 다시 눌렀다
            (Down, (10.0, 10.0), false),
        ] {
            send(&mut gesture, mouse, at);
            gesture.check_press();
            assert_eq!(gesture.window.hears_wheel(), hears_wheel);
        }
        send(&mut gesture, Down, inside);
        gesture.cancel();
        assert!(!gesture.window.hears_wheel());
    }

    #[test]
    fn there_is_no_wheel_tap_until_the_first_press() {
        let mut gesture = gesture();
        gesture.check_press();
        send(&mut gesture, Down, (10.0, 10.0)); // 다른 창에서 누른 버튼
        send(&mut gesture, Up, (10.0, 10.0));
        gesture.on_mouse(Down, (1100.0, 600.0)); // 실제로 눌린 것을 확인하지 못했다
        gesture.on_mouse(Up, (1100.0, 600.0));
        gesture.on_wheel_tap(None);
        assert!(gesture.window.wheel_tap.is_none());
        send(&mut gesture, Down, (1100.0, 600.0));
        assert!(gesture.window.hears_wheel());
    }

    #[test]
    fn the_wheel_is_heard_once_the_press_is_confirmed() {
        let mut gesture = gesture();
        gesture.on_mouse(Down, (1100.0, 600.0)); // 실제 버튼 상태가 신호보다 늦게 바뀌었다
        assert!(!gesture.window.hears_wheel());
        gesture.window.is_button_held = true;
        gesture.check_press();
        assert!(gesture.window.hears_wheel());
    }

    #[test]
    fn a_wheel_cut_off_by_the_system_comes_back_only_while_the_button_is_held() {
        let cut_off = |gesture: &mut Gesture<FakeWindow, Vec<u8>>| {
            gesture.window.wheel_tap.as_ref().unwrap().set(false);
            gesture.on_wheel_tap(None);
            gesture.window.hears_wheel()
        };
        let mut released = rolling();
        assert!(cut_off(&mut released));
        released.window.is_button_held = false; // 놓은 신호는 놓쳤다
        assert!(!cut_off(&mut released));

        let mut covered = rolling();
        covered.window.front = 2;
        assert!(!cut_off(&mut covered));
        covered.window.front = 1; // 0.1초마다 하는 확인 전에 돌아왔다
        assert!(!cut_off(&mut covered));
        assert!(covered.stroke.is_none());
    }

    #[test]
    fn a_press_doubted_once_never_blocks_the_wheel_again() {
        let mut gesture = rolling();
        gesture.window.is_button_held = false;
        gesture.check_press();
        gesture.window.is_button_held = true; // 다시 누른 신호도 놓쳤다
        gesture.check_press();
        assert!(!gesture.window.hears_wheel());
        assert_eq!(gesture.on_mouse(Wheel(120), (1100.0, 600.0)), Verdict::Pass);
        assert!(gesture.stroke.is_none());
        send(&mut gesture, Down, (1100.0, 600.0));
        assert_eq!(gesture.on_mouse(Wheel(120), (1100.0, 600.0)), Verdict::Swallow);
    }

    /// 가로로 굴린 칸 휠, 가로로 민 트랙패드, 관성으로 도는 스크롤.
    fn sideways_scrolls() -> [Scroll; 3] {
        [
            Scroll::default(),
            Scroll { is_continuous: true, ..Default::default() },
            Scroll { px: 90, is_continuous: true, is_momentum: true, ..Default::default() },
        ]
    }

    #[test]
    fn any_scroll_after_a_missed_release_turns_the_wheel_off() {
        for scroll in sideways_scrolls() {
            let mut gesture = rolling();
            gesture.window.is_button_held = false;
            assert_eq!(gesture.on_wheel_tap(Some(scroll)), Verdict::Pass);
            assert!(!gesture.window.hears_wheel());
            assert!(gesture.stroke.is_none());
        }
    }

    #[test]
    fn a_sideways_scroll_does_not_end_the_press() {
        for scroll in sideways_scrolls() {
            let mut gesture = gesture();
            send(&mut gesture, Down, (1100.0, 600.0));
            assert_eq!(gesture.on_wheel_tap(Some(scroll)), Verdict::Pass);
            assert!(gesture.window.hears_wheel());
            assert_eq!(send(&mut gesture, Up, (1100.0, 600.0)), Verdict::ReturnClick);
        }
    }

    #[test]
    fn a_mac_scroll_is_counted_the_way_the_hand_moved() {
        let mut gesture = rolling();
        let notch = |lines| Scroll { lines, ..Default::default() };
        let slide = |px| Scroll { px, is_continuous: true, ..Default::default() };
        for scroll in [notch(0.1), notch(-7.0), slide(20), slide(10), Scroll { is_inverted: true, ..notch(1.0) }] {
            assert_eq!(gesture.on_wheel_tap(Some(scroll)), Verdict::Swallow);
        }
        assert_eq!(String::from_utf8(gesture.out).unwrap(), "wheel up\nwheel down\nwheel up\nwheel down\n");
    }

    /// 창 위에서 누르고 조금 굴린 뒤, 놓은 신호를 놓치기 직전.
    fn rolling() -> Gesture<FakeWindow, Vec<u8>> {
        let mut gesture = gesture();
        send(&mut gesture, Down, (1100.0, 600.0));
        assert_eq!(gesture.on_mouse(Wheel(40), (1100.0, 600.0)), Verdict::Swallow);
        gesture
    }

    #[test]
    fn a_wheel_after_a_missed_release_is_left_alone() {
        let assert_left_alone = |mut gesture: Gesture<FakeWindow, Vec<u8>>| {
            assert_eq!(gesture.on_mouse(Wheel(120), (1100.0, 600.0)), Verdict::Pass);
            assert!(gesture.stroke.is_none());
            assert!(!gesture.window.hears_wheel());
            assert!(gesture.out.is_empty());
        };
        let mut released = rolling();
        released.window.is_button_held = false;
        assert_left_alone(released);

        let mut covered = rolling();
        covered.window.front = 2;
        assert_left_alone(covered);
    }

    #[test]
    fn a_missed_release_turns_the_wheel_off_before_the_next_wheel() {
        let mut released = rolling();
        released.check_press();
        assert!(released.window.hears_wheel());
        released.window.is_button_held = false;
        released.check_press();
        assert!(!released.window.hears_wheel());

        let mut covered = rolling();
        covered.window.front = 2;
        covered.check_press();
        assert!(!covered.window.hears_wheel());
    }

    #[test]
    fn a_gesture_does_not_need_the_real_button() {
        let mut gesture = gesture(); // 프로그램이 넣은 입력은 실제 버튼에 나타나지 않을 수 있다
        gesture.on_mouse(Down, (1100.0, 600.0));
        gesture.on_mouse(Move, (1140.0, 600.0));
        for _ in 0..3 {
            gesture.check_press();
        }
        assert_eq!(gesture.on_mouse(Up, (1140.0, 600.0)), Verdict::Swallow);
        assert_eq!(String::from_utf8(gesture.out).unwrap(), "size 800 600\ndown 100 100\nmove 140 100\nup\n");
    }

    // 맥에서만 돈다. 아무도 오른쪽 버튼을 누르고 있지 않아야 한다.
    #[cfg(target_os = "macos")]
    mod mac_tap {
        use super::*;
        use objc2_core_graphics::*;
        use std::ptr::{NonNull, null_mut};

        fn scroll(units: CGScrollEventUnit, vertical: i32, horizontal: i32) -> objc2_core_foundation::CFRetained<CGEvent> {
            CGEvent::new_scroll_wheel_event2(None, units, 2, vertical, horizontal, 0).unwrap()
        }

        #[test]
        fn an_untouched_button_is_not_held() {
            assert!(!os::Tern::default().is_button_held());
        }

        #[test]
        fn turning_the_wheel_off_does_not_make_a_tap() {
            let mut window = os::Tern::default();
            window.listen_to_wheel(false);
            assert!(window.wheel_tap.is_none());
        }

        #[test]
        fn a_scroll_is_read_from_the_real_event() {
            assert!(os::read_scroll(&scroll(CGScrollEventUnit::Line, 1, 0)).lines > 0.0);
            let slide = os::read_scroll(&scroll(CGScrollEventUnit::Pixel, -30, 0));
            assert!(slide.is_continuous && !slide.is_momentum && slide.px == -30);
            assert_eq!(os::read_scroll(&scroll(CGScrollEventUnit::Line, 0, 1)).amount(), 0);
        }

        #[test]
        fn the_callback_lets_go_when_the_real_button_is_up() {
            let event = scroll(CGScrollEventUnit::Line, 1, 0);
            for (kind, is_released) in [(CGEventType::ScrollWheel, true), (CGEventType::TapDisabledByTimeout, false)] {
                let frame = gesture().window.frame_under((1100.0, 600.0)).unwrap();
                let window = os::Tern::default();
                let (front, at) = (window.front(), (0.0, 0.0));
                let stroke = Stroke { frame, front, start: at, last: at, phase: Phase::Pressed, is_doubted: false };
                GESTURE.set(Some(Gesture { window, out: io::stdout(), step: 16.0, stroke: Some(stroke) }));
                let passed = unsafe { os::on_wheel(null_mut(), kind, NonNull::from(&*event), null_mut()) };
                assert_eq!(!passed.is_null(), is_released);
                with_gesture(|gesture| {
                    assert_eq!(gesture.stroke.is_none(), is_released);
                    assert!(gesture.window.wheel_tap.is_none());
                });
            }
        }
    }

    #[cfg(windows)]
    mod windows_hook {
        use super::*;
        use std::ptr::{null_mut, without_provenance_mut};
        use windows_sys::Win32::Foundation::HANDLE;
        use windows_sys::Win32::UI::Input::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        /// 화면 밖이라 창이 없는 자리. 아직 창을 찾지 못한 보조 프로그램(null)은 여기를 맡은 창으로 여긴다.
        const NOWHERE: (i32, i32) = (-99999, -99999);
        const MOUSE: usize = 7;

        thread_local! {
            static INPUTS: RefCell<Vec<RAWINPUT>> = const { RefCell::new(vec![]) };
            static IS_READ_BROKEN: Cell<bool> = const { Cell::new(false) };
            static POINTER: Cell<(i32, i32)> = const { Cell::new(NOWHERE) };
            static IS_SWAPPED: Cell<bool> = const { Cell::new(false) };
            static IS_CONNECTED: Cell<bool> = const { Cell::new(true) };
        }

        fn fake_mouse() -> os::Device {
            os::Device {
                read: |inputs| {
                    if IS_READ_BROKEN.get() {
                        return u32::MAX;
                    }
                    INPUTS.with_borrow_mut(|waiting| {
                        let count = waiting.len().min(inputs.len());
                        inputs[..count].copy_from_slice(&waiting[..count]);
                        waiting.drain(..count);
                        count as u32
                    })
                },
                pointer: || (POINTER.get().0.into(), POINTER.get().1.into()),
                is_swapped: || IS_SWAPPED.get(),
                is_connected: |device| device as usize == MOUSE && IS_CONNECTED.get(),
            }
        }

        /// 윈도우가 쌓아 두는 원시 입력 하나.
        fn raw_from(device: usize, buttons: u32) {
            let mut input = RAWINPUT::default();
            input.header.hDevice = without_provenance_mut(device);
            input.data.mouse.Anonymous.Anonymous.usButtonFlags = buttons as u16;
            INPUTS.with_borrow_mut(|waiting| waiting.push(input));
        }

        fn raw(buttons: u32) {
            raw_from(MOUSE, buttons);
        }

        fn hook_at(message: u32, amount: i16, (x, y): (i32, i32)) -> isize {
            let mut info = MSLLHOOKSTRUCT { mouseData: (amount as u16 as u32) << 16, ..Default::default() };
            (info.pt.x, info.pt.y) = (x, y);
            unsafe { os::on_mouse(0, message as usize, &raw const info as isize) }
        }

        /// 포인터가 있는 자리에서 온 신호.
        fn hook(message: u32, amount: i16) -> isize {
            hook_at(message, amount, POINTER.get())
        }

        /// 훅이 본 대로 포인터가 움직인다.
        fn slide(to: (i32, i32)) {
            assert_eq!(hook_at(WM_MOUSEMOVE, 0, to), 0);
            POINTER.set(to);
        }

        fn tick() {
            with_gesture(os::check);
        }

        fn start() {
            let mut window = os::Tern::default();
            window.device = fake_mouse();
            GESTURE.set(Some(Gesture { window, out: io::stdout(), step: 16.0, stroke: None }));
            INPUTS.take();
            POINTER.set(NOWHERE);
            tick();
        }

        /// 창 위에서 눌렀다.
        fn press(buttons: u32) {
            start();
            raw(buttons);
            assert_eq!(hook(WM_RBUTTONDOWN, 0), 1);
        }

        fn is_pressed() -> bool {
            with_gesture(|gesture| gesture.stroke.is_some())
        }

        fn assert_wheel_is_left_alone() {
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 0);
            assert!(!is_pressed());
        }

        #[test]
        fn it_blocks_the_wheel_only_while_the_button_is_held() {
            start();
            assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEHWHEEL, 40), 0); // 가로 휠
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            raw(RI_MOUSE_RIGHT_BUTTON_UP);
            assert_eq!(hook(WM_RBUTTONUP, 0), 1);
            assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
        }

        #[test]
        fn it_asks_windows_for_the_mouse_and_nothing_else() {
            let registered = || {
                let mut devices = [RAWINPUTDEVICE::default(); 8];
                let mut room = devices.len() as u32;
                let count = unsafe { GetRegisteredRawInputDevices(devices.as_mut_ptr(), &mut room, size_of::<RAWINPUTDEVICE>() as u32) };
                devices[..count as usize].iter().map(|device| (device.usUsagePage, device.usUsage)).collect::<Vec<_>>()
            };
            let mut window = os::Tern::default();
            window.listen_to_button(true);
            assert_eq!(registered(), [(1, 2)]);
            assert_ne!((os::Device::default().read)(&mut [RAWINPUT::default(); 64]), u32::MAX);
            window.listen_to_button(false);
            assert_eq!(registered(), []);
        }

        #[test]
        fn it_leaves_the_wheel_alone_when_only_the_release_was_missed() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            (0..200).for_each(|_| raw(0)); // 놓기 전까지 움직인 만큼 쌓였다
            raw(RI_MOUSE_RIGHT_BUTTON_UP);
            assert_wheel_is_left_alone();
        }

        #[test]
        fn it_leaves_the_wheel_alone_when_the_real_press_was_never_seen() {
            press(0);
            assert_wheel_is_left_alone();
            press(RI_MOUSE_LEFT_BUTTON_DOWN);
            assert_wheel_is_left_alone();
        }

        #[test]
        fn it_leaves_the_wheel_alone_when_the_buttons_cannot_be_read() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            IS_READ_BROKEN.set(true);
            slide((7, 7));
            IS_READ_BROKEN.set(false);
            assert_wheel_is_left_alone();
        }

        #[test]
        fn a_sideways_wheel_after_a_missed_release_ends_the_press() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            raw(RI_MOUSE_RIGHT_BUTTON_UP);
            assert_eq!(hook(WM_MOUSEHWHEEL, 40), 0);
            assert!(!is_pressed());
        }

        #[test]
        fn unplugging_the_held_mouse_ends_the_press() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            IS_CONNECTED.set(false);
            assert_wheel_is_left_alone(); // 다른 마우스로 바로 굴렸다

            IS_CONNECTED.set(true);
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            tick();
            assert!(is_pressed());
            IS_CONNECTED.set(false);
            tick();
            assert!(!is_pressed());
        }

        #[test]
        fn input_made_by_a_program_has_nothing_to_unplug() {
            start();
            raw_from(0, RI_MOUSE_RIGHT_BUTTON_DOWN);
            hook(WM_RBUTTONDOWN, 0);
            tick();
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
        }

        #[test]
        fn windows_knows_which_devices_are_connected() {
            let is_connected = os::Device::default().is_connected;
            let size = size_of::<RAWINPUTDEVICELIST>() as u32;
            let mut devices = [RAWINPUTDEVICELIST::default(); 256];
            let mut room = devices.len() as u32;
            let count = unsafe { GetRawInputDeviceList(devices.as_mut_ptr(), &mut room, size) };
            assert!(devices[..count as usize].iter().all(|device| is_connected(device.hDevice)));
            let nothing: HANDLE = without_provenance_mut(MOUSE);
            assert!(!is_connected(nothing) && !is_connected(null_mut()));
        }

        #[test]
        fn it_leaves_the_wheel_alone_after_a_stall() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            with_gesture(|gesture| gesture.window.read_at = std::time::Instant::now().checked_sub(Duration::from_secs(1)));
            assert_wheel_is_left_alone();
        }

        /// 훅이 본 (7, 7)에서 관리자 창으로 넘어가, 훅이 모르는 (50, 50)에서 놓았다.
        fn release_unseen() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            slide((7, 7));
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            POINTER.set((50, 50));
        }

        #[test]
        fn a_pointer_that_moved_unseen_is_never_forgotten() {
            release_unseen();
            assert_wheel_is_left_alone(); // 휠이 첫 신호다

            release_unseen();
            slide((7, 7)); // 확인하기 전에 돌아왔다
            tick();
            assert_wheel_is_left_alone();

            release_unseen();
            (0..30).for_each(|_| tick()); // 세워 두었다가 돌아왔다
            slide((7, 7));
            tick();
            assert_wheel_is_left_alone();
        }

        #[test]
        fn it_blocks_the_wheel_after_the_pointer_moved_as_the_hook_saw() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            slide((7, 7));
            tick();
            hook_at(WM_MOUSEMOVE, 0, (9, 9));
            tick(); // 포인터가 아직 옮겨 가지 않았다
            POINTER.set((9, 9));
            tick();
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
        }

        #[test]
        fn pushing_past_the_edge_of_the_screen_is_not_a_missed_move() {
            let (x, y) = os::on_screen((NOWHERE.0.into(), NOWHERE.1.into()));
            let corner = (x as i32, y as i32);
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            slide((corner.0 + 5, corner.1 + 5));
            hook_at(WM_MOUSEMOVE, 0, (corner.0 - 20, corner.1 - 3));
            POINTER.set(corner);
            tick();
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
        }

        #[test]
        fn swapped_buttons_are_read_from_the_left_one() {
            IS_SWAPPED.set(true);
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_wheel_is_left_alone();
            press(RI_MOUSE_LEFT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            raw(RI_MOUSE_LEFT_BUTTON_UP);
            assert_wheel_is_left_alone();
        }
    }

    #[test]
    fn each_notch_is_one_line_and_the_release_is_not_a_click() {
        let (verdicts, lines) = play(&[
            (Down, 1100.0, 600.0),
            (Wheel(120), 1100.0, 600.0),
            (Wheel(-240), 1100.0, 600.0), // 빨리 굴리면 두 칸이 한 번에 온다
            (Move, 1200.0, 600.0),
            (Up, 1200.0, 600.0),
        ]);
        assert!(verdicts.iter().all(|verdict| *verdict == Verdict::Swallow));
        assert_eq!(lines, "wheel up\nwheel down\nwheel down\n");
    }

    #[test]
    fn small_wheel_steps_add_up_to_a_notch() {
        let press = |amounts: &[i32]| {
            let wheel = amounts.iter().map(|&amount| (Wheel(amount), 1100.0, 600.0));
            let events: Vec<_> = [(Down, 1100.0, 600.0)].into_iter().chain(wheel).chain([(Up, 1100.0, 600.0)]).collect();
            let (verdicts, lines) = play(&events);
            assert_eq!(verdicts.last(), Some(&Verdict::Swallow)); // 한 칸이 안 되어도 굴린 것이다
            lines
        };
        assert_eq!(press(&[40, 40]), "");
        assert_eq!(press(&[40, 40, 40]), "wheel up\n");
        assert_eq!(press(&[-50, -50, -50, -50, -50]), "wheel down\nwheel down\n");
        assert_eq!(press(&[80, -120]), "wheel down\n");
    }

    #[test]
    fn small_wheel_steps_do_not_carry_over_to_the_next_press() {
        let press = [(Down, 1100.0, 600.0), (Wheel(80), 1100.0, 600.0), (Up, 1100.0, 600.0)];
        assert_eq!(play(&[press, press].concat()).1, "");
    }

    #[test]
    fn rolling_the_wheel_drops_the_stroke_being_drawn() {
        let (verdicts, lines) = play(&[
            (Down, 1100.0, 600.0),
            (Move, 1140.0, 600.0),
            (Wheel(-120), 1140.0, 600.0),
            (Move, 1200.0, 600.0),
            (Up, 1200.0, 600.0),
        ]);
        assert!(verdicts.iter().all(|verdict| *verdict == Verdict::Swallow));
        assert_eq!(lines, "size 800 600\ndown 100 100\nmove 140 100\ncancel\nwheel down\n");
    }

    #[test]
    fn another_app_coming_to_the_front_cancels() {
        let mut gesture = gesture();
        gesture.on_mouse(Down, (1100.0, 600.0));
        gesture.on_mouse(Move, (1140.0, 600.0));
        gesture.check_press();
        gesture.window.front = 2;
        gesture.check_press();
        assert_eq!(gesture.on_mouse(Up, (1140.0, 600.0)), Verdict::Pass);
        assert_eq!(String::from_utf8(gesture.out).unwrap(), "size 800 600\ndown 100 100\nmove 140 100\ncancel\n");
    }
}
