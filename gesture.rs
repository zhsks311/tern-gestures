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
    /// 오른쪽 버튼이 지금 실제로 눌려 있는가. 확인하지 못하면 false다.
    fn is_button_held(&mut self) -> bool;
    /// 휠 신호를 받기 시작하거나 그만둔다. 처음에는 받지 않는다.
    fn listen_to_wheel(&mut self, is_on: bool);
}

#[derive(Clone, Copy, PartialEq)]
enum Mouse {
    Down,
    Move,
    Up,
    /// 세로로 굴린 양. 위가 양수다.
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
                self.set_stroke(Some(Stroke { frame, front: self.window.front(), start, last: start, phase: Phase::Pressed }));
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
                // 놓은 신호를 놓쳤을 수 있어 기억해 둔 누름만 믿지 않는다. 확인하지 못하면 휠을 원래 앱에 넘긴다.
                let is_held = self.is_held();
                let Some(stroke) = &mut self.stroke else { return Verdict::Pass };
                if !is_held {
                    self.cancel();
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

    /// 창 위에서 누른 오른쪽 버튼이 아직 눌려 있다고 확인되는가. 휠을 막거나 휠 신호를 받는 것은 이때뿐이다.
    fn is_held(&mut self) -> bool {
        self.stroke.as_ref().is_some_and(|stroke| stroke.front == self.window.front()) && self.window.is_button_held()
    }

    /// 놓은 신호를 놓쳤는지 TICK마다 살핀다. 긋는 중에 잠금 화면이나 권한 확인 창이 뜨면 그 신호가 오지 않는다.
    fn check_press(&mut self) {
        let Some(stroke) = &self.stroke else { return };
        if stroke.front != self.window.front() {
            self.cancel(); // 그대로 두면 다른 앱의 오른쪽 클릭을 삼킨다
        } else {
            // 놓은 신호가 아직 오는 중일 수 있어 제스처는 그대로 두고 휠만 놓는다
            let is_held = self.is_held();
            self.window.listen_to_wheel(is_held);
        }
    }

    /// 운영체제가 휠 신호를 끊었다. 아직 누르고 있을 때만 다시 받는다.
    #[cfg_attr(windows, allow(dead_code))] // 휠만 따로 끊는 것은 맥뿐이다
    fn on_wheel_cut_off(&mut self) {
        let is_held = self.is_held();
        self.window.listen_to_wheel(is_held);
    }

    fn cancel(&mut self) {
        if self.set_stroke(None).is_some_and(|stroke| stroke.phase == Phase::Drawing) {
            writeln!(self.out, "cancel").unwrap();
        }
    }

    /// 누름은 여기서만 바꾼다. 휠을 받는 것도 함께 바뀐다.
    fn set_stroke(&mut self, stroke: Option<Stroke>) -> Option<Stroke> {
        let last = mem::replace(&mut self.stroke, stroke);
        let is_held = self.is_held();
        self.window.listen_to_wheel(is_held);
        last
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
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::HiDpi::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, mouse_event};
    use windows_sys::Win32::UI::Input::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const RETURN_CLICK: u32 = WM_APP;
    const RETURNED: usize = 0x7E3A; // 훅은 우리가 넣은 입력도 다시 받는다. 돌려보낸 클릭을 이 값으로 알아본다
    /// 이보다 오래 멈췄으면 그사이 쌓인 버튼 신호가 넘쳐 사라졌을 수 있다. 평소에는 TICK마다 읽는다.
    const STALL: Duration = Duration::from_millis(300);

    #[derive(Default)]
    pub struct Tern {
        handle: HWND,
        hook: HHOOK,
        raw_target: HWND,
        is_button_held: bool,
        pub read_at: Option<Instant>,
        /// 지난번 살핀 뒤로 훅이 불렸는가.
        was_hooked: bool,
        /// 훅이 마지막으로 본 자리.
        hooked_at: Point,
        /// 지난번 살핀 포인터 자리.
        pub cursor: Point,
    }

    impl Tern {
        /// 훅이 막은 누름은 윈도우의 버튼 상태(GetAsyncKeyState)에 남지 않는다. 훅이 막거나 놓쳐도 들어오는 원시 입력으로 실제 버튼을 안다.
        /// 훅을 건 동안만 받는다.
        fn listen_to_button(&mut self, is_on: bool) {
            const MOUSE: (u16, u16) = (1, 2); // HID 용도 번호. 키보드는 받지 않는다
            self.is_button_held = false; // 받지 않는 동안 바뀌었을 수 있다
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

        fn on_hooked(&mut self, at: Point) {
            self.was_hooked = true;
            self.hooked_at = at;
        }

        /// 훅이 모르는 새 포인터가 움직였으면 놓은 신호도 놓쳤을 수 있다. 관리자 권한으로 띄운 창 위에서는 신호가 오지 않는다.
        pub fn check_cursor(&mut self, cursor: Point) {
            let was_hooked = mem::take(&mut self.was_hooked);
            let has_moved = mem::replace(&mut self.cursor, cursor) != cursor;
            // 포인터는 훅이 끝난 뒤에 움직인다. 그 사이에 살폈으면 다음번에 훅이 본 자리로 와 있다.
            if has_moved && !was_hooked && cursor != self.hooked_at {
                self.is_button_held = false;
            }
        }

        /// 원시 입력은 왼손잡이용으로 버튼을 바꿔 두어도 바꾸기 전 버튼으로 온다.
        pub fn on_raw_buttons(&mut self, changed: u32, is_swapped: bool) {
            let (down, up) = if is_swapped {
                (RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP)
            } else {
                (RI_MOUSE_RIGHT_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_UP)
            };
            if changed & up != 0 {
                self.is_button_held = false;
            } else if changed & down != 0 {
                self.is_button_held = true;
            }
        }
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

        /// 쌓인 원시 입력을 모두 읽고 답한다. 훅 안에서 불러도 다른 메시지를 처리하지 않는다.
        fn is_button_held(&mut self) -> bool {
            let was_stalled = self.read_at.replace(Instant::now()).is_some_and(|read_at| read_at.elapsed() > STALL);
            let is_swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            let mut inputs = [RAWINPUT::default(); 64];
            let is_read = loop {
                let mut size = size_of_val(&inputs) as u32;
                let count = unsafe { GetRawInputBuffer(inputs.as_mut_ptr(), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
                if count == 0 || count == u32::MAX {
                    break count == 0;
                }
                for input in &inputs[..count as usize] {
                    self.on_raw_buttons(unsafe { input.data.mouse.Anonymous.Anonymous.usButtonFlags }.into(), is_swapped);
                }
            };
            self.is_button_held &= is_read && !was_stalled;
            self.is_button_held
        }

        // 마우스 훅은 신호를 골라 받지 못한다. 누르지 않은 휠은 on_mouse가 바로 넘긴다.
        fn listen_to_wheel(&mut self, _is_on: bool) {}
    }

    pub fn run() {
        let mut message = MSG::default();
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); // 모니터마다 배율이 달라도 실제 픽셀 좌표를 받는다
            SetTimer(null_mut(), 0, TICK.as_millis() as u32, None);
            // 원시 입력(WM_INPUT)은 is_button_held가 모아서 읽으므로 꺼내지 않는다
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
        let mut cursor = POINT::default();
        unsafe { GetCursorPos(&mut cursor) };
        gesture.window.is_button_held(); // 누르지 않는 동안에도 읽어야 원시 입력이 쌓이지 않는다
        gesture.window.check_cursor((cursor.x.into(), cursor.y.into()));
        gesture.check_press();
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

    /// 트랙패드와 매직 마우스는 칸 없이 px로 굴린다. 이만큼(세 줄)을 한 칸으로 친다.
    // ponytail: 어림값이다. 진짜 기기로 굴려 보고 탭이 너무 빨리 넘어가면 키운다.
    const PX_PER_NOTCH: i64 = 30;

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

    /// 손으로 굴린 세로 휠의 양. 가로로 굴렸거나 손을 뗀 뒤 관성으로 도는 중이면 0이다.
    fn wheel_amount(event: &CGEvent) -> i32 {
        let read = |field| CGEvent::integer_value_field(Some(event), field);
        if read(CGEventField::ScrollWheelEventMomentumPhase) != 0 {
            return 0;
        }
        let amount = if read(CGEventField::ScrollWheelEventIsContinuous) != 0 {
            (read(CGEventField::ScrollWheelEventPointDeltaAxis1) * NOTCH as i64 / PX_PER_NOTCH) as i32
        } else {
            // 칸이 있는 휠은 한 칸에 신호가 하나 온다. 값은 빨리 굴릴수록 커지고 천천히 굴리면 1보다 작아서 방향만 쓴다.
            let lines = CGEvent::double_value_field(Some(event), CGEventField::ScrollWheelEventFixedPtDeltaAxis1);
            if lines == 0.0 { 0 } else { NOTCH * lines.signum() as i32 }
        };
        // "자연스러운 스크롤"을 켜면 맥이 방향을 뒤집어 보낸다. 손이 굴린 방향으로 되돌린다.
        let is_inverted = autoreleasepool(|_| NSEvent::eventWithCGEvent(event).is_some_and(|event| event.isDirectionInvertedFromDevice()));
        if is_inverted { -amount } else { amount }
    }

    unsafe extern "C-unwind" fn on_wheel(_proxy: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>, _info: *mut c_void) -> *mut CGEvent {
        with_gesture(|gesture| {
            if kind != CGEventType::ScrollWheel {
                gesture.on_wheel_cut_off();
                return null_mut();
            }
            let signal = unsafe { event.as_ref() };
            let at = CGEvent::location(Some(signal));
            match wheel_amount(signal) {
                0 => event.as_ptr(),
                amount => match gesture.on_mouse(Mouse::Wheel(amount), (at.x, at.y)) {
                    Verdict::Swallow => null_mut(),
                    Verdict::Pass | Verdict::ReturnClick => event.as_ptr(),
                },
            }
        })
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
        gesture.on_wheel_cut_off();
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

    #[cfg(target_os = "macos")]
    #[test]
    fn turning_the_wheel_off_does_not_make_a_mac_tap() {
        let mut window = os::Tern::default();
        window.listen_to_wheel(false);
        assert!(window.wheel_tap.is_none());
    }

    #[test]
    fn a_wheel_cut_off_by_the_system_comes_back_only_while_the_button_is_held() {
        let mut gesture = gesture();
        send(&mut gesture, Down, (1100.0, 600.0));
        let cut_off = |gesture: &mut Gesture<FakeWindow, Vec<u8>>| {
            gesture.window.wheel_tap.as_ref().unwrap().set(false);
            gesture.on_wheel_cut_off();
            gesture.window.hears_wheel()
        };
        assert!(cut_off(&mut gesture));
        gesture.window.is_button_held = false; // 놓은 신호는 놓쳤다
        assert!(!cut_off(&mut gesture));
        gesture.window.is_button_held = true;
        gesture.window.front = 2;
        assert!(!cut_off(&mut gesture));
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

    #[cfg(windows)]
    mod windows_hook {
        use super::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;

        fn hook(message: u32, amount: i16) -> isize {
            hook_at(message, amount, 0)
        }

        fn hook_at(message: u32, amount: i16, x: i32) -> isize {
            let mut info = MSLLHOOKSTRUCT { mouseData: (amount as u16 as u32) << 16, ..Default::default() };
            info.pt.x = x;
            unsafe { os::on_mouse(0, message as usize, &raw const info as isize) }
        }

        /// 진짜 창 없이 창 위에서 누른 것으로 둔다. 실제 버튼은 원시 입력으로만 바뀐다.
        fn press(raw: u32) {
            let frame = gesture().window.frame_under((1100.0, 600.0)).unwrap();
            let mut window = os::Tern::default();
            window.on_raw_buttons(raw, false);
            let stroke = Stroke { frame, front: window.front(), start: (0.0, 0.0), last: (0.0, 0.0), phase: Phase::Pressed };
            GESTURE.set(Some(Gesture { window, out: io::stdout(), step: 16.0, stroke: Some(stroke) }));
        }

        fn assert_wheel_is_left_alone() {
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 0);
            assert!(with_gesture(|gesture| gesture.stroke.is_none()));
        }

        #[test]
        fn it_blocks_the_wheel_only_while_the_button_is_held() {
            GESTURE.set(Some(Gesture { window: os::Tern::default(), out: io::stdout(), step: 16.0, stroke: None }));
            assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEHWHEEL, 40), 0); // 가로 휠
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            assert_eq!(hook(WM_RBUTTONUP, 0), 1);
            assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
        }

        #[test]
        fn it_leaves_the_wheel_alone_when_only_the_release_was_missed() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            with_gesture(|gesture| gesture.window.on_raw_buttons(RI_MOUSE_RIGHT_BUTTON_UP, false));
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
        fn it_leaves_the_wheel_alone_after_a_stall() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            with_gesture(|gesture| gesture.window.read_at = std::time::Instant::now().checked_sub(Duration::from_secs(1)));
            assert_wheel_is_left_alone();
        }

        #[test]
        fn it_leaves_the_wheel_alone_after_the_pointer_moved_unseen() {
            const NOWHERE: i32 = -99999; // 진짜 포인터가 있을 수 없는 자리
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            hook_at(WM_MOUSEMOVE, 0, NOWHERE);
            with_gesture(|gesture| {
                os::check(gesture);
                gesture.window.cursor = (NOWHERE.into(), 0.0);
                os::check(gesture);
            });
            assert_wheel_is_left_alone();
        }

        #[test]
        fn it_blocks_the_wheel_after_the_pointer_moved_as_the_hook_saw() {
            press(RI_MOUSE_RIGHT_BUTTON_DOWN);
            let check = |x| with_gesture(|gesture| gesture.window.check_cursor((x, 0.0)));
            hook_at(WM_MOUSEMOVE, 0, 7);
            check(0.0); // 포인터가 아직 옮겨 가지 않았다
            check(7.0);
            hook_at(WM_MOUSEMOVE, 0, -20); // 화면 끝에서 더 밀면 훅은 화면 밖의 자리를 받는다
            check(3.0);
            check(3.0);
            assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
            check(9.0);
            check(12.0);
            assert_wheel_is_left_alone();
        }

        #[test]
        fn swapped_buttons_are_read_from_the_left_one() {
            let mut window = os::Tern::default();
            window.on_raw_buttons(RI_MOUSE_RIGHT_BUTTON_DOWN, true);
            assert!(!window.is_button_held());
            window.on_raw_buttons(RI_MOUSE_LEFT_BUTTON_DOWN, true);
            assert!(window.is_button_held());
            window.on_raw_buttons(RI_MOUSE_LEFT_BUTTON_UP, true);
            assert!(!window.is_button_held());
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
