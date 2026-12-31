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
@_silgen_name("_AXUIElementCreateWithRemoteToken") private func axRemote(_ token: CFData) -> Unmanaged<AXUIElement>?
func axWindow(_ pid: pid_t, _ number: CGWindowID) -> AXUIElement? {
    guard pid > 0, pid != getpid() else { return nil }
    let root = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(root, 0.6)
    if let here = (attr(root, "AXWindows") as? [AXUIElement])?.first(where: { windowNumber($0) == number }) { return here }
    return shownAnywhere(pid).contains(number) ? elsewhere(pid).first { windowNumber($0) == number } : nil
}
/// The app's own windows as the window server knows them, on every Space. Accessibility lists only
/// the Space in front, and a window it left out was taken for a closed one.
private func shownAnywhere(_ pid: pid_t) -> Set<CGWindowID> {
    let all = CGWindowListCopyWindowInfo([.optionAll, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
    return Set(all.compactMap { $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0 ? $0[kCGWindowNumber as String] as? CGWindowID : nil })
}
/// Windows of an app on other Spaces, found by the numbers an app gives its elements. About 20 ms.
private func elsewhere(_ pid: pid_t) -> [AXUIElement] {
    var token = Data(count: 20)
    token.withUnsafeMutableBytes { bytes in
        bytes.storeBytes(of: pid, toByteOffset: 0, as: pid_t.self)
        bytes.storeBytes(of: 0x636f_636f, toByteOffset: 8, as: Int32.self)
    }
    var found = [AXUIElement]()
    let until = ProcessInfo.processInfo.systemUptime + 0.25
    for id in 0..<UInt64(1000) where ProcessInfo.processInfo.systemUptime < until {
        token.withUnsafeMutableBytes { $0.storeBytes(of: id, toByteOffset: 12, as: UInt64.self) }
        guard let e = axRemote(token as CFData)?.takeRetainedValue() else { continue }
        AXUIElementSetMessagingTimeout(e, 0.1)
        if ["AXStandardWindow", "AXDialog"].contains(text(e, "AXSubrole")) { AXUIElementSetMessagingTimeout(e, 0.6); found.append(e) }
    }
    return found
}
/// Every real window of an app, on any Space.
func windows(_ pid: pid_t) -> [AXUIElement] {
    guard pid > 0, pid != getpid() else { return [] }
    let root = AXUIElementCreateApplication(pid)
    AXUIElementSetMessagingTimeout(root, 0.6)
    let here = (attr(root, "AXWindows") as? [AXUIElement] ?? []).filter { windowNumber($0) != 0 }
    return here.isEmpty ? elsewhere(pid) : here
}
// Self AX calls enter AppKit synchronously on the caller, including WebKit's main-only API.
func isFlashElement(_ e: AXUIElement) -> Bool {
    var pid: pid_t = 0
    return AXUIElementGetPid(e, &pid) == .success && pid == getpid()
}
func attr(_ e:AXUIElement,_ key:String)->CFTypeRef?{
    guard !isFlashElement(e) else { return nil }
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

/// Individual AX messages have timeouts, but a remote window can stall
/// across many messages. Only observations may outlive their caller.
final class WindowReads {
    private let slots: DispatchSemaphore
    init(limit: Int = 8) { slots = DispatchSemaphore(value: limit) }

    func read(timeout: Double = 2, _ inspect: @escaping () -> Object) -> Object {
        guard slots.wait(timeout: .now()) == .success else {
            return error("Too many pending window reads. Try again.")
        }
        let result: Object? = waitFor(timeout) { done in
            DispatchQueue.global(qos: .userInitiated).async { [slots] in
                let scene = inspect()
                slots.signal()
                done(scene)
            }
        }
        return result ?? error("The task window did not respond. Read it again.")
    }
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
    static let width = Picture.targetWidth

    static var allowed: Bool { CGPreflightScreenCaptureAccess() }

    func point(_ x: Double, _ y: Double) -> CGPoint {
        CGPoint(x: display.minX + min(max(x, 0), size.width) * display.width / size.width,
                y: display.minY + min(max(y, 0), size.height) * display.height / size.height)
    }
    /// A place on the screen in the same pixels as the list.
    func pixel(_ p: CGPoint) -> [Int] {
        guard display.width > 0, display.height > 0, display.contains(p) else { return [] }
        return [Int((p.x - display.minX) * size.width / display.width), Int((p.y - display.minY) * size.height / display.height)]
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
        // An open menu takes the focus from every window. The window under it is still the one in front.
        guard let window = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") else { return nil }
        let number = windowNumber(window)
        return number > 0 ? (Int(app.processIdentifier), Int(number)) : nil
    }
    /// The display and window the live stream may start on. Never while a password field has the keys.
    func watchable() -> (CGDirectDisplayID, [Int])? {
        guard let (pid, number) = front() else { return nil }
        let root = AXUIElementCreateApplication(pid_t(pid))
        AXUIElementSetMessagingTimeout(root, 0.1)
        if let field = element(root, "AXFocusedUIElement"), PressTargets.protected(field) { return nil }
        return (screen(element(root, "AXFocusedWindow").flatMap { bounds($0) }), [pid, number])
    }
    func reuse(_ scene: Object) -> Object? {
        guard let (id, target) = watchable(), scene["pid"] as? Int == target[0], scene["window"] as? Int == target[1],
              scene["display"] as? CGDirectDisplayID == id else { return nil }
        currentDisplay = id
        display = CGDisplayBounds(id)
        size = CGSize(width: Eyes.width, height: (Eyes.width * display.height / display.width).rounded())
        var current = scene
        current["time"] = clock.string(from: Date())
        current["pointer"] = CGEvent(source: nil).map { pixel($0.location) }
        current["prepared"] = true
        return current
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
    let targets: PressTargets
    init(targets: PressTargets = PressTargets()) { self.targets = targets }

    /// A task can inspect its own window without changing focus or the
    /// foreground display transform. Only the locked target store is shared.
    private let windowReads = WindowReads()

    func readWindow(_ pid: pid_t, _ number: CGWindowID) -> Object {
        windowReads.read { [self] in inspectWindow(pid, number) }
    }

    private func inspectWindow(_ pid: pid_t, _ number: CGWindowID) -> Object {
        guard pid > 0, pid != getpid(), number > 0, AXIsProcessTrusted(),
              let app = NSRunningApplication(processIdentifier: pid), !app.isTerminated,
              let window = axWindow(pid, number), attr(window, "AXMinimized") as? Bool == false,
              let frame = bounds(window) else { return error("Task window unavailable.") }
        let reader = Eyes(targets: targets)
        guard let scene = reader.read(app, bound: window) as? Object,
              scene["window"] as? Int == Int(number), bounds(window) == frame,
              windowNumber(window) == number, !app.isTerminated else {
            return error("Task window changed during read.")
        }
        return scene
    }
    private var opened = Set<pid_t>()

    /// Ask Chromium to expose its tree while the person is still speaking.
    /// The decision itself always reads the current values and geometry.
    func prepareTree(_ pid: pid_t) {
        guard !opened.contains(pid), AXIsProcessTrusted() else { return }
        let root = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(root, 0.05)
        let manual = AXUIElementSetAttributeValue(root, "AXManualAccessibility" as CFString, kCFBooleanTrue)
        let enhanced = AXUIElementSetAttributeValue(root, "AXEnhancedUserInterface" as CFString, kCFBooleanTrue)
        if manual != .cannotComplete && enhanced != .cannotComplete { opened.insert(pid) }
    }
    static func twitterHome(_ node: AXUIElement, key: String = "AXDocument") -> Bool {
        guard let document = attr(node, key),
              let url = (document as? URL) ?? (document as? String).flatMap({ URL(string: $0) }),
              let host = url.host?.lowercased() else { return false }
        return url.scheme == "https" && ["x.com", "twitter.com", "www.x.com", "www.twitter.com"].contains(host)
            && url.path == "/home"
    }

    /// The screen as text, faster than any picture: the front window's controls, each with its
    /// name and the middle of it in picture pixels. Reading only, nothing is touched.
    func read(_ app: NSRunningApplication? = workingApp(), exact: Bool = false, budget: Double? = nil, feed: Bool = false, bound: AXUIElement? = nil, prepare: Bool = true, observe: ((CGDirectDisplayID, [Int]) -> Void)? = nil) -> Any {
        if let app, app.processIdentifier <= 0 || app.processIdentifier == getpid() { return error("Flash cannot inspect its settings as a work window.") }
        let (name, window) = bound.map { (String(text($0, "AXTitle").prefix(120)), bounds($0)) } ?? title(app)
        var seen: Object = ["app": app?.localizedName ?? "Finder", "title": name, "time": clock.string(from: Date()), "items": [String]()]
        if let p = CGEvent(source: nil)?.location { seen["pointer"] = pixel(p) }
        guard let app, AXIsProcessTrusted() else { return seen }
        let id = screen(window)
        currentDisplay = id
        display = CGDisplayBounds(id)
        size = CGSize(width: Eyes.width, height: (Eyes.width * display.height / display.width).rounded())
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.05)
        if bound == nil && prepare { prepareTree(app.processIdentifier) }
        guard let top = bound ?? element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") else { return seen }
        seen["pid"] = Int(app.processIdentifier)
        if feed && Eyes.twitterHome(top) { seen["feed"] = true }
        let number = Int(windowNumber(top))
        seen["window"] = number
        if number > 0 { observe?(id, [Int(app.processIdentifier), number]) }
        let area = window ?? display
        var controls = [Object](), snapshot = [String: PressTargets.Target]()
        var complete = true
        var listed = Set<String>()
        var queue = [top], items = [String](), visited = 0, texts = 0
        let attributes = ["AXRole", "AXSubrole", "AXProtectedContent", "AXHidden", "AXPosition", "AXSize",
                          "AXTitle", "AXDescription", "AXPlaceholderValue", "AXEnabled", "AXChildren"] as CFArray
        let fieldAttributes = ["AXValue", "AXFocused", "AXSelectedTextRange"] as CFArray
        let started = ProcessInfo.processInfo.systemUptime
        let deadline = started + (budget ?? (exact ? 0.45 : 0.35))
        if !exact, bound == nil || app.isActive {
            for (e, name, frame, on) in Eyes.openMenu(app.processIdentifier) {
                let x = ((frame.midX - display.minX) * size.width / display.width).rounded(), y = ((frame.midY - display.minY) * size.height / display.height).rounded()
                if items.isEmpty { items.append("A menu is open. Press one of its items, or key esc closes it:") }
                items.append("item \"\(name.prefix(90))\(on ? "" : " (off)")\" \(Int(x)) \(Int(y))")
                guard on else { continue }
                let key = UUID().uuidString
                snapshot[key] = .init(control: e, window: top, frame: frame, role: "AXMenuItem", name: name)
                controls.append(["app": app.localizedName ?? "", "key": key, "x": Int(x), "y": Int(y), "role": "AXMenuItem", "label": name, "field": false, "left": frame.midX, "top": frame.midY])
            }
            seen["menu"] = !items.isEmpty
        }
        while visited < queue.count, (exact || items.count < 220), visited < 4000, ProcessInfo.processInfo.systemUptime < deadline {
            let e = queue[visited]
            visited += 1
            // One cross-process read per node for metadata. Never request a field value before checking protection.
            var result: CFArray?
            guard !isFlashElement(e), AXUIElementCopyMultipleAttributeValues(e, attributes, [], &result) == .success,
                  let row = result as? [AnyObject], row.count == CFArrayGetCount(attributes),
                  let role = row[0] as? String else { complete = false; continue }
            if row[1] as? String == "AXSecureTextField" || row[2] as? Bool == true {
                seen["sensitive"] = true
                continue
            }
            if row[3] as? Bool == true { continue }
            if role == "AXWebArea" {
                if feed && Eyes.twitterHome(e, key: "AXURL") { seen["feed"] = true }
                if seen["webHost"] == nil, let value = attr(top, "AXDocument"),
                   let document = (value as? URL) ?? (value as? String).flatMap({ URL(string: $0) }),
                   ["https", "http"].contains(document.scheme) {
                    seen["webHost"] = document.host?.lowercased()
                }
            }
            let kind = Eyes.kinds[role]
            if let list = row[10] as? [AXUIElement] {
                let limit = min(300, 4000 - queue.count)
                if list.count > limit { complete = false }
                queue += list.prefix(limit)
            } else if CFGetTypeID(row[10]) == AXValueGetTypeID() {
                var failure = AXError.success
                if !AXValueGetValue(row[10] as! AXValue, .axError, &failure)
                    || (failure != .attributeUnsupported && failure != .noValue) { complete = false }
            } else { complete = false }
            if exact && !PressTargets.roles.contains(role) { continue }
            guard let kind, let frame = bounds(row[4], row[5]), area.contains(CGPoint(x: frame.midX, y: frame.midY)),
                  display.contains(CGPoint(x: frame.midX, y: frame.midY)),
                  // Scrolled out of view, a browser squashes it flat against the edge of the page.
                  frame.width >= 3, frame.height >= 3 else { continue }
            let name = row[6...8].lazy.compactMap { $0 as? String }.first { !$0.isEmpty } ?? ""
            var words = name
            var value = ""
            var selection: String?
            if !exact && kind == "field" {
                // Fetch the range with the existing value read, only after the protection check.
                var values: CFArray?
                if AXUIElementCopyMultipleAttributeValues(e, fieldAttributes, [], &values) == .success,
                   let field = values as? [AnyObject], field.count == 3 {
                    value = field[0] as? String ?? ""
                    selection = Eyes.focusedSelection(field)
                } else {
                    value = text(e, "AXValue")
                }
            } else if !exact && words.isEmpty {
                value = text(e, "AXValue")
            }
            if words.isEmpty, kind == "text" || kind == "heading" || kind == "cell" { words = value }
            if kind == "field" { words = "\(words.prefix(60)) = \"\(Eyes.ends(value))\"" } else if words.isEmpty { continue }
            if !exact, ["checkbox", "option", "toggle"].contains(kind), let state = attr(e, "AXValue") as? NSNumber {
                words += state.intValue == 0 ? " (unchecked)" : state.intValue == 1 ? " (checked)" : " (mixed)"
            }
            if kind == "text" { texts += 1; if texts > 60 || words.count < 2 { continue } }
            let enabled = row[9] as? Bool
            if enabled == false { words += " (off)" }
            let x = ((frame.midX - display.minX) * size.width / display.width).rounded()
            let y = ((frame.midY - display.minY) * size.height / display.height).rounded()
            if let selection { seen["selection"] = "Focused field at \(Int(x)) \(Int(y)), \(selection)" }
            if PressTargets.roles.contains(role), enabled == true, !name.isEmpty, name.count <= 400 {
                let key = UUID().uuidString
                snapshot[key] = .init(control: e, window: top, frame: frame, role: role, name: name)
                controls.append(["app": app.localizedName ?? "", "key": key, "x": Int(x), "y": Int(y), "role": role, "label": name, "field": kind == "field",
                                 "left": frame.midX, "top": frame.midY])
            }
            if exact { continue }
            let item = "\(kind) \"\(words.replacingOccurrences(of: "\n", with: " ").prefix(kind == "field" ? 190 : kind == "text" ? 360 : 90))\" \(Int(x)) \(Int(y))"
            if listed.insert(item).inserted { items.append(item) }
        }
        targets.remember(snapshot)
        seen["complete"] = complete && visited == queue.count
        seen["controls"] = controls
        seen["items"] = items
        return seen
    }
    /// The items of a menu that is open now: a right click, a drop-down or the menu bar. Such a menu
    /// is in no window, so the window's own list never shows it.
    static func openMenu(_ pid: pid_t) -> [(AXUIElement, String, CGRect, Bool)] {
        let all = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.15)
        for info in all where info[kCGWindowLayer as String] as? Int == Int(CGWindowLevelForKey(.popUpMenuWindow)) && info[kCGWindowOwnerPID as String] as? pid_t == pid {
            guard let box = (info[kCGWindowBounds as String] as? NSDictionary).flatMap({ CGRect(dictionaryRepresentation: $0) }), box.width > 20, box.height > 10 else { continue }
            var hit: AXUIElement?
            guard AXUIElementCopyElementAtPosition(system, Float(box.midX), Float(box.minY + min(16, box.height / 2)), &hit) == .success else { continue }
            var each = hit
            for _ in 0..<4 {
                guard let e = each else { break }
                if text(e, "AXRole") == "AXMenu" {
                    return (attr(e, "AXChildren") as? [AXUIElement] ?? []).prefix(60).compactMap { item in
                        let name = text(item, "AXTitle")
                        guard !name.isEmpty, let frame = bounds(item), frame.height > 2 else { return nil }
                        return (item, name, frame, attr(item, "AXEnabled") as? Bool != false)
                    }
                }
                each = element(e, "AXParent")
            }
        }
        return []
    }
    /// A long text by its beginning and its end, where typed words show up.
    static func ends(_ value: String) -> String {
        value.count <= 110 ? value : value.prefix(40) + " … " + value.suffix(64)
    }
    static func focusedSelection(_ field: [AnyObject]) -> String? {
        guard field.count == 3, field[1] as? Bool == true else { return nil }
        var range = CFRange()
        guard let contents = field[0] as? String, CFGetTypeID(field[2]) == AXValueGetTypeID(),
              AXValueGetValue(field[2] as! AXValue, .cfRange, &range),
              let description = selection(range, in: contents) else { return "selection unavailable" }
        return description
    }
    static func selection(_ range: CFRange, in value: String) -> String? {
        let size = value.utf16.count
        guard range.location >= 0, range.length >= 0, range.location <= size,
              range.length <= size - range.location else { return nil }
        if range.length == 0 { return "cursor at \(range.location) of \(size) UTF-16 units" }
        if range.length == size { return "all text selected" }
        return "selected \(range.location)..<\(range.location + range.length) of \(size) UTF-16 units"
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
    /// `width` asks for a smaller copy, when several pictures travel together.
    func look(_ frame: VisualFrame, ocr: Bool, width: Int? = nil) -> Object {
        let picture = frame.picture
        guard Eyes.allowed, picture.display == currentDisplay,
              picture.width == Int(size.width), picture.height == Int(size.height) else { return [:] }
        var seen: Object = ["image": picture.jpeg, "hash": picture.hash, "width": picture.width,
                            "height": picture.height, "sequence": frame.sequence, "major": frame.major,
                            "age_ms": Int(max(0, ScreenChanges.now - frame.captured) * 1000)]
        if ocr { seen["ocr"] = recognize(frame.image) }
        if let width, width < picture.width, let small = Picture.small(frame.image, width: width) {
            seen["image"] = small
            seen["width"] = width
            seen["height"] = picture.height * width / picture.width
        }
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
    var patience = 4.0
    /// The person touched the mouse or keyboard: let them finish, then go on. Never an error by itself.
    private func available(wait: Double) -> Bool {
        let until = ProcessInfo.processInfo.systemUptime + wait
        while !available() {
            lock.lock(); let now = ProcessInfo.processInfo.systemUptime, stopping = now - haltedAt < 0.2; lock.unlock()
            if stopping || now > until { return false }
            usleep(30_000)
        }
        return true
    }
    private func available() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        let now = ProcessInfo.processInfo.systemUptime
        return now - lastUserInput >= 0.6 && now - haltedAt >= 0.2
    }
    func press(_ key: String) -> Object {
        eyes.targets.press(key, hover: { self.post(.mouseMoved, $0, .left) }) { p in
            guard self.available(wait: patience) else { return false }
            _ = self.show(p, "point", "")
            return self.available()
        }
    }
    /// Asks the page itself for a control by name, also far outside the view, and has it scroll there.
    /// Scrolling to look for it screen by screen took up to forty seconds.
    func seek(_ name: String, pid: Int, number: Int) -> Object {
        guard pid != Int(getpid()), !name.isEmpty, AXIsProcessTrusted(), let app = NSRunningApplication(processIdentifier: pid_t(pid)) else { return ["found": false] }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.3)
        guard let window = [element(root, "AXFocusedWindow"), element(root, "AXMainWindow")].compactMap({ $0 }).first(where: { Int(windowNumber($0)) == number }) else { return ["found": false] }
        func plain(_ s: String) -> String { " " + s.lowercased().split { !$0.isLetter && !$0.isNumber }.joined(separator: " ") + " " }
        var queue = [window], page: AXUIElement?, steps = 0
        while !queue.isEmpty, page == nil, steps < 400 {
            let e = queue.removeFirst(); steps += 1
            if text(e, "AXRole") == "AXWebArea" { page = e } else { queue += attr(e, "AXChildren") as? [AXUIElement] ?? [] }
        }
        guard let page else { return ["found": false] }
        let ask: [String: Any] = ["AXDirection": "AXDirectionNext", "AXSearchKey": "AXAnyTypeSearchKey", "AXResultsLimit": 40,
                                  "AXImmediateDescendantsOnly": false, "AXVisibleOnly": false, "AXSearchText": name]
        var value: CFTypeRef?
        guard AXUIElementCopyParameterizedAttributeValue(page, "AXUIElementsForSearchPredicate" as CFString, ask as CFDictionary, &value) == .success,
              let found = value as? [AXUIElement] else { return ["found": false] }
        // Words inside a control answer for the control around them.
        for hit in found {
            var each: AXUIElement? = hit
            for _ in 0..<4 {
                guard let e = each else { break }
                if PressTargets.roles.contains(text(e, "AXRole")), plain(label(e)).contains(plain(name)), !PressTargets.protected(e) {
                    return ["found": AXUIElementPerformAction(e, "AXScrollToVisible" as CFString) == .success]
                }
                each = element(e, "AXParent")
            }
        }
        return ["found": false]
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
    /// Only a real stop. A hand on the mouse does not end something that needs no pointer.
    private func halted(since: Double) -> Bool { lock.lock(); defer { lock.unlock() }; return haltedAt > since }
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
        let shown = { self.inFront(app) && (element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow")).map(windowNumber) == number }
        if shown() { return ["note": ""] as Object }
        if attr(window, "AXMinimized") as? Bool == true { AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, kCFBooleanFalse) }
        AXUIElementSetAttributeValue(window, "AXMain" as CFString, kCFBooleanTrue)
        AXUIElementPerformAction(window, "AXRaise" as CFString)
        AXUIElementSetAttributeValue(root, "AXFrontmost" as CFString, kCFBooleanTrue)
        if !inFront(app) { app.activate() }
        let started = ProcessInfo.processInfo.systemUptime
        var forced = false
        while !shown(), ProcessInfo.processInfo.systemUptime - started < 1.2 {
            if !forced, ProcessInfo.processInfo.systemUptime - started > 0.15 { forced = true; Hands.summon(pid, number) }
            usleep(12_000)
        }
        guard shown() else { return error("The task window could not regain focus.") }
        return ["note": ""] as Object
    }
    /// Brings one window forward through the window server, from any Space, when the polite way was ignored.
    private static func summon(_ pid: pid_t, _ number: CGWindowID) {
        typealias Process = @convention(c) (pid_t, UnsafeMutablePointer<ProcessSerialNumber>) -> OSStatus
        typealias Front = @convention(c) (UnsafeMutablePointer<ProcessSerialNumber>, CGWindowID, UInt32) -> CGError
        typealias Post = @convention(c) (UnsafeMutablePointer<ProcessSerialNumber>, UnsafeMutablePointer<UInt8>) -> CGError
        guard let kit = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_LAZY),
              let process = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "GetProcessForPID"),
              let front = dlsym(kit, "_SLPSSetFrontProcessWithOptions"), let post = dlsym(kit, "SLPSPostEventRecordTo") else { return }
        var psn = ProcessSerialNumber()
        guard unsafeBitCast(process, to: Process.self)(pid, &psn) == noErr else { return }
        _ = unsafeBitCast(front, to: Front.self)(&psn, number, 0x200)
        for kind in [UInt8(1), 2] {
            var record = [UInt8](repeating: 0, count: 0xf8)
            record[0x04] = 0xf8; record[0x08] = kind; record[0x3a] = 0x10
            for i in 0x20..<0x30 { record[i] = 0xff }
            withUnsafeBytes(of: number) { for (i, byte) in $0.enumerated() { record[0x3c + i] = byte } }
            _ = unsafeBitCast(post, to: Post.self)(&psn, &record)
        }
        if let window = axWindow(pid, number) { AXUIElementPerformAction(window, "AXRaise" as CFString) }
    }
    /// Closes windows Flash opened itself, by their own close button. Never one that holds unsaved work open.
    func close(_ list: [[Int]]) -> Object {
        var closed = 0
        for item in list where item.count == 2 {
            guard let window = axWindow(pid_t(item[0]), CGWindowID(item[1])), let button = element(window, "AXCloseButton") else { continue }
            switch PressTargets.dispatch(button) {
            case .dispatched: closed += 1
            case .refused: continue
            case .uncertain: return PressTargets.result(.uncertain, note: "")
            }
        }
        return ["closed": closed]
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
        var moved = [[Int]](), placements = [(AXUIElement, CGRect)]()
        for (i, item) in list.enumerated() where item.count == 2 {
            guard let window = axWindow(pid_t(item[0]), CGWindowID(item[1])) else { continue }
            let was = bounds(window)
            if attr(window, "AXMinimized") as? Bool == true { AXUIElementSetAttributeValue(window, "AXMinimized" as CFString, kCFBooleanFalse) }
            defer { if bounds(window) != was { moved.append(item) } }
            if attr(window, "AXFullScreen") as? Bool == true { AXUIElementSetAttributeValue(window, "AXFullScreen" as CFString, kCFBooleanFalse); usleep(700_000) }
            var at = CGPoint(x: area.minX + CGFloat(i % cols) * w, y: primary.frame.height - area.maxY + CGFloat(i / cols) * h)
            var size = CGSize(width: w, height: h)
            if count == 3, cols == 2 {
                at = CGPoint(x: area.minX + (i == 0 ? 0 : w), y: primary.frame.height - area.maxY + (i == 2 ? h : 0))
                if i == 0 { size.height = area.height }
            }
            guard let position = AXValueCreate(.cgPoint, &at), let extent = AXValueCreate(.cgSize, &size) else { continue }
            AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
            AXUIElementSetAttributeValue(window, "AXPosition" as CFString, position)
            AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
            placements.append((window, CGRect(origin: at, size: size)))
        }
        guard !placements.isEmpty else { return error("Those windows have closed.") }
        for (window, _) in placements.reversed() { AXUIElementPerformAction(window, "AXRaise" as CFString) }
        let until = ProcessInfo.processInfo.systemUptime + 0.5
        repeat {
            if placements.count == count && placements.allSatisfy({ window, target in
                guard let frame = bounds(window), attr(window, "AXMinimized") as? Bool != true else { return false }
                return abs(frame.minX - target.minX) <= 8 && abs(frame.minY - target.minY) <= 8 &&
                    // Terminals and browsers round their size or have a smallest one.
                    abs(frame.width - target.width) <= 80 && abs(frame.height - target.height) <= 80
            }) { return ["note": "", "moved": moved] as Object }
            usleep(20_000)
        } while ProcessInfo.processInfo.systemUptime < until
        // An app with a smallest size overlaps its neighbour a little. That is still the layout they asked for.
        return ["note": placements.count == count ? "some windows keep a smallest size, so they overlap a little" : "\(count - placements.count) of the windows had closed", "moved": moved] as Object
    }

    func installs(_ name: String) -> Bool { name.contains(".") && !name.contains(" ") || Hands.match(name, installed(), { $0.name }) != nil }

    /// Puts the window in front at a place of its own screen and reads its frame back.
    func arrange(_ place: String, expected: [Int]?) -> Any {
        guard AXIsProcessTrusted(), available(), let app = workingApp(), let primary = NSScreen.screens.first else { return error("App control is off") }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.5)
        guard let window = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow"), let was = bounds(window) else { return error("There is no window to move.") }
        guard let expected, expected == [Int(app.processIdentifier), Int(windowNumber(window))],
              expected[1] > 0, inFront(app) else { return error("The active window changed.") }
        if attr(window, "AXFullScreen") as? Bool == true { return error("Leave full screen first.") }
        let middle = CGPoint(x: was.midX, y: primary.frame.height - was.midY)
        let area = (NSScreen.screens.first { $0.frame.contains(middle) } ?? primary).visibleFrame
        var size = CGSize(width: area.width, height: area.height), x = area.minX, top = area.maxY
        switch place {
        case "left": size.width = (area.width / 2).rounded(.down)
        case "right": size.width = (area.width / 2).rounded(.down); x = area.maxX - size.width
        case "full": break
        case "center": size = was.size; x = area.midX - size.width / 2; top = area.midY + size.height / 2
        default: return error("Places are left, right, full and center.")
        }
        var at = CGPoint(x: x, y: primary.frame.height - top)
        guard let position = AXValueCreate(.cgPoint, &at), let extent = AXValueCreate(.cgSize, &size) else { return error("bad size") }
        AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
        AXUIElementSetAttributeValue(window, "AXPosition" as CFString, position)
        AXUIElementSetAttributeValue(window, "AXSize" as CFString, extent)
        guard let now = bounds(window), Self.placed(now, at: CGRect(origin: at, size: size)) else {
            return error("The window did not reach the requested position and size.")
        }
        return ["verified": true, "note": place == "full" ? "the window fills the screen" : "the window is on the \(place)"] as Object
    }
    static func placed(_ frame: CGRect, at target: CGRect) -> Bool {
        abs(frame.minX - target.minX) <= 8 && abs(frame.minY - target.minY) <= 8 &&
        abs(frame.width - target.width) <= 8 && abs(frame.height - target.height) <= 8
    }

    // A model response can arrive after the person changed windows.
    func scrollHere(_ lines: Int, pid: Int, number: Int, feed: Bool = false) -> Object {
        guard (-30...30).contains(lines), lines != 0, available(), AXIsProcessTrusted(),
              let app = workingApp(), Int(app.processIdentifier) == pid, inFront(app) else { return error("No active window to scroll.") }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        dismiss()
        guard let window = [element(root, "AXFocusedWindow"), element(root, "AXMainWindow")].compactMap({ $0 }).first(where: { Int(windowNumber($0)) == number }), let frame = bounds(window),
              let event = CGEvent(scrollWheelEvent2Source: source, units: .pixel, wheelCount: 1,
                                  wheel1: Int32(lines * 40), wheel2: 0, wheel3: 0) else { return error("No scroll target.") }
        let point = CGPoint(x: frame.midX, y: frame.midY)
        var hit: AXUIElement?
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.1)
        guard AXUIElementCopyElementAtPosition(system, Float(point.x), Float(point.y), &hit) == .success,
              let hit, let owner = element(hit, "AXWindow"), CFEqual(window, owner),
              inFront(app), available() else { return error("Scroll target moved or is covered.") }
        if feed && !Eyes.twitterHome(window) {
            var node: AXUIElement? = hit
            var matched = false
            for _ in 0..<24 {
                guard let current = node else { break }
                if text(current, "AXRole") == "AXWebArea" {
                    matched = Eyes.twitterHome(current, key: "AXURL")
                    break
                }
                node = element(current, "AXParent")
            }
            guard matched, eyes.front().map({ $0.0 == pid && $0.1 == number }) == true, available()
                else { return error("I couldn't verify the Twitter feed under the cursor.") }
        }
        event.location = point
        event.flags = []
        event.post(tap: .cghidEventTap)
        _ = show(point, "open", "")
        return ["sent": true]
    }

    /// An open menu swallows every shortcut, scroll and new page until it is closed.
    private func dismiss() {
        for _ in 0..<3 {
            guard let app = workingApp(), !Eyes.openMenu(app.processIdentifier).isEmpty, !stopped else { return }
            send(53, [], true); rest(0.012); send(53, [], false)
            rest(0.12)
        }
    }
    /// `File > Export as PDF`: straight to a command of the app's menu bar, with no menu ever opening.
    func menu(_ path: String) -> Object {
        guard let app = workingApp(), AXIsProcessTrusted() else { return error("No app is in front.") }
        if !available(wait: patience) { return error("The person is using the mouse right now. Try again.") }
        dismiss()
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.6)
        guard var here = element(root, "AXMenuBar") else { return error("This app has no menu bar.") }
        func plain(_ s: String) -> String { s.lowercased().filter { $0.isLetter || $0.isNumber } }
        let steps = path.split(separator: ">").map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        guard !steps.isEmpty else { return error("Write menu File > Item.") }
        for (n, step) in steps.enumerated() {
            var items = attr(here, "AXChildren") as? [AXUIElement] ?? []
            if items.count == 1, text(items[0], "AXRole") == "AXMenu" { items = attr(items[0], "AXChildren") as? [AXUIElement] ?? [] }
            let names = items.map { text($0, "AXTitle") }, want = plain(step)
            guard let i = names.firstIndex(where: { plain($0) == want }) ?? names.firstIndex(where: { !want.isEmpty && plain($0).hasPrefix(want) }) ?? names.firstIndex(where: { !want.isEmpty && plain($0).contains(want) }) else {
                return error("there is no \(step) there. It has: " + names.filter { !$0.isEmpty }.prefix(40).joined(separator: ", "))
            }
            here = items[i]
            if n == steps.count - 1 {
                guard n > 0 else { return error("\(step) is a whole menu. Name the item too: \(step) > ITEM") }
                guard attr(here, "AXEnabled") as? Bool != false else { return error("\(names[i]) is greyed out right now.") }
                guard !stopped else { return error("stopped") }
                return PressTargets.result(PressTargets.dispatch(here), note: "chose \(names[i])")
            }
        }
        return error("Nothing was chosen.")
    }
    func act(_ verb: String, _ at: [Double], _ words: String, fresh: Bool = false, mine: String = "", add: Bool = false, expected: [Int]? = nil,
             valid: () -> Bool = { true }) -> Any {
        // A stop that arrived just before this step still ends it.
        lock.lock(); halted = ProcessInfo.processInfo.systemUptime - haltedAt < 0.2; lock.unlock()
        if stopped { return error("stopped") }
        if verb != "open" && verb != "quit" && !available(wait: patience) { return error("The person is using the mouse right now. Try again.") }
        if verb == "open" || verb == "scroll" || verb == "key" && ["cmd", "command", "ctrl", "control"].contains(where: words.lowercased().contains) { dismiss() }
        guard valid() else { return error("The screen changed. Read again.") }
        if verb == "menu" { return menu(words) }
        let points = stride(from: 0, to: at.count - 1, by: 2).map { eyes.point(at[$0], at[$0 + 1]) }
        if verb == "open" {
            let opened = open(words, fresh: fresh, mine: mine, add: add)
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
            guard let p = points.first, at.count == 2, at[0] >= 0, at[1] >= 0,
                  at[0] < eyes.size.width, at[1] < eyes.size.height else { return error("Click outside the current display.") }
            yield()
            guard click(p, verb == "right" ? .right : .left, verb == "double" ? 2 : 1, {
                valid() && self.uncovered(p, expected: expected)
            }) else {
                return error("Click cancelled. Read the screen again.")
            }
        case "move":
            yield(); _ = show(points[0], "arrow", "")
            if !stopped { post(.mouseMoved, points[0], .left) }
        case "drag": yield(); drag(points)
        case "draw": yield(); drag(points, stroke: true)
        case "point":
            rest(show(points[0], "arrow", words))
        case "scroll": yield(); scroll(points[0], Int(at[2]), at.count > 3 ? at[3] : 0)
        case "type":
            if let p = caret() { _ = show(p, "point", "") }
            guard !stopped, valid() else { return error("Typing cancelled. Read the screen again.") }
            focus()
            type(words)
        case "key":
            if let p = caret() { _ = show(p, "point", "") }
            let before = eyes.front()
            let result = key(words)
            if ["cmd+w", "cmd+shift+w"].contains(words), let before {
                let until = ProcessInfo.processInfo.systemUptime + 0.3
                while !stopped, let now = eyes.front(), now == before, ProcessInfo.processInfo.systemUptime < until { usleep(15_000) }
            }
            return result
        case "hold": return hold(words)
        case "window": return place(words, CGRect(origin: points[0], size: CGSize(width: at[2] * eyes.display.width / eyes.size.width, height: at[3] * eyes.display.height / eyes.size.height)))
        case "quit":
            guard let app = running(words) else {
                return Hands.match(words, installed(), { $0.name }) == nil ? error("no app called \(words) is installed") : ["note": "closed"] as Object
            }
            guard app.processIdentifier != getpid() else { return error("Use Flash settings to quit Flash.") }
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
    // The front window may still be focused underneath a floating panel or another app.
    private func uncovered(_ point: CGPoint, expected: [Int]?) -> Bool {
        guard let expected, expected.count == 2, expected[0] > 0, expected[1] > 0 else { return false }
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.05)
        var node: AXUIElement?
        guard AXUIElementCopyElementAtPosition(system, Float(point.x), Float(point.y), &node) == .success,
              let hit = node, !isFlashElement(hit) else { return false }
        let owner = element(hit, "AXWindow") ?? hit
        var pid: pid_t = 0
        return AXUIElementGetPid(owner, &pid) == .success && Int(pid) == expected[0]
            && Int(windowNumber(owner)) == expected[1]
    }

    private func click(_ p: CGPoint, _ button: CGMouseButton, _ count: Int, _ valid: () -> Bool) -> Bool {
        // The overlay follows the event. Cursor animation never gates input.
        if stopped { return false }
        _ = show(p, "point", "")
        let (down, up): (CGEventType, CGEventType) = button == .right ? (.rightMouseDown, .rightMouseUp) : (.leftMouseDown, .leftMouseUp)
        post(.mouseMoved, p, button)
        guard !stopped, available(), valid() else { return false }
        for n in 1...count {
            if stopped || (n > 1 && (!available() || !valid())) { return false }
            post(down, p, button, n)
            rest(0.004)
            post(up, p, button, n)
        }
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
    func scrollSlice(_ at: [Double], expected: [Int], anchor: [Double]?, pixels: Int, seconds: Double) -> Object {
        guard at.count == 2, expected.count == 2, (0...0.201).contains(seconds),
              (-80000...80000).contains(pixels), available(), AXIsProcessTrusted(),
              let (pid, number) = eyes.front(), expected == [pid, number],
              let window = axWindow(pid_t(pid), CGWindowID(number)), let frame = bounds(window)
              else { return error("Scroll window changed.") }
        let p = anchor.flatMap { $0.count == 6 ? CGPoint(x: $0[0], y: $0[1]) : nil } ?? eyes.point(at[0], at[1])
        let current = [p.x, p.y, frame.minX, frame.minY, frame.width, frame.height].map { Double($0) }
        guard anchor == nil || anchor == current else { return error("Scroll window moved.") }
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.05)
        var hit: AXUIElement?
        guard frame.contains(p), AXUIElementCopyElementAtPosition(system, Float(p.x), Float(p.y), &hit) == .success,
              let hit, let owner = element(hit, "AXWindow"), CFEqual(window, owner), available()
              else { return error("Scroll target is covered.") }
        lock.lock()
        halted = ProcessInfo.processInfo.systemUptime - haltedAt < 0.2 || ProcessInfo.processInfo.systemUptime - lastUserInput < 0.6
        lock.unlock()
        aside(true)
        defer { aside(false) }
        scrollPixels(p, pixels, seconds, settle: false)
        return stopped ? error("Scroll interrupted.") : ["anchor": current]
    }

    private func scroll(_ p: CGPoint, _ lines: Int, _ seconds: Double) {
        scrollPixels(p, min(2000, max(-2000, lines)) * 40, seconds, settle: true)
    }

    private func scrollPixels(_ p: CGPoint, _ distance: Int, _ seconds: Double, settle: Bool) {
        _ = show(p, "open", "")
        if stopped { return }
        post(.mouseMoved, p, .left)
        let total = abs(distance) / 40, sign: Int32 = distance < 0 ? -1 : 1
        let time = seconds > 0 ? min(seconds, 300) : min(0.35, Double(total) * 0.02)
        // Pixels in small steps read as one smooth movement everywhere.
        let frames = max(1, Int(time * 90)), pixels = Double(abs(distance))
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
        if settle { rest(0.08) }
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
        if code == 12, flags.contains(.maskCommand), NSWorkspace.shared.frontmostApplication?.processIdentifier == getpid() {
            return error("Flash will not quit itself.")
        }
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
        if code == 12, flags.contains(.maskCommand) { return error("Use quit with the app name instead of holding Command-Q.") }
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
        app.activate(options: [])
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
    // A browser can publish the destination before updating its title, or reuse a title.
    private func pageReady(_ app: NSRunningApplication, link: URL, previous: String?) -> Bool {
        guard AXIsProcessTrusted() else { return false }
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root, 0.1)
        guard let window = element(root, "AXFocusedWindow") else { return false }
        let title = String(text(window, "AXTitle").prefix(120))
        if title != previous && !["", "New Tab", "Untitled"].contains(title) { return true }
        guard let value = attr(window, "AXDocument"),
              let document = (value as? URL) ?? (value as? String).flatMap({ URL(string: $0) }) else { return false }
        return document.absoluteString == link.absoluteString
    }

    /// Chrome and its kin open a link in a new window of the running browser when asked.
    private static let windowed = ["com.google.Chrome", "com.google.Chrome.canary", "com.brave.Browser", "com.microsoft.edgemac", "com.vivaldi.Vivaldi", "org.chromium.Chromium"]
    /// `fresh` asks for a window of its own, `add` for one more tab. `mine` is the tab this task already opened and goes on in.
    private func open(_ target: String, fresh: Bool = false, mine: String = "", add: Bool = false) -> Any {
        let space = NSWorkspace.shared, options = NSWorkspace.OpenConfiguration()
        options.activates = true
        let began = ProcessInfo.processInfo.systemUptime
        var stopped: Bool { halted(since: began) }
        var opened: NSRunningApplication?, failure: String?, page: String?
        var link = URL(string: target).flatMap { $0.scheme == nil ? nil : $0 }
        // Their own folders open in Finder. Only folders: a file could be a program.
        if target.hasPrefix("~/") {
            let folder = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(String(target.dropFirst(2)), isDirectory: true).standardizedFileURL
            var isFolder: ObjCBool = false
            guard folder.path.hasPrefix(NSHomeDirectory()), folder.pathExtension.isEmpty,
                  FileManager.default.fileExists(atPath: folder.path, isDirectory: &isFolder), isFolder.boolValue else { return error("that folder is not there") }
            link = folder
        }
        if link == nil, target.contains("."), !target.contains(" "), Hands.match(target, installed(), { $0.name }) == nil { link = URL(string: "https://" + target) }
        if let link, link.scheme?.hasPrefix("http") == true || link.scheme == "x-apple.systempreferences" || link.scheme == "mailto" || link.isFileURL {
            let browser = link.scheme?.hasPrefix("http") == true ? Chrome.application ?? space.urlForApplication(toOpen: link) : nil
            // A helper copy that only hands a link over has the same address and dies at once.
            let running = browser.flatMap { url in space.runningApplications.filter { $0.bundleURL == url && !$0.isTerminated && $0.activationPolicy == .regular }
                .min { ($0.launchDate ?? .distantFuture) < ($1.launchDate ?? .distantFuture) } }
            if let running { page = eyes.title(running).0 }
            if let running, Hands.windowed.contains(running.bundleIdentifier ?? "") {
                if running.bundleIdentifier == "com.google.Chrome", !running.isHidden || running.unhide(),
                   let (did, tab) = Chrome.show(link, how: fresh ? "window" : add ? "add" : "", mine: mine) {
                    return settled(running, target, page: did == "there" ? nil : page, link: link, since: began, tab: did == "there" ? nil : tab,
                                   note: did == "there" ? "it was already open, now in front" : did == "mine" ? "opened in your own tab" : nil)
                }
                let before = Set(windows(running.processIdentifier).map(windowNumber))
                // Beside other tasks a page gets a window of its own, and so does one in a browser with none left:
                // a helper hands the address over and ends, so the browser itself is what to wait for.
                if fresh || before.isEmpty {
                    options.createsNewApplicationInstance = true
                    Chrome.open(link, in: browser!, configuration: options) { _, _ in }
                    while !stopped, ProcessInfo.processInfo.systemUptime - began < 4 {
                        if let new = windows(running.processIdentifier).first(where: { !before.contains(windowNumber($0)) }) {
                            let number = windowNumber(new)
                            let front = self.front(running.processIdentifier, number) as? Object
                            return ["note": front?["failure"] == nil ? "\(running.localizedName ?? target) opened it in a new window" : "opened in a new window behind the others",
                                    "pid": Int(running.processIdentifier), "window": Int(number)]
                        }
                        usleep(25_000)
                    }
                    return error(stopped ? "stopped" : "the new window did not show")
                }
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
            // A launched local app (e.g. a document viewer) may not live in Applications.
            if let active = space.runningApplications.first(where: {
                $0.activationPolicy == .regular && $0.processIdentifier != getpid() && !$0.isTerminated &&
                $0.localizedName?.caseInsensitiveCompare(target) == .orderedSame && !windows($0.processIdentifier).isEmpty
            }) {
                raise(active)
                return settled(active, target, page: nil, link: nil, since: began)
            }
            guard let app = Hands.match(target, installed(), { $0.name }) else { return error("no app called \(target) is installed. Use the website that does the same, open its address now") }
            if let id = Bundle.main.bundleIdentifier, Bundle(url: app.url)?.bundleIdentifier == id {
                return error("That is Flash itself. Use the exact name of the other app or its existing window.")
            }
            let result: (NSRunningApplication?, String?)? = waitFor(12) { done in
                space.openApplication(at: app.url, configuration: options) { done(($0, $1?.localizedDescription)) }
            }
            (opened, failure) = result ?? (nil, "it took too long")
        }
        guard let app = opened, failure == nil else { return error(failure ?? "it did not open") }
        return settled(app, target, page: fresh ? nil : page, link: link, since: began)
    }
    /// Done once the person can see it. A page that is open counts, also when its app is slow to come
    /// forward: called a failure it was opened again and again, and left a pile of windows.
    private func settled(_ app: NSRunningApplication, _ target: String, page: String?, link: URL?, since began: Double, tab: String? = nil, note: String? = nil) -> Any {
        guard app.processIdentifier != getpid() else { return error("Cannot use Flash as a task window.") }
        var stopped: Bool { halted(since: began) }
        let started = ProcessInfo.processInfo.systemUptime
        var raised = -1.0
        func result(_ words: String) -> Object {
            var done: Object = ["note": words, "pid": Int(app.processIdentifier)]
            let root = AXUIElementCreateApplication(app.processIdentifier)
            AXUIElementSetMessagingTimeout(root, 0.3)
            if let window = element(root, "AXFocusedWindow") ?? element(root, "AXMainWindow") ?? windows(app.processIdentifier).first { done["window"] = Int(windowNumber(window)) }
            if let tab { done["tab"] = tab }
            return done
        }
        while !stopped {
            let waited = ProcessInfo.processInfo.systemUptime - started
            if inFront(app), windowed(app) {
                // A new page takes its name once it starts to show. That is the moment to look.
                while let page, let link, !stopped, ProcessInfo.processInfo.systemUptime - started < 1.2, !pageReady(app, link: link, previous: page) { usleep(20_000) }
                guard !stopped else { break }
                return result(note ?? "\(app.localizedName ?? target) is in front")
            }
            // Some apps come forward long before their window does. The next look shows it.
            if waited > (link == nil ? 8 : 2) { break }
            if !inFront(app) || waited > 1, waited - raised > 0.25 {
                if raised >= 0, !inFront(app), let window = windows(app.processIdentifier).first { Hands.summon(app.processIdentifier, windowNumber(window)) } else { raise(app) }
                raised = waited
            }
            usleep(20_000)
        }
        if stopped { return error("stopped") }
        guard !windows(app.processIdentifier).isEmpty else { return error("The app has no visible window.") }
        return result("it is open, but another window is still in front of it")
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
