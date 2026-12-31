import AppKit
import ApplicationServices

/// Only the engine sees the one-use key. AX calls happen outside the cache lock.
final class PressTargets {
    static let fields: Set<String> = ["AXTextField", "AXTextArea", "AXSearchField", "AXComboBox"]
    static let roles = fields.union(["AXButton", "AXLink", "AXCheckBox", "AXMenuButton",
                                     "AXRadioButton", "AXPopUpButton", "AXMenuItem", "AXTab", "AXDisclosureTriangle", "AXSwitch"])

    static func protected(_ e: AXUIElement) -> Bool {
        text(e, "AXSubrole") == "AXSecureTextField" || attr(e, "AXProtectedContent") as? Bool == true
    }

    struct Target {
        let control: AXUIElement
        let window: AXUIElement
        let frame: CGRect
        let role: String
        let name: String
        let created = ProcessInfo.processInfo.systemUptime
    }
    private let lock = NSLock()
    private var saved = [String: Target]()

    func remember(_ targets: [String: Target]) {
        lock.lock()
        defer { lock.unlock() }
        let now = ProcessInfo.processInfo.systemUptime
        saved = saved.filter { now - $0.value.created < 30 }
        if saved.count + targets.count > 3000 { saved.removeAll() }
        saved.merge(targets) { _, new in new }
    }

    // A timeout can mean the app is waiting in a newly opened menu or dialog.
    // Only a definite refusal permits trying a different way to press.
    enum Outcome: Equatable {
        case dispatched, refused, uncertain
        init(_ answer: AXError) {
            switch answer {
            case .success: self = .dispatched
            case .actionUnsupported, .invalidUIElement, .illegalArgument, .apiDisabled, .notImplemented: self = .refused
            default: self = .uncertain
            }
        }
    }
    static func dispatch(_ e: AXUIElement) -> Outcome {
        AXUIElementSetMessagingTimeout(e, 0.6)
        return Outcome(AXUIElementPerformAction(e, kAXPressAction as CFString))
    }
    static func result(_ outcome: Outcome, note: String) -> Object {
        switch outcome {
        case .dispatched: return ["note": note]
        case .refused: return error("The control refused the press.")
        case .uncertain: return error("AXPress uncertain. Inspect the result. Never repeat unless the screen proves nothing happened.")
        }
    }

    func press(_ key: String, hover: (CGPoint) -> Void = { _ in }, ready: (CGPoint) -> Bool) -> Object {
        lock.lock()
        let target = saved.removeValue(forKey: key)
        lock.unlock()
        let stale = error("Control expired, moved or covered. Read the window again.")
        guard let target, !isFlashElement(target.control), ProcessInfo.processInfo.systemUptime - target.created < 30 else { return stale }
        let e = target.control
        AXUIElementSetMessagingTimeout(e, 0.6)
        // The very same control, with the same name, in the same window. Where it stands now does not matter:
        // a page that is still settling moves its buttons, and a tab's close button answers for its tab.
        func same() -> Bool {
            guard text(e, "AXRole") == target.role, !Self.protected(e), attr(e, "AXEnabled") as? Bool != false, attr(e, "AXHidden") as? Bool != true else { return false }
            if target.role == "AXMenuItem" { return text(e, "AXTitle") == target.name }
            guard label(e) == target.name else { return false }
            return element(e, "AXWindow").map { CFEqual($0, target.window) } ?? false
        }
        guard same() else { return stale }
        guard let frame = bounds(e), !frame.isEmpty else { return stale }
        let p = CGPoint(x: frame.midX, y: frame.midY)
        // Many pages arm a row's buttons only while the pointer is on it.
        if target.role != "AXMenuItem", !under(e, p) {
            hover(p)
            let until = ProcessInfo.processInfo.systemUptime + 0.06
            while !under(e, p) {
                guard ProcessInfo.processInfo.systemUptime < until else { return stale }
                usleep(5_000)
            }
            guard same(), bounds(e) == frame else { return stale }
        }
        guard ready(p) else { return error("The person is using the mouse right now. Try again.") }
        if Self.fields.contains(target.role) {
            let system = AXUIElementCreateSystemWide()
            AXUIElementSetMessagingTimeout(system, 0.1)
            _ = AXUIElementSetAttributeValue(e, kAXFocusedAttribute as CFString, kCFBooleanTrue)
            let until = ProcessInfo.processInfo.systemUptime + 0.35
            repeat {
                if attr(e, "AXFocused") as? Bool == true || element(system, "AXFocusedUIElement").map({ CFEqual($0, e) }) == true {
                    return ["note": "Field focused"]
                }
                usleep(12_000)
            } while ProcessInfo.processInfo.systemUptime < until
            return error("Field focus could not be verified.")
        }
        return Self.result(Self.dispatch(e), note: "AXPress dispatched")
    }
    private func under(_ control: AXUIElement, _ p: CGPoint) -> Bool {
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.1)
        var hit: AXUIElement?
        guard AXUIElementCopyElementAtPosition(system, Float(p.x), Float(p.y), &hit) == .success else { return false }
        for _ in 0..<5 { guard let e = hit else { break }; if CFEqual(e, control) { return true }; hit = element(e, "AXParent") }
        return false
    }
}

/// AppKit owns the overlay and the exact ordering used for spoken numbers.
final class NumberHints {
    private var panels = [NSPanel]()
    private var controls = [Object]()
    private var generation = 0
    private var deadline = 0.0

    func clear() {
        generation += 1
        panels.forEach { $0.orderOut(nil) }
        panels.removeAll()
        controls.removeAll()
    }

    func show(_ items: [Object]) -> Object {
        clear()
        guard let origin = NSScreen.screens.first?.frame.maxY else { return error("No display") }
        for item in items {
            guard let x = item["left"] as? CGFloat, let y = item["top"] as? CGFloat else { continue }
            let point = CGPoint(x: x, y: origin - y)
            guard let area = NSScreen.screens.first(where: { $0.frame.contains(point) })?.visibleFrame else { continue }
            var frame = CGRect(x: min(area.maxX - 32, max(area.minX, x - 16)),
                               y: min(area.maxY - 22, max(area.minY, point.y + 4)), width: 32, height: 22)
            while panels.contains(where: { $0.frame.intersects(frame) }) { frame.origin.y += 23 }
            guard area.contains(frame) else { continue }
            let panel = NSPanel(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            let label = NSTextField(labelWithString: String(controls.count + 1))
            label.alignment = .center
            label.font = .monospacedDigitSystemFont(ofSize: 14, weight: .semibold)
            label.textColor = .white
            panel.contentView = label
            panel.backgroundColor = .black
            panel.hasShadow = false
            panel.ignoresMouseEvents = true
            panel.level = .statusBar
            panel.orderFrontRegardless()
            panels.append(panel)
            controls.append(item)
        }
        guard !controls.isEmpty else { return error("No readable buttons here.") }
        deadline = ProcessInfo.processInfo.systemUptime + 25
        let current = generation
        DispatchQueue.main.asyncAfter(deadline: .now() + 25) { [weak self] in
            if self?.generation == current { self?.clear() }
        }
        return ["count": controls.count]
    }

    func take(_ number: Int) -> Object {
        defer { clear() }
        guard number > 0, number <= controls.count, ProcessInfo.processInfo.systemUptime < deadline else {
            return error("Show numbers again first.")
        }
        return controls[number - 1]
    }
}
