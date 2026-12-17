import AppKit
import ApplicationServices

/// Only the engine sees the one-use key. AX calls happen outside the cache lock.
final class PressTargets {
    static let fields: Set<String> = ["AXTextField", "AXTextArea", "AXSearchField", "AXComboBox"]
    static let roles = fields.union(["AXButton", "AXLink", "AXCheckBox", "AXMenuButton",
                                     "AXRadioButton", "AXPopUpButton", "AXMenuItem", "AXTab", "AXDisclosureTriangle"])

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

    func press(_ key: String, ready: (CGPoint) -> Bool) -> Object {
        lock.lock()
        let target = saved.removeValue(forKey: key)
        lock.unlock()
        let stale = error("Control expired, moved or covered. Read the window again.")
        guard let target, ProcessInfo.processInfo.systemUptime - target.created < 30 else { return stale }
        let p = CGPoint(x: target.frame.midX, y: target.frame.midY)
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.1)
        var hit: AXUIElement?
        guard AXUIElementCopyElementAtPosition(system, Float(p.x), Float(p.y), &hit) == .success else { return stale }
        for _ in 0..<5 {
            guard let e = hit else { break }
            if CFEqual(e, target.control) {
                guard let window = element(e, "AXWindow"), CFEqual(window, target.window),
                      bounds(e) == target.frame, text(e, "AXRole") == target.role,
                      label(e) == target.name, attr(e, "AXEnabled") as? Bool == true,
                      attr(e, "AXHidden") as? Bool != true, !Self.protected(e), ready(p) else { return stale }
                if Self.fields.contains(target.role) {
                    guard AXUIElementSetAttributeValue(e, kAXFocusedAttribute as CFString, kCFBooleanTrue) == .success,
                          attr(e, "AXFocused") as? Bool == true else { return error("Field focus could not be verified.") }
                    return ["note": "Field focused"]
                }
                guard AXUIElementPerformAction(e, kAXPressAction as CFString) == .success else {
                    return error("AXPress unconfirmed. Inspect the result before trying anything else.")
                }
                return ["note": "AXPress dispatched"]
            }
            hit = element(e, "AXParent")
        }
        return stale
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
