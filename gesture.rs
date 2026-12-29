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
    /// 오른쪽 버튼이 실제로 눌려 있는가. 알 수 없으면 늘 false를 준다.
    fn is_button_held(&self) -> bool;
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

/// 지난번에 살핀 실제 버튼.
#[derive(Clone, Copy, PartialEq)]
enum Button {
    /// 눌린 것을 본 적이 없다. 운영체제가 알려 주지 않는 버튼일 수 있어 놓았다고 보지 않는다.
    Unseen,
    Held,
    Released,
}

struct Stroke {
    frame: Frame,
    front: isize,
    button: Button,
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
                let button = if self.window.is_button_held() { Button::Held } else { Button::Unseen };
                self.set_stroke(Some(Stroke { frame, front: self.window.front(), button, start, last: start, phase: Phase::Pressed }));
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
                let Some(stroke) = &mut self.stroke else { return Verdict::Pass };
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

    /// 버튼을 놓은 신호를 놓쳤으면 누름을 그만둔다. 그대로 두면 다른 앱의 오른쪽 클릭과 휠을 삼킨다. TICK마다 부른다.
    /// 긋는 중에 잠금 화면이나 권한 확인 창이 뜨면 놓은 신호가 오지 않는다. was_late는 그동안 신호를 건너뛰었을 만큼 늦었는지다.
    fn cancel_if_release_was_missed(&mut self, was_late: bool) {
        let Some(stroke) = &mut self.stroke else { return };
        let is_held = self.window.is_button_held();
        // 놓은 신호가 아직 오는 중일 수 있어 두 번 이어서 볼 때까지 기다린다
        let is_released = stroke.button == Button::Released && !is_held;
        if is_held {
            stroke.button = Button::Held;
        } else if stroke.button == Button::Held {
            stroke.button = Button::Released;
        }
        if was_late || is_released || stroke.front != self.window.front() {
            self.cancel();
        }
    }

    /// 운영체제가 휠 신호를 끊었다. 아직 누르고 있을 때만 다시 받는다.
    #[cfg_attr(windows, allow(dead_code))] // 휠만 따로 끊는 것은 맥뿐이다
    fn on_wheel_cut_off(&mut self) {
        if self.stroke.is_some() {
            self.window.listen_to_wheel(true);
        }
    }

    fn cancel(&mut self) {
        if self.set_stroke(None).is_some_and(|stroke| stroke.phase == Phase::Drawing) {
            writeln!(self.out, "cancel").unwrap();
        }
    }

    /// 누름은 여기서만 바꾼다. 휠은 누르고 있는 동안만 받는다.
    fn set_stroke(&mut self, stroke: Option<Stroke>) -> Option<Stroke> {
        if stroke.is_some() != self.stroke.is_some() {
            self.window.listen_to_wheel(stroke.is_some());
        }
        mem::replace(&mut self.stroke, stroke)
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
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const RETURN_CLICK: u32 = WM_APP;
    const RETURNED: usize = 0x7E3A; // 훅은 우리가 넣은 입력도 다시 받는다. 돌려보낸 클릭을 이 값으로 알아본다
    /// 훅이 이보다 늦게 답하면 윈도우가 답을 기다리지 않는다(LowLevelHooksTimeout의 기본값).
    const HOOK_TIMEOUT: Duration = Duration::from_millis(300);

    #[derive(Default)]
    pub struct Tern {
        pub handle: HWND,
        hook: HHOOK,
        pub ticked: Option<Instant>,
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

        // 훅이 막은 누름은 윈도우의 버튼 상태(GetAsyncKeyState)에 남지 않는다
        fn is_button_held(&self) -> bool {
            false
        }

        // 마우스 훅은 신호를 골라 받지 못한다. 누르지 않은 휠은 on_mouse가 바로 넘긴다.
        fn listen_to_wheel(&mut self, _is_on: bool) {}
    }

    pub fn run() {
        let mut message = MSG::default();
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); // 모니터마다 배율이 달라도 실제 픽셀 좌표를 받는다
            SetTimer(null_mut(), 0, TICK.as_millis() as u32, None);
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                match message.message {
                    WM_TIMER => with_gesture(follow_window),
                    RETURN_CLICK => mouse_event(MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_RIGHTUP, 0, 0, 0, RETURNED),
                    _ => {}
                }
            }
        }
    }

    // 맡은 창이 맨 앞이거나 마우스가 그 위에 있을 때만 훅을 건다. 그 밖에는 다른 앱의 마우스에 관여하지 않는다.
    pub fn follow_window(gesture: &mut Live) {
        if gesture.window.handle.is_null() {
            gesture.window.handle = find_window();
            if !gesture.window.handle.is_null() {
                println!("ready");
            }
            return;
        }
        let was_late = gesture.window.ticked.replace(Instant::now()).is_some_and(|ticked| ticked.elapsed() > HOOK_TIMEOUT);
        gesture.cancel_if_release_was_missed(was_late);
        let mut cursor = POINT::default();
        unsafe { GetCursorPos(&mut cursor) };
        let needed = gesture.stroke.is_some()
            || gesture.window.front() == gesture.window.handle as isize
            || gesture.window.frame_under((cursor.x.into(), cursor.y.into())).is_some();
        let hook = &mut gesture.window.hook;
        if needed && hook.is_null() {
            *hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), null_mut(), 0) };
            assert!(!hook.is_null(), "SetWindowsHookEx failed: {}", io::Error::last_os_error());
        } else if !needed && !hook.is_null() {
            unsafe { UnhookWindowsHookEx(*hook) };
            *hook = null_mut();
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
                _ => None,
            }
        {
            match with_gesture(|gesture| gesture.on_mouse(mouse, (pt.x.into(), pt.y.into()))) {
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
        wheel_tap: Option<CFRetained<CFMachPort>>,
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

        fn is_button_held(&self) -> bool {
            CGEventSource::button_state(CGEventSourceStateID::HIDSystemState, CGMouseButton::Right)
        }

        fn listen_to_wheel(&mut self, is_on: bool) {
            CGEvent::tap_enable(self.wheel_tap.as_ref().unwrap(), is_on);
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
                gesture.cancel_if_release_was_missed(false); // 늦으면 맥이 탭을 끄고 on_button에 알려 준다
            } else if let Some(number) = find_window() {
                gesture.window.number = number;
                println!("ready");
                gesture.window.wheel_tap = Some(start_tap(WHEEL_EVENTS, on_wheel));
                gesture.window.listen_to_wheel(false); // 탭은 켜진 채로 만들어진다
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

    /// 화면의 (1000, 500)에 놓인 800x600 창.
    struct FakeWindow {
        front: isize,
        scale: f64,
        is_button_held: bool,
        hears_wheel: bool,
    }

    impl Window for FakeWindow {
        fn frame_under(&self, at: Point) -> Option<Frame> {
            let is_inside = (1000.0..1800.0).contains(&at.0) && (500.0..1100.0).contains(&at.1);
            is_inside.then_some(Frame { origin: (1000.0, 500.0), scale: self.scale, css_size: (800.0 / self.scale, 600.0 / self.scale) })
        }
        fn front(&self) -> isize {
            self.front
        }
        fn is_button_held(&self) -> bool {
            self.is_button_held
        }
        fn listen_to_wheel(&mut self, is_on: bool) {
            self.hears_wheel = is_on;
        }
    }

    fn gesture() -> Gesture<FakeWindow, Vec<u8>> {
        let window = FakeWindow { front: 1, scale: 1.0, is_button_held: false, hears_wheel: false };
        Gesture { window, out: vec![], step: 16.0, stroke: None }
    }

    fn play(events: &[(Mouse, f64, f64)]) -> (Vec<Verdict>, String) {
        let mut gesture = gesture();
        let verdicts = events.iter().map(|&(mouse, x, y)| gesture.on_mouse(mouse, (x, y))).collect();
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
            gesture.on_mouse(mouse, at);
            assert_eq!(gesture.window.hears_wheel, hears_wheel);
        }
        gesture.on_mouse(Down, inside);
        gesture.cancel();
        assert!(!gesture.window.hears_wheel);
    }

    #[test]
    fn a_wheel_cut_off_by_the_system_comes_back_only_while_the_button_is_held() {
        let mut gesture = gesture();
        gesture.on_wheel_cut_off();
        assert!(!gesture.window.hears_wheel);
        gesture.on_mouse(Down, (1100.0, 600.0));
        gesture.window.hears_wheel = false;
        gesture.on_wheel_cut_off();
        assert!(gesture.window.hears_wheel);
    }

    #[test]
    fn a_missed_release_gives_the_wheel_back() {
        let press = || {
            let mut gesture = gesture();
            gesture.window.is_button_held = true;
            gesture.on_mouse(Down, (1100.0, 600.0));
            gesture.on_mouse(Wheel(40), (1100.0, 600.0));
            gesture.cancel_if_release_was_missed(false);
            assert!(gesture.window.hears_wheel);
            gesture
        };
        let assert_given_back = |mut gesture: Gesture<FakeWindow, Vec<u8>>| {
            assert!(!gesture.window.hears_wheel);
            assert_eq!(gesture.on_mouse(Wheel(120), (1100.0, 600.0)), Verdict::Pass);
        };

        let mut released = press();
        released.window.is_button_held = false;
        released.cancel_if_release_was_missed(false);
        assert!(released.window.hears_wheel); // 놓은 신호가 아직 오는 중일 수 있다
        released.cancel_if_release_was_missed(false);
        assert_given_back(released);

        let mut covered = press();
        covered.window.front = 2;
        covered.cancel_if_release_was_missed(false);
        assert_given_back(covered);

        let mut late = press();
        late.cancel_if_release_was_missed(true);
        assert_given_back(late);
    }

    #[test]
    fn a_button_the_system_never_reports_as_held_is_not_taken_as_released() {
        let mut gesture = gesture();
        gesture.on_mouse(Down, (1100.0, 600.0));
        for _ in 0..3 {
            gesture.cancel_if_release_was_missed(false);
        }
        assert_eq!(gesture.on_mouse(Wheel(120), (1100.0, 600.0)), Verdict::Swallow);
    }

    #[cfg(windows)]
    #[test]
    fn the_windows_hook_blocks_the_wheel_only_while_the_button_is_held() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let frame = gesture().window.frame_under((1100.0, 600.0)).unwrap();
        let hook = |message: u32, amount: i16| {
            let info = MSLLHOOKSTRUCT { mouseData: (amount as u16 as u32) << 16, ..Default::default() };
            unsafe { os::on_mouse(0, message as usize, &raw const info as isize) }
        };
        GESTURE.set(Some(Gesture { window: os::Tern::default(), out: io::stdout(), step: 16.0, stroke: None }));
        assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
        let stroke = Stroke { frame, front: 0, button: Button::Unseen, start: (0.0, 0.0), last: (0.0, 0.0), phase: Phase::Pressed };
        with_gesture(|gesture| gesture.stroke = Some(stroke));
        assert_eq!(hook(WM_MOUSEHWHEEL, 40), 0); // 가로 휠
        assert_eq!(hook(WM_MOUSEWHEEL, -40), 1);
        assert_eq!(hook(WM_RBUTTONUP, 0), 1);
        assert_eq!(hook(WM_MOUSEWHEEL, 120), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_hook_that_answered_late_lets_go_of_the_press() {
        let frame = gesture().window.frame_under((1100.0, 600.0)).unwrap();
        let mut window = os::Tern::default();
        window.handle = 1 as _; // 없는 창이라 진짜 훅을 걸지 않는다
        window.ticked = std::time::Instant::now().checked_sub(Duration::from_secs(1));
        let stroke = Stroke { frame, front: window.front(), button: Button::Unseen, start: (0.0, 0.0), last: (0.0, 0.0), phase: Phase::Pressed };
        let mut gesture = Gesture { window, out: io::stdout(), step: 16.0, stroke: Some(stroke) };
        os::follow_window(&mut gesture);
        assert!(gesture.stroke.is_none());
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
        gesture.cancel_if_release_was_missed(false);
        gesture.window.front = 2;
        gesture.cancel_if_release_was_missed(false);
        assert_eq!(gesture.on_mouse(Up, (1140.0, 600.0)), Verdict::Pass);
        assert_eq!(String::from_utf8(gesture.out).unwrap(), "size 800 600\ndown 100 100\nmove 140 100\ncancel\n");
    }
}
