// gesture.cs의 맥 판이다. stdout에 쓰는 줄과 판단 규칙은 gesture.cs의 머리말과 같다. 맥에서 sh build.sh로 만든다.
// 오른쪽 버튼을 가로채려면 시스템 설정 › 개인정보 보호 및 보안 › 손쉬운 사용에서 Tern을 허용해야 한다.
import AppKit
import ApplicationServices

// 손쉬운 사용으로 찾은 창의 창 번호를 알려 주는 공개 함수가 없다.
@_silgen_name("_AXUIElementGetWindow")
func _AXUIElementGetWindow(_ window: AXUIElement, _ number: UnsafeMutablePointer<CGWindowID>) -> AXError

let minSampleDistance: CGFloat = 4
let step = CGFloat(Int(CommandLine.arguments[1])!)
let tern = AXUIElementCreateApplication(getppid())
let marker = "tern-gestures-\(getpid())"

var tap: CFMachPort!
var press: CGEvent? // 삼켜 둔 누름. 있으면 누르고 있는 중이고, 제스처가 아니면 그대로 돌려준다
var frame = CGRect.zero
var drawing = false
var start = CGPoint.zero
var last = CGPoint.zero

func findWindow() -> CGWindowID? {
    // 창 목록에는 지금 보이는 데스크탑의 창만 나온다. Tern이 다른 데스크탑에 있으면 주 창으로 찾는다.
    var windows: CFTypeRef?
    var main: CFTypeRef?
    AXUIElementCopyAttributeValue(tern, kAXWindowsAttribute as CFString, &windows)
    AXUIElementCopyAttributeValue(tern, kAXMainWindowAttribute as CFString, &main)
    var candidates = windows as? [AXUIElement] ?? []
    if let main { candidates.append(main as! AXUIElement) }
    for candidate in candidates {
        var title: CFTypeRef?
        var number: CGWindowID = 0
        AXUIElementCopyAttributeValue(candidate, kAXTitleAttribute as CFString, &title)
        if (title as? String) == marker && _AXUIElementGetWindow(candidate, &number) == .success { return number }
    }
    return nil
}

func isOurs(_ point: CGPoint) -> Bool {
    // 마우스 신호는 화면 왼쪽 위가 원점이고 AppKit은 왼쪽 아래가 원점이다
    let fromBottom = NSPoint(x: point.x, y: CGDisplayBounds(CGMainDisplayID()).height - point.y)
    return NSWindow.windowNumber(at: fromBottom, belowWindowWithWindowNumber: 0) == Int(window)
}

func windowFrame() -> CGRect? {
    let info = CGWindowListCopyWindowInfo(.optionIncludingWindow, window) as? [[String: Any]]
    guard let bounds = info?.first?[kCGWindowBounds as String] as? NSDictionary else { return nil }
    return CGRect(dictionaryRepresentation: bounds as CFDictionary)
}

func send(_ kind: String, _ point: CGPoint) {
    print(kind, Int(point.x - frame.minX), Int(point.y - frame.minY))
}

func cancel() {
    if drawing { print("cancel") }
    press = nil
    drawing = false
}

func follow(_ point: CGPoint) {
    let moved = max(abs(point.x - last.x), abs(point.y - last.y))
    if moved < (drawing ? minSampleDistance : step) { return }
    if !drawing {
        drawing = true
        print("size", Int(frame.width), Int(frame.height))
        send("down", start)
    }
    last = point
    send("move", point)
}

func onMouse(proxy: CGEventTapProxy, type: CGEventType, event: CGEvent, userInfo: UnsafeMutableRawPointer?) -> Unmanaged<CGEvent>? {
    switch type {
    case .rightMouseDown:
        cancel()
        guard isOurs(event.location), let bounds = windowFrame() else { return Unmanaged.passUnretained(event) }
        press = event.copy()
        frame = bounds
        start = event.location
        last = start
        return nil
    case .rightMouseDragged:
        if press == nil { return Unmanaged.passUnretained(event) }
        follow(event.location)
        return nil
    case .rightMouseUp:
        guard let swallowed = press else { return Unmanaged.passUnretained(event) }
        let isGesture = drawing
        press = nil
        drawing = false
        if isGesture {
            print("up")
            return nil
        }
        swallowed.tapPostEvent(proxy)
        return Unmanaged.passUnretained(event)
    default:
        // 응답이 늦으면 맥이 가로채기를 끈다. 그사이 버튼을 놓은 신호를 놓쳤을 수 있다.
        cancel()
        CGEvent.tapEnable(tap: tap, enable: true)
        return nil
    }
}

setlinebuf(stdout) // 파이프로는 모아서 내보내므로, 그대로 두면 선이 늦게 그려진다
_ = NSApplication.shared // 창 번호를 묻는 AppKit 함수는 창 서버에 연결되어 있어야 한다

Thread.detachNewThread {
    while readLine() != nil {}
    exit(0)
}

// 허용하기 전이면 맥이 허용 창을 띄운다. 허용하면 Tern을 다시 켜지 않아도 이어서 시작한다.
let askPermission = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
if !AXIsProcessTrustedWithOptions(askPermission) {
    while !AXIsProcessTrusted() { sleep(1) }
}

var found = findWindow()
while found == nil {
    usleep(100_000)
    found = findWindow()
}
let window = found!
print("ready")

// 긋는 중에 잠금 화면이나 암호 창이 뜨면 버튼을 놓은 신호가 오지 않는다. 그대로 두면 다른 앱의 오른쪽 버튼을 삼킨다.
NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { _ in cancel() }

let events = (1 << CGEventType.rightMouseDown.rawValue) | (1 << CGEventType.rightMouseDragged.rawValue) | (1 << CGEventType.rightMouseUp.rawValue)
tap = CGEvent.tapCreate(tap: .cgSessionEventTap, place: .headInsertEventTap, options: .defaultTap, eventsOfInterest: CGEventMask(events), callback: onMouse, userInfo: nil)
if tap == nil {
    fputs("CGEvent.tapCreate failed\n", stderr)
    exit(1)
}
CFRunLoopAddSource(CFRunLoopGetMain(), CFMachPortCreateRunLoopSource(nil, tap, 0), .commonModes)
CFRunLoopRun()
