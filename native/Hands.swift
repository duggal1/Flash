import AppKit
import ApplicationServices
import Vision
import ScreenCaptureKit

// Flash's eyes and hands. The input techniques follow Altitude (Apache-2.0, see docs/licenses/THIRD-PARTY.md).
// Everything here runs on the engine's own thread, so the pill never waits for it.

func error(_ message:String)->Object { ["failure":message] }
@_silgen_name("_AXUIElementGetWindow") private func axGetWindow(_ e: AXUIElement, _ id: UnsafeMutablePointer<CGWindowID>) -> AXError
/// The window number the window server knows a window by. 0 when unknown.
func windowNumber(_ window: AXUIElement) -> CGWindowID {
    var id: CGWindowID = 0
    return axGetWindow(window, &id) == .success ? id : 0
}
func axWindow(_ pid: pid_t, _ number: CGWindowID) -> AXUIElement? {
    let root = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(root, 0.3)
    return (attr(root, "AXWindows") as? [AXUIElement])?.first { windowNumber($0) == number }
}
func attr(_ e:AXUIElement,_ key:String)->CFTypeRef?{
    var value:CFTypeRef?
    guard AXUIElementCopyAttributeValue(e,key as CFString,&value) == .success else{return nil}
    return value
}
func element(_ e:AXUIElement,_ key:String)->AXUIElement?{
    guard let v = attr(e,key),CFGetTypeID(v)==AXUIElementGetTypeID() else{return nil}
    return (v as! AXUIElement)
}
func text(_ e:AXUIElement,_ k:String)->String {attr(e,k) as? String ?? ""}
func bounds(_ e:AXUIElement)->CGRect?{
    bounds(attr(e,"AXPosition"), attr(e,"AXSize"))
}
private func bounds(_ position: CFTypeRef?, _ size: CFTypeRef?) -> CGRect? {
    var p = CGPoint.zero, s = CGSize.zero
    guard let a = position, let b = size,
          CFGetTypeID(a)==AXValueGetTypeID(),CFGetTypeID(b)==AXValueGetTypeID(),
          AXValueGetValue(a as! AXValue,.cgPoint,&p),AXValueGetValue(b as! AXValue,.cgSize,&s),
          s.width>0,s.height>0 else{return nil}
    return CGRect(origin:p,size:s)
}
func label(_ e:AXUIElement)->String{
    for k in ["AXTitle","AXDescription","AXPlaceholderValue"] {
        let s = text(e,k)
        if !s.isEmpty{return s}
    }
    return ""
}

private func waitFor<T>(_ seconds: Double, _ start: (@escaping (T?) -> Void) -> Void) -> T? {
    let done = DispatchSemaphore(value: 0), lock = NSLock()
    var result: T?
    start { value in lock.lock(); result = value; lock.unlock(); done.signal() }
    guard done.wait(timeout: .now() + seconds) == .success else { return nil }
    lock.lock(); defer { lock.unlock() }
    return result
}

/// The app the person is working in. Never Flash itself.
func workingApp() -> NSRunningApplication? {
    let me = getpid()
    if let front = NSWorkspace.shared.frontmostApplication, front.processIdentifier != me { return front }
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    return windows.lazy.compactMap { w -> NSRunningApplication? in
        guard w[kCGWindowLayer as String] as? Int == 0, let pid = w[kCGWindowOwnerPID as String] as? pid_t, pid != me else { return nil }
        return NSRunningApplication(processIdentifier: pid)
    }.first
}

final class Eyes {
    /// The display in the last picture, in global points, and the size of that picture.
    private(set) var currentDisplay = CGMainDisplayID()
    private(set) var display = CGDisplayBounds(CGMainDisplayID())
    private(set) var size = CGSize(width: 1280, height: 800)
    private var filters = [CGDirectDisplayID: SCContentFilter]()
    /// The last picture the model saw.
    private var before: Picture?
    static let width: CGFloat = 1280

    static var allowed: Bool { CGPreflightScreenCaptureAccess() }

    func point(_ x: Double, _ y: Double) -> CGPoint {
        CGPoint(x: display.minX + min(max(x, 0), size.width) * display.width / size.width,
                y: display.minY + min(max(y, 0), size.height) * display.height / size.height)
    }
    func title(_ app: NSRunningApplication?) -> (String, CGRect?) {
        guard let app, AXIsProcessTrusted() else { return ("", nil) }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        guard let window = element(root, "AXFocusedWindow") else { return ("", nil) }
        return (String(text(window, "AXTitle").prefix(120)), bounds(window))
    }
    /// The front app and its focused window, as process and window number.
    func front() -> (Int, Int)? {
        guard AXIsProcessTrusted(), let app = workingApp() else { return nil }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        guard let window = element(root, "AXFocusedWindow") else { return nil }
        let number = windowNumber(window)
        return number > 0 ? (Int(app.processIdentifier), Int(number)) : nil
    }
    /// Kinds of thing worth naming, as the model reads them.
    private static let kinds: [String: String] = [
        "AXButton": "button", "AXLink": "link", "AXTextField": "field", "AXTextArea": "field", "AXSearchField": "field",
        "AXComboBox": "field", "AXCheckBox": "checkbox", "AXRadioButton": "option", "AXPopUpButton": "menu", "AXMenuButton": "menu",
        "AXTab": "tab", "AXSlider": "slider", "AXDisclosureTriangle": "toggle", "AXMenuBarItem": "menubar", "AXMenuItem": "item",
        "AXHeading": "heading", "AXStaticText": "text", "AXImage": "image", "AXCell": "cell", "AXRow": "row", "AXIncrementor": "stepper",
    ]
    private let clock: DateFormatter = {
        let formatter = DateFormatter()
        formatter.timeZone = .autoupdatingCurrent
        formatter.dateFormat = "EEE d MMM HH:mm"
        return formatter
    }()
    let targets = PressTargets()
    private var opened = Set<pid_t>()
    /// The screen as text, faster than any picture: the front window's controls, each with its
    /// name and the middle of it in picture pixels. Reading only, nothing is touched.
    func read(_ app: NSRunningApplication? = workingApp(), exact: Bool = false) -> Any {
        let (name, window) = title(app)
        var seen: Object = ["app": app?.localizedName ?? "Finder", "title": name, "time": clock.string(from: Date()), "items": [String]()]
        guard let app, AXIsProcessTrusted() else { return seen }
        let id = screen(window)
        currentDisplay = id
        display = CGDisplayBounds(id)
        size = CGSize(width: Eyes.width, height: (Eyes.width * display.height / display.width).rounded())
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.05)
        // Chrome and Electron apps build their page tree only for someone who asks.
        if opened.insert(app.processIdentifier).inserted {
            AXUIElementSetAttributeValue(root, "AXManualAccessibility" as CFString, kCFBooleanTrue)
            AXUIElementSetAttributeValue(root, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
        }
        guard let top = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") else { return seen }
        seen["pid"] = Int(app.processIdentifier)
        seen["window"] = Int(windowNumber(top))
        let area = window ?? display
        var controls = [Object](), snapshot = [String: PressTargets.Target]()
        var complete = true
        var listed = Set<String>()
        var queue = [top], items = [String](), visited = 0, texts = 0
        let attributes = ["AXRole", "AXSubrole", "AXProtectedContent", "AXHidden", "AXPosition", "AXSize",
                          "AXTitle", "AXDescription", "AXPlaceholderValue", "AXEnabled", "AXChildren"] as CFArray
        let deadline = ProcessInfo.processInfo.systemUptime + (exact ? 0.45 : 0.18)
        while visited < queue.count, (exact || items.count < 150), visited < 1500, ProcessInfo.processInfo.systemUptime < deadline {
            let e = queue[visited]
            visited += 1
            // One cross-process read per node for metadata. Never request a field value before checking protection.
            var result: CFArray?
            guard AXUIElementCopyMultipleAttributeValues(e, attributes, [], &result) == .success,
                  let row = result as? [AnyObject], row.count == CFArrayGetCount(attributes),
                  let role = row[0] as? String else { complete = false; continue }
            if row[1] as? String == "AXSecureTextField" || row[2] as? Bool == true {
                seen["sensitive"] = true
                continue
            }
            if row[3] as? Bool == true { continue }
            let kind = Eyes.kinds[role]
            if let list = row[10] as? [AXUIElement] {
                let limit = min(200, 1500 - queue.count)
                if list.count > limit { complete = false }
                queue += list.prefix(limit)
            } else if CFGetTypeID(row[10]) == AXValueGetTypeID() {
                var failure = AXError.success
                if !AXValueGetValue(row[10] as! AXValue, .axError, &failure)
                    || (failure != .attributeUnsupported && failure != .noValue) { complete = false }
            } else { complete = false }
            if exact && !PressTargets.roles.contains(role) { continue }
            guard let kind, let frame = bounds(row[4], row[5]), area.contains(CGPoint(x: frame.midX, y: frame.midY)),
                  display.contains(CGPoint(x: frame.midX, y: frame.midY)) else { continue }
            let name = row[6...8].lazy.compactMap { $0 as? String }.first { !$0.isEmpty } ?? ""
            var words = name
            let value = !exact && (kind == "field" || words.isEmpty) ? text(e, "AXValue") : ""
            if words.isEmpty, kind == "text" || kind == "heading" || kind == "cell" { words = value }
            if kind == "field" { words = "\(words) = \"\(value.prefix(60))\"" } else if words.isEmpty { continue }
            if !exact, ["checkbox", "option", "toggle"].contains(kind), let state = attr(e, "AXValue") as? NSNumber {
                words += state.intValue == 0 ? " (unchecked)" : state.intValue == 1 ? " (checked)" : " (mixed)"
            }
            if kind == "text" { texts += 1; if texts > 60 || words.count < 2 { continue } }
            let enabled = row[9] as? Bool
            if enabled == false { words += " (off)" }
            let x = ((frame.midX - display.minX) * size.width / display.width).rounded()
            let y = ((frame.midY - display.minY) * size.height / display.height).rounded()
            if PressTargets.roles.contains(role), enabled == true, !name.isEmpty, name.count <= 96 {
                let key = UUID().uuidString
                snapshot[key] = .init(control: e, window: top, frame: frame, role: role, name: name)
                controls.append(["app": app.localizedName ?? "", "key": key, "x": Int(x), "y": Int(y), "role": role, "label": name, "field": kind == "field",
                                 "left": frame.midX, "top": frame.midY])
            }
            if exact { continue }
            let item = "\(kind) \"\(words.replacingOccurrences(of: "\n", with: " ").prefix(90))\" \(Int(x)) \(Int(y))"
            if listed.insert(item).inserted { items.append(item) }
        }
        targets.remember(snapshot)
        seen["complete"] = complete && visited == queue.count
        seen["controls"] = controls
        seen["items"] = items
        return seen
    }
    private func screen(_ window: CGRect?) -> CGDirectDisplayID {
        var id = CGMainDisplayID(), count: UInt32 = 0
        if let window, !window.isEmpty, !window.isInfinite {
            CGGetDisplaysWithPoint(CGPoint(x: window.midX, y: window.midY), 1, &id, &count)
            if count > 0 { return id }
            CGGetDisplaysWithRect(window, 1, &id, &count)
            if count > 0 { return id }
        }
        if let pointer = CGEvent(source: nil)?.location {
            CGGetDisplaysWithPoint(pointer, 1, &id, &count)
        }
        return count > 0 ? id : CGMainDisplayID()
    }
    private func filter(_ id: CGDirectDisplayID) -> SCContentFilter? {
        if let known = filters[id] { return known }
        let content: SCShareableContent? = waitFor(3) { done in
            SCShareableContent.getExcludingDesktopWindows(false, onScreenWindowsOnly: true) { found, _ in done(found) }
        }
        guard let content, let display = content.displays.first(where: { $0.displayID == id }) else { return nil }
        let made = SCContentFilter(display: display, excludingApplications: content.applications.filter { $0.processID == getpid() }, exceptingWindows: [])
        filters[id] = made
        return made
    }
    func forget() { filters = [:]; before = nil }

    private func shot(_ id: CGDirectDisplayID) -> CGImage? {
        let area = CGDisplayBounds(id), scale = min(1, Eyes.width / area.width)
        let config = SCStreamConfiguration()
        config.width = Int(area.width * scale)
        config.height = Int(area.height * scale)
        config.showsCursor = true
        for _ in 0..<2 {
            guard let filter = filter(id) else { return nil }
            let image: CGImage? = waitFor(2) { done in
                SCScreenshotManager.captureImage(contentFilter: filter, configuration: config) { image, _ in done(image) }
            }
            if let image { display = area; size = CGSize(width: image.width, height: image.height); return image }
            // Displays and windows change. Ask macOS again once.
            forget()
        }
        return nil
    }
    /// The share of sampled pixels that differ. A blinking caret or a spinner stays near zero.
    private static func change(_ a: Data, _ b: Data) -> Double {
        guard a.count == b.count, a.count > 4 else { return 1 }
        return a.withUnsafeBytes { (x: UnsafeRawBufferPointer) in b.withUnsafeBytes { (y: UnsafeRawBufferPointer) in
            var changed = 0, at = 1
            while at < x.count { if abs(Int(x[at]) - Int(y[at])) > 20 { changed += 1 }; at += 28 }
            return Double(changed) / Double(x.count / 28)
        } }
    }
    private func pixels(_ image: CGImage) -> Data { (image.dataProvider?.data as Data?) ?? Data() }

    /// With `settle`, first gives the last step a moment to show, then waits until the picture holds still.
    private func recognize(_ image: CGImage) -> String {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .fast
        request.usesLanguageCorrection = false
        do { try VNImageRequestHandler(cgImage: image).perform([request]) }
        catch { return "" }
        return (request.results ?? []).prefix(100).compactMap { observation -> String? in
            guard let best = observation.topCandidates(1).first, best.confidence >= 0.6 else { return nil }
            let box = observation.boundingBox
            let x = Int((box.midX * CGFloat(image.width)).rounded())
            let y = Int(((1 - box.midY) * CGFloat(image.height)).rounded())
            return "\(best.string.prefix(90)) \(x) \(y)"
        }.joined(separator: "\n")
    }
    func look(settle: Bool, ocr: Bool = false) -> Any {
        let app = workingApp(), (name, window) = title(app)
        var seen: Object = ["app": app?.localizedName ?? "Finder", "title": name, "time": clock.string(from: Date()), "hash": "", "width": 0, "height": 0]
        let id = screen(window)
        guard Eyes.allowed, var image = shot(id) else { return seen }
        var now = pixels(image)
        let started = ProcessInfo.processInfo.systemUptime
        while settle {
            let waited = ProcessInfo.processInfo.systemUptime - started
            if waited > 0.6 { break }
            usleep(35_000)
            guard let next = shot(id) else { break }
            let data = pixels(next), still = Eyes.change(now, data) < 0.004
            image = next
            now = data
            if still, before?.matches(id, image, now) != true || waited > 0.35 { break }
        }
        if before?.matches(id, image, now) != true { before = Picture(id, image, now) }
        guard let before else { return seen }
        if ocr { seen["ocr"] = recognize(image) }
        seen["image"] = before.jpeg
        seen["hash"] = before.hash
        seen["width"] = image.width
        seen["height"] = image.height
        return seen
    }
    /// What Accessibility knows about the control at a point, or about the focused one.
    func spot(_ at: [Double]) -> Any {
        guard AXIsProcessTrusted(), let app = workingApp() else { return Object() }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.15)
        var found: AXUIElement?
        if at.count == 2 {
            let all = AXUIElementCreateSystemWide(), p = point(at[0], at[1])
            AXUIElementSetMessagingTimeout(all, 0.15)
            AXUIElementCopyElementAtPosition(all, Float(p.x), Float(p.y), &found)
        } else { found = element(root, "AXFocusedUIElement") }
        let window = element(root, "AXFocusedWindow")
        var result: Object = ["app": app.localizedName ?? "", "window": window.map { text($0, "AXTitle") } ?? "",
                              "dialog": window.map { ["AXDialog", "AXSystemDialog", "AXSheet"].contains(text($0, "AXSubrole")) || text($0, "AXRole") == "AXSheet" } ?? false]
        // An icon or a word inside a button answers for the button.
        var each = found
        for _ in 0..<4 {
            guard let e = each else { break }
            let role = text(e, "AXRole")
            if result["role"] == nil || PressTargets.roles.contains(role) {
                result["role"] = role
                result["subrole"] = text(e, "AXSubrole")
                result["label"] = label(e)
            }
            if at.isEmpty || PressTargets.roles.contains(role) { break }
            if role == "AXSheet" { result["dialog"] = true }
            each = element(e, "AXParent")
        }
        return result
    }
}

final class Hands {
    /// Marks Flash's own input, so it never counts as the person touching the Mac.
    static let mark: Int64 = 0x464C_4153_48
    private let eyes: Eyes
    private let source = CGEventSource(stateID: .privateState)
    /// Flies the visible cursor there and says how long that takes.
    private let show: (CGPoint, String, String) -> Double
    private var left: CGPoint?
    private var last: CGPoint?
    private let lock = NSCondition()
    private var halted = false
    private var haltedAt = 0.0
    private var apps = [(name: String, url: URL)]()
    private var listed = 0.0

    /// Flash's own pill and cards are left out of every picture, so they must never take one of
    /// Flash's clicks either. Set while the mouse is Flash's.
    var aside: (Bool) -> Void = { _ in }
    private let emit: (CGEvent) -> Void
    init(eyes: Eyes, emit: @escaping (CGEvent) -> Void = { $0.post(tap: .cghidEventTap) },
         show: @escaping (CGPoint, String, String) -> Double) {
        self.eyes = eyes
        self.emit = emit
        self.show = show
        source?.userData = Hands.mark
        // Posting must never freeze the person's own mouse for a moment.
        source?.localEventsSuppressionInterval = 0
    }
    private var lastUserInput = -Double.infinity
    func userInput() {
        lock.lock()
        halted = true
        lock.broadcast()
        lastUserInput = ProcessInfo.processInfo.systemUptime
        lock.unlock()
    }
    private func available() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        let now = ProcessInfo.processInfo.systemUptime
        return now - lastUserInput >= 0.6 && now - haltedAt >= 0.2
    }
    func press(_ key: String) -> Object {
        eyes.targets.press(key) { p in
            guard self.available() else { return false }
            _ = self.show(p, "point", "")
            return self.available()
        }
    }
    /// Process-directed keys are safe to route only when there is one possible window.
    func navigate(_ pid: pid_t, _ number: CGWindowID, _ name: String) -> Object {
        guard ["pageup", "pagedown", "home", "end"].contains(name), let (code, flags) = Hands.combo(name),
              let app = NSRunningApplication(processIdentifier: pid), !app.isActive, !app.isTerminated,
              AXIsProcessTrusted() else { return ["sent": false] }
        let root = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(root, 0.1)
        guard let windows = attr(root, "AXWindows") as? [AXUIElement], windows.count == 1,
              windowNumber(windows[0]) == number, let focused = element(root, "AXFocusedWindow"),
              CFEqual(focused, windows[0]), attr(focused, "AXMinimized") as? Bool == false,
              let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true),
              let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false) else { return ["sent": false] }
        guard available() else { return error("Input paused.") }
        for event in [down, up] {
            event.flags = flags
            event.setIntegerValueField(.eventSourceUserData, value: Hands.mark)
            event.postToPid(pid)
        }
        return ["sent": true]
    }
    func halt() {
        lock.lock()
        halted = true
        haltedAt = ProcessInfo.processInfo.systemUptime
        lock.broadcast()
        lock.unlock()
    }
    private var stopped: Bool { lock.lock(); defer { lock.unlock() }; return halted }
    private func rest(_ seconds: Double) {
        guard seconds > 0 else { return }
        let deadline = Date(timeIntervalSinceNow: seconds)
        lock.lock()
        defer { lock.unlock() }
        while !halted {
            if !lock.wait(until: deadline) { break }
        }
    }

    /// Brings one window of one app to the front, as a task left it.
    func front(_ pid: pid_t, _ number: CGWindowID) -> Any {
        guard AXIsProcessTrusted(), let app = NSRunningApplication(processIdentifier: pid), !app.isTerminated else { return error("that app has closed") }
        guard let window = axWindow(pid, number) else { return error("that window has closed") }
        let root = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(root, 0.3)
        let shown = { self.inFront(app) && element(root, "AXFocusedWindow").map(windowNumber) == number }
        if shown() { return ["note": ""] as Object }
        if attr(window, "AXMinimized") as? Bool == true { AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, kCFBooleanFalse) }
        AXUIElementSetAttributeValue(window, "AXMain" as CFString, kCFBooleanTrue)
        AXUIElementPerformAction(window, "AXRaise" as CFString)
        AXUIElementSetAttributeValue(root, "AXFrontmost" as CFString, kCFBooleanTrue)
        if !inFront(app) { app.activate() }
        let started = ProcessInfo.processInfo.systemUptime
        while !shown(), ProcessInfo.processInfo.systemUptime - started < 0.6 { usleep(12_000) }
        guard shown() else { return error("The task window could not regain focus.") }
        return ["note": ""] as Object
    }
    /// Lays windows out side by side in a grid on the main display, in the order given.
    func tile(_ list: [[Int]]) -> Any {
        guard AXIsProcessTrusted(), let screen = NSScreen.main ?? NSScreen.screens.first, let primary = NSScreen.screens.first else { return error("App control is off") }
        let area = screen.visibleFrame, count = list.count
        guard count > 0 else { return error("No windows to arrange.") }
        let preferred = Int(Double(count).squareRoot().rounded(.up))
        let cols = min(preferred, max(1, Int(area.width / 520)))
        let rows = (count + cols - 1) / cols
        let w = (area.width / CGFloat(cols)).rounded(.down), h = (area.height / CGFloat(rows)).rounded(.down)
        var moved = [[Int]]()
        for (i, item) in list.enumerated() where item.count == 2 {
            guard let window = axWindow(pid_t(item[0]), CGWindowID(item[1])) else { continue }
            let was = bounds(window)
            defer { if bounds(window) != was { moved.append(item) } }
            if attr(window, "AXFullScreen") as? Bool == true { AXUIElementSetAttributeValue(window, "AXFullScreen" as CFString, kCFBooleanFalse); usleep(700_000) }
            var at = CGPoint(x: area.minX + CGFloat(i % cols) * w, y: primary.frame.height - area.maxY + CGFloat(i / cols) * h)
            var size = CGSize(width: w, height: h)
            guard let position = AXValueCreate(.cgPoint, &at), let extent = AXValueCreate(.cgSize, &size) else { continue }
            AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
            AXUIElementSetAttributeValue(window, "AXPosition" as CFString, position)
            AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
        }
        return ["note": "", "moved": moved] as Object
    }

    // A model response can arrive after the person changed windows.
    func scrollHere(_ lines: Int, pid: Int, number: Int) -> Object {
        guard (-30...30).contains(lines), lines != 0, available(), AXIsProcessTrusted(),
              let app = workingApp(), Int(app.processIdentifier) == pid, inFront(app) else { return error("No active window to scroll.") }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        guard let window = element(root, "AXFocusedWindow"), Int(windowNumber(window)) == number, let frame = bounds(window),
              let event = CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 1,
                                  wheel1: Int32(lines * 40), wheel2: 0, wheel3: 0) else { return error("No scroll target.") }
        let point = CGPoint(x: frame.midX, y: frame.midY)
        var hit: AXUIElement?
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.1)
        guard AXUIElementCopyElementAtPosition(system, Float(point.x), Float(point.y), &hit) == .success,
              let hit, let owner = element(hit, "AXWindow"), CFEqual(window, owner),
              inFront(app), available() else { return error("Scroll target moved or is covered.") }
        event.location = point
        event.flags = []
        event.post(tap: .cghidEventTap)
        _ = show(point, "open", "")
        return ["sent": true]
    }

    func act(_ verb: String, _ at: [Double], _ words: String, fresh: Bool = false,
             valid: () -> Bool = { true }) -> Any {
        // A stop that arrived just before this step still ends it.
        lock.lock(); halted = ProcessInfo.processInfo.systemUptime - haltedAt < 0.2; lock.unlock()
        if stopped { return error("stopped") }
        guard available() else { return error("Input paused. Read the screen again.") }
        guard valid() else { return error("The screen changed. Read again.") }
        let points = stride(from: 0, to: at.count - 1, by: 2).map { eyes.point(at[$0], at[$0 + 1]) }
        if verb == "open" {
            let opened = open(words, fresh: fresh)
            if let p = caret() { _ = show(p, "open", "") }
            return opened
        }
        if verb == "appearance" { return appearance(words.lowercased()) }
        guard AXIsProcessTrusted() else { return error("App control is off. They must turn on Flash under Accessibility in System Settings.") }
        let mouse = ["click", "double", "right", "move", "drag", "draw", "scroll"].contains(verb)
        if mouse { aside(true) }
        defer { if mouse { aside(false) } }
        switch verb {
        case "click", "double", "right":
            yield()
            guard click(points[0], verb == "right" ? .right : .left, verb == "double" ? 2 : 1, valid) else {
                return error("Click cancelled. Read the screen again.")
            }
        case "move":
            yield(); fly(points[0], "arrow")
            if !stopped { post(.mouseMoved, points[0], .left) }
        case "drag": yield(); drag(points)
        case "draw": yield(); drag(points, stroke: true)
        case "point":
            rest(show(points[0], "arrow", words))
        case "scroll": yield(); scroll(points[0], Int(at[2]), at.count > 3 ? at[3] : 0)
        case "type":
            if let p = caret() { fly(p, "point") }
            guard !stopped, valid() else { return error("Typing cancelled. Read the screen again.") }
            focus()
            type(words)
        case "key": if let p = caret() { _ = show(p, "point", "") }; return key(words)
        case "hold": return hold(words)
        case "window": return place(words, CGRect(origin: points[0], size: CGSize(width: at[2] * eyes.display.width / eyes.size.width, height: at[3] * eyes.display.height / eyes.size.height)))
        case "quit":
            guard let app = running(words) else { return error("\(words) is not open") }
            app.terminate()
            for _ in 0..<40 where !app.isTerminated && !stopped { usleep(25_000) }
            return ["note": app.isTerminated ? "closed" : "still open, it may be asking something"]
        default: return error("Unknown action")
        }
        return stopped ? error("stopped") : ["note": ""] as Object
    }

    // MARK: Mouse

    /// The person always wins. If they moved the mouse, wait until it rests.
    private func yield() {
        guard let left, let now = CGEvent(source: nil)?.location, hypot(now.x - left.x, now.y - left.y) > 6 else { return }
        var still = now, since = ProcessInfo.processInfo.systemUptime
        while !stopped, ProcessInfo.processInfo.systemUptime - since < 0.6 {
            usleep(40_000)
            let next = CGEvent(source: nil)?.location ?? still
            if hypot(next.x - still.x, next.y - still.y) > 1 { still = next; since = ProcessInfo.processInfo.systemUptime }
        }
        self.left = nil
    }
    private func fly(_ p: CGPoint, _ shape: String) { if !stopped { rest(show(p, shape, "")) } }
    /// Where the keys go: the focused field, else the middle of the front window.
    private func caret() -> CGPoint? {
        guard AXIsProcessTrusted(), let app = workingApp() else { return nil }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        if let field = element(root, "AXFocusedUIElement"), let b = bounds(field), b.width > 2, b.width < 2400, b.height < 400 {
            return CGPoint(x: b.minX + min(b.width / 2, 36), y: b.midY)
        }
        if let window = element(root, "AXFocusedWindow"), let b = bounds(window) { return CGPoint(x: b.midX, y: b.midY) }
        return nil
    }
    private func post(_ kind: CGEventType, _ p: CGPoint, _ button: CGMouseButton, _ count: Int = 0) {
        guard let e = CGEvent(mouseEventSource: source, mouseType: kind, mouseCursorPosition: p, mouseButton: button) else { return }
        e.flags = []
        if count > 0 { e.setIntegerValueField(.mouseEventClickState, value: Int64(count)) }
        // Finder starts a drag only when the mouse says how far it moved.
        if let last {
            e.setIntegerValueField(.mouseEventDeltaX, value: Int64((p.x - last.x).rounded()))
            e.setIntegerValueField(.mouseEventDeltaY, value: Int64((p.y - last.y).rounded()))
        }
        last = p
        left = p
        emit(e)
    }
    private func click(_ p: CGPoint, _ button: CGMouseButton, _ count: Int, _ valid: () -> Bool) -> Bool {
        fly(p, "point")
        if stopped { return false }
        let (down, up): (CGEventType, CGEventType) = button == .right ? (.rightMouseDown, .rightMouseUp) : (.leftMouseDown, .leftMouseUp)
        post(.mouseMoved, p, button)
        rest(0.012)
        guard !stopped, available(), valid() else { return false }
        for n in 1...count {
            if stopped { return false }
            post(down, p, button, n)
            rest(0.018)
            post(up, p, button, n)
        }
        rest(0.06)
        return true
    }
    func drag(_ points: [CGPoint], stroke: Bool = false) {
        guard points.count > 1 else { return }
        fly(points[0], "closed")
        if stopped { return }
        post(.mouseMoved, points[0], .left)
        post(.leftMouseDown, points[0], .left, 1)
        // Drag and drop needs a held press first and a moment over the target at the end.
        rest(stroke ? 0.02 : 0.12)
        var from = points[0]
        path: for to in points.dropFirst() {
            let steps = max(stroke ? 1 : 16, Int(hypot(to.x - from.x, to.y - from.y) / 9))
            for i in 1...steps {
                if stopped { break path }
                let t = CGFloat(i) / CGFloat(steps)
                post(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t), .left)
                rest(stroke ? 0.004 : 0.008)
            }
            from = to
        }
        if !stroke {
            for d in [2.0, -2, 0] where !stopped { post(.leftMouseDragged, CGPoint(x: from.x + d, y: from.y), .left); rest(0.05) }
        }
        // The button always comes back up, even after a stop.
        post(.leftMouseUp, left ?? from, .left, 1)
        if !stopped { _ = show(from, "open", "") }
    }
    private func scroll(_ p: CGPoint, _ lines: Int, _ seconds: Double) {
        fly(p, "open")
        if stopped { return }
        post(.mouseMoved, p, .left)
        let total = min(abs(lines), 2000), sign: Int32 = lines < 0 ? -1 : 1
        let time = seconds > 0 ? min(seconds, 300) : min(0.35, Double(total) * 0.02)
        // Pixels in small steps read as one smooth movement everywhere.
        let frames = max(1, Int(time * 90)), pixels = Double(total) * 40
        var sent = 0.0
        for i in 1...frames {
            if stopped { break }
            let step = pixels * Double(i) / Double(frames) - sent
            sent += step.rounded()
            if let e = CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 1, wheel1: sign * Int32(step.rounded()), wheel2: 0, wheel3: 0) {
                e.location = p
                e.flags = []
                emit(e)
            }
            rest(time / Double(frames))
        }
        rest(0.08)
    }

    // MARK: Keyboard

    /// Keys belong to the app they are working in, never to Flash's own window.
    private func focus() {
        guard NSWorkspace.shared.frontmostApplication?.processIdentifier == getpid(), let app = workingApp() else { return }
        raise(app)
        rest(0.12)
    }
    private func send(_ code: CGKeyCode, _ flags: CGEventFlags, _ down: Bool, repeats: Bool = false) {
        guard let e = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else { return }
        e.flags = flags
        if repeats { e.setIntegerValueField(.keyboardEventAutorepeat, value: 1) }
        emit(e)
    }
    /// Characters a US keyboard has, as (key, shift).
    private static let typed: [UInt16: (CGKeyCode, Bool)] = {
        var m = [UInt16: (CGKeyCode, Bool)]()
        for (name, code) in codes where name.count == 1 { m[name.utf16.first!] = (code, false) }
        for c in "abcdefghijklmnopqrstuvwxyz" { m[String(c).uppercased().utf16.first!] = (codes[String(c)]!, true) }
        for (shifted, plain) in zip("~!@#$%^&*()_+{}|:\"<>?", "`1234567890-=[]\\;',./") { m[String(shifted).utf16.first!] = (codes[String(plain)]!, true) }
        m[32] = (49, false)
        return m
    }()
    func type(_ words: String) {
        // Short text goes key by key, with the real key code and the character together, so apps
        // that read keys (calculators, games, terminals) get the same as apps that read text.
        if words.utf16.count <= 200, words.utf16.allSatisfy({ Hands.typed[$0] != nil || $0 == 10 || $0 == 9 }) {
            for unit in words.utf16 {
                if stopped { break }
                let (code, shift) = unit == 10 ? (36, false) : unit == 9 ? (48, false) : Hands.typed[unit]!
                for down in [true, false] {
                    guard let e = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: down) else { continue }
                    var one = [unit]
                    if unit != 10, unit != 9 { e.keyboardSetUnicodeString(stringLength: 1, unicodeString: &one) }
                    e.flags = shift ? .maskShift : []
                    emit(e)
                }
                rest(unit == 10 ? 0.03 : 0.0025)
            }
            rest(0.04)
            return
        }
        var units = Array(words.utf16)[...]
        while !units.isEmpty, !stopped {
            if units.first == 10 || units.first == 9 {
                let code: CGKeyCode = units.first == 10 ? 36 : 48
                units = units.dropFirst()
                send(code, [], true); send(code, [], false)
                rest(0.03)
                continue
            }
            var part = Array(units.prefix(16).prefix { $0 != 10 && $0 != 9 })
            // Never split an emoji between two events.
            if let end = part.last, (0xD800...0xDBFF).contains(end), part.count > 1 { part.removeLast() }
            units = units.dropFirst(part.count)
            for down in [true, false] {
                guard let e = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down) else { continue }
                e.keyboardSetUnicodeString(stringLength: part.count, unicodeString: part)
                // A fresh event can inherit the last shortcut's modifiers.
                e.flags = []
                emit(e)
            }
            rest(0.005)
        }
        rest(0.04)
    }
    private func key(_ combo: String) -> Any {
        let name = combo.lowercased().replacingOccurrences(of: " ", with: "")
        if let media = Hands.media[name] {
            for down in [true, false] {
                let data = (media << 16) | ((down ? 0xA : 0xB) << 8)
                NSEvent.otherEvent(with: .systemDefined, location: .zero, modifierFlags: NSEvent.ModifierFlags(rawValue: down ? 0xA00 : 0xB00), timestamp: 0,
                                   windowNumber: 0, context: nil, subtype: 8, data1: data, data2: -1)?.cgEvent?.post(tap: .cghidEventTap)
            }
            return ["note": "sent"]
        }
        guard let (code, flags) = Hands.combo(name) else { return error("there is no key called \(combo)") }
        focus()
        if stopped { return error("stopped") }
        send(code, flags, true)
        rest(0.012)
        send(code, flags, false)
        // A shortcut often opens something that must take the next words.
        rest(flags.contains(.maskCommand) ? 0.14 : 0.04)
        return ["note": ""]
    }
    private func hold(_ words: String) -> Any {
        let parts = words.split(separator: " ")
        guard parts.count == 2, let seconds = Double(parts[1]), let (code, flags) = Hands.combo(parts[0].lowercased()) else { return error("say a key and seconds") }
        focus()
        if stopped { return error("stopped") }
        let end = ProcessInfo.processInfo.systemUptime + min(max(seconds, 0.05), 60)
        send(code, flags, true)
        while !stopped, ProcessInfo.processInfo.systemUptime < end {
            rest(0.045)
            if !stopped { send(code, flags, true, repeats: true) }
        }
        send(code, flags, false)
        if stopped { return error("stopped") }
        return ["note": ""]
    }
    static func combo(_ text: String) -> (CGKeyCode, CGEventFlags)? {
        var flags: CGEventFlags = [], name = ""
        for part in text.lowercased().split(separator: "+", omittingEmptySubsequences: false).map({ $0.trimmingCharacters(in: .whitespaces) }) {
            switch part {
            case "cmd", "command", "meta", "super": flags.insert(.maskCommand)
            case "shift": flags.insert(.maskShift)
            case "alt", "option", "opt": flags.insert(.maskAlternate)
            case "ctrl", "control": flags.insert(.maskControl)
            case "fn": flags.insert(.maskSecondaryFn)
            default: name = part
            }
        }
        if name.isEmpty, text.hasSuffix("+") { name = "="; flags.insert(.maskShift) }
        guard let code = codes[name] else { return nil }
        // Arrow keys always carry these two on a real keyboard.
        if (123...126).contains(code) { flags.formUnion([.maskNumericPad, .maskSecondaryFn]) }
        return (code, flags)
    }
    private static let media = ["volumeup": 0, "volumedown": 1, "brightnessup": 2, "brightnessdown": 3, "mute": 7, "playpause": 16, "play": 16, "pause": 16, "next": 17, "previous": 18]
    private static let codes: [String: CGKeyCode] = {
        var m: [String: CGKeyCode] = ["return": 36, "enter": 36, "tab": 48, "space": 49, "delete": 51, "backspace": 51, "esc": 53, "escape": 53,
            "forwarddelete": 117, "home": 115, "end": 119, "pageup": 116, "pagedown": 121, "left": 123, "right": 124, "down": 125, "up": 126,
            "f1": 122, "f2": 120, "f3": 99, "f4": 118, "f5": 96, "f6": 97, "f7": 98, "f8": 100, "f9": 101, "f10": 109, "f11": 103, "f12": 111, "plus": 24, "minus": 27]
        for (i, c) in "asdfhgzxcv_bqweryt123465=97-80]ou[ip_lj'k;\\,/nm.".enumerated() where c != "_" { m[String(c)] = CGKeyCode(i) }
        m["`"] = 50
        return m
    }()

    /// The switch Control Center uses. No app has to be controlled for it.
    private func appearance(_ name: String) -> Any {
        typealias Set = @convention(c) (Bool) -> Void
        guard ["dark", "light"].contains(name) else { return error("appearance is dark or light") }
        guard let kit = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_LAZY),
              let found = dlsym(kit, "SLSSetAppearanceThemeLegacy") else { return error("this macOS does not allow it, use System Settings") }
        unsafeBitCast(found, to: Set.self)(name == "dark")
        return ["note": "sent"]
    }

    // MARK: Apps and windows

    /// Every installed app, so "chrome" finds Google Chrome.
    private func installed() -> [(name: String, url: URL)] {
        let now = ProcessInfo.processInfo.systemUptime
        if !apps.isEmpty, now - listed < 120 { return apps }
        let files = FileManager.default
        var found = [(name: String, url: URL)]()
        for root in ["/Applications", NSHomeDirectory() + "/Applications", "/System/Applications", "/System/Applications/Utilities", "/System/Library/CoreServices", "/Applications/Utilities"] {
            for item in (try? files.contentsOfDirectory(atPath: root)) ?? [] {
                let path = root + "/" + item
                if item.hasSuffix(".app") { found.append((String(item.dropLast(4)), URL(fileURLWithPath: path))) }
                else if root == "/Applications", !item.contains("."), item != "Utilities" {
                    for inner in (try? files.contentsOfDirectory(atPath: path)) ?? [] where inner.hasSuffix(".app") {
                        found.append((String(inner.dropLast(4)), URL(fileURLWithPath: path + "/" + inner)))
                    }
                }
            }
        }
        apps = found
        listed = now
        return found
    }
    static func match<T>(_ wanted: String, _ all: [T], _ name: (T) -> String) -> T? {
        func plain(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }
        var want = plain(wanted)
        if want.hasSuffix("app"), want.count > 3 { want = String(want.dropLast(3)) }
        guard !want.isEmpty else { return nil }
        let names = all.map { plain(name($0)) }
        func pick(_ test: (String) -> Bool) -> T? {
            // The shortest fitting name is the plainest one: "Chrome" is not "Chrome Canary".
            names.indices.filter { test(names[$0]) }.min { names[$0].count < names[$1].count }.map { all[$0] }
        }
        return pick { $0 == want } ?? pick { $0.hasSuffix(want) } ?? pick { $0.hasPrefix(want) } ?? (want.count > 3 ? pick { $0.contains(want) } : nil)
    }
    private func running(_ name: String) -> NSRunningApplication? {
        Hands.match(name, NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular && $0.processIdentifier != getpid() }) { $0.localizedName ?? "" }
    }
    /// macOS can ignore a background app that asks to bring another one forward. Accessibility is not ignored.
    private func raise(_ app: NSRunningApplication) {
        if app.isHidden { app.unhide() }
        app.activate(options: [.activateAllWindows])
        guard AXIsProcessTrusted() else { return }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.4)
        AXUIElementSetAttributeValue(root, "AXFrontmost" as CFString, kCFBooleanTrue)
        guard let window = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") ?? (attr(root, "AXWindows") as? [AXUIElement])?.first else { return }
        if attr(window, "AXMinimized") as? Bool == true { AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, kCFBooleanFalse) }
        AXUIElementPerformAction(window, "AXRaise" as CFString)
    }
    private func inFront(_ app: NSRunningApplication) -> Bool {
        NSWorkspace.shared.frontmostApplication?.processIdentifier == app.processIdentifier
    }
    private func windowed(_ app: NSRunningApplication) -> Bool {
        let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        return all.contains { $0[kCGWindowOwnerPID as String] as? pid_t == app.processIdentifier && $0[kCGWindowLayer as String] as? Int == 0 }
    }
    /// Chrome and its kin open a link in a new window of the running browser when asked.
    private static let windowed = ["com.google.Chrome", "com.google.Chrome.canary", "com.brave.Browser", "com.microsoft.edgemac", "com.vivaldi.Vivaldi", "org.chromium.Chromium"]
    private func open(_ target: String, fresh: Bool = false) -> Any {
        let space = NSWorkspace.shared, options = NSWorkspace.OpenConfiguration()
        options.activates = true
        var opened: NSRunningApplication?, failure: String?, page: String?
        var link = URL(string: target).flatMap { $0.scheme == nil ? nil : $0 }
        if link == nil, target.contains("."), !target.contains(" "), Hands.match(target, installed(), { $0.name }) == nil { link = URL(string: "https://" + target) }
        if let link, link.scheme?.hasPrefix("http") == true || link.scheme == "x-apple.systempreferences" || link.scheme == "mailto" {
            let browser = link.scheme?.hasPrefix("http") == true ? Chrome.application ?? space.urlForApplication(toOpen: link) : nil
            let running = browser.flatMap { url in space.runningApplications.first { $0.bundleURL == url } }
            if let running { page = eyes.title(running).0 }
            // Beside other tasks, a page gets a window of its own, so neither task loses its place.
            if fresh, let browser, let running, let id = running.bundleIdentifier, Hands.windowed.contains(id) {
                let root = AXUIElementCreateApplication(running.processIdentifier)
                let before = Set((attr(root, "AXWindows") as? [AXUIElement] ?? []).map(windowNumber))
                options.createsNewApplicationInstance = true
                Chrome.open(link, in: browser, configuration: options) { _, _ in }
                let started = ProcessInfo.processInfo.systemUptime
                while !stopped, ProcessInfo.processInfo.systemUptime - started < 5 {
                    if let top = element(root, "AXFocusedWindow"), windowNumber(top) != 0, !before.contains(windowNumber(top)) {
                        if !inFront(running) { raise(running) }
                        while !stopped, ProcessInfo.processInfo.systemUptime - started < 5, ["", "New Tab", "Untitled"].contains(eyes.title(running).0) { usleep(25_000) }
                        guard !stopped, inFront(running), windowed(running),
                              let current = element(root, "AXFocusedWindow"), CFEqual(top, current) else { return error("New window lost focus.") }
                        return ["note": "\(running.localizedName ?? target) opened it in a new window"]
                    }
                    usleep(25_000)
                }
                return error("the new window did not show")
            }
            let result: (NSRunningApplication?, String?)? = waitFor(8) { done in
                let finish: (NSRunningApplication?, Error?) -> Void = { done(($0, $1?.localizedDescription)) }
                if let browser { Chrome.open(link, in: browser, configuration: options, completion: finish) }
                else { space.open(link, configuration: options, completionHandler: finish) }
            }
            (opened, failure) = result ?? (nil, "it took too long")
        } else if link != nil {
            return error("only web links, mail and System Settings links can be opened")
        } else {
            guard let app = Hands.match(target, installed(), { $0.name }) else { return error("no app called \(target) is installed") }
            let result: (NSRunningApplication?, String?)? = waitFor(12) { done in
                space.openApplication(at: app.url, configuration: options) { done(($0, $1?.localizedDescription)) }
            }
            (opened, failure) = result ?? (nil, "it took too long")
        }
        guard let app = opened, failure == nil else { return error(failure ?? "it did not open") }
        // Not done until the person can see it.
        let started = ProcessInfo.processInfo.systemUptime
        var raised = 0.0
        while !stopped {
            let waited = ProcessInfo.processInfo.systemUptime - started
            if inFront(app), windowed(app) {
                // A new page takes its name once it starts to show. That is the moment to look.
                while let page, !stopped, ProcessInfo.processInfo.systemUptime - started < 2.5, [page, "", "New Tab", "Untitled"].contains(eyes.title(app).0) { usleep(25_000) }
                guard !stopped, inFront(app) else { return error("The app lost focus.") }
                return ["note": "\(app.localizedName ?? target) is in front"]
            }
            if waited > 4 { break }
            if !inFront(app) || waited > 1, waited - raised > 0.25 { raised = waited; raise(app) }
            usleep(20_000)
        }
        return error(inFront(app) ? "The app has no visible window." : "The app did not come to the front.")
    }
    private func place(_ name: String, _ frame: CGRect) -> Any {
        guard let app = name.isEmpty ? workingApp() : running(name) else { return error("\(name) is not open") }
        raise(app)
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.5)
        guard let window = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") else { return error("it has no window") }
        var at = frame.origin, size = frame.size
        guard let position = AXValueCreate(.cgPoint, &at), let extent = AXValueCreate(.cgSize, &size) else { return error("bad size") }
        // Size, move, size again. Some apps limit the size by where the window was.
        AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
        let moved = AXUIElementSetAttributeValue(window, "AXPosition" as CFString, position) == .success
        AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
        return moved ? ["note": ""] as Object : error("the window did not move")
    }
}
