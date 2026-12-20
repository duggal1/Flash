import AppKit

typealias Object = [String: Any]
func flash_answer(_ grant: Int64, _ yes: Int32) {}
func flash_cancel(_ task: Int64) {}
func flash_stop() {}
func flash_toggle() {}
func flash_open() {}

/// A window far outside every display, so nobody sees this test.
final class Away: NSWindow {
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}
/// The app under test: another copy of this program, in the background, never active.
final class App: NSObject, NSApplicationDelegate {
    var windows = [Away](), label = NSTextField(labelWithString: "nothing")
    func applicationDidFinishLaunching(_: Notification) {
        for i in 0..<2 {
            let w = Away(contentRect: NSRect(x: -9000 + i * 700, y: -9000, width: 600, height: 400), styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
            w.title = "Away \(i)"
            w.isReleasedWhenClosed = false
            let view = NSView(frame: NSRect(x: 0, y: 0, width: 600, height: 400))
            let button = NSButton(title: "Save", target: self, action: #selector(saved))
            button.frame = NSRect(x: 40, y: 40, width: 120, height: 30)
            button.tag = i
            let cover = NSBox(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
            cover.boxType = .custom; cover.fillColor = .red
            label.frame = NSRect(x: 40, y: 300, width: 300, height: 20)
            view.addSubview(button); view.addSubview(cover); if i == 0 { view.addSubview(label) }
            w.contentView = view
            w.orderBack(nil)
            windows.append(w)
        }
        print("ready \(windows.map(\.windowNumber))"); fflush(stdout)
    }
    @objc func saved(_ b: NSButton) { label.stringValue = "saved"; print("saved \(b.tag)"); fflush(stdout); b.frame.origin.x += 60 }
}

@main struct WindowsTests {
    static func main() {
        if CommandLine.arguments.contains("app") {
            let app = NSApplication.shared, delegate = App()
            app.setActivationPolicy(.accessory); app.delegate = delegate; app.run()
        }
        guard AXIsProcessTrusted() else { print("SKIP this terminal has no Accessibility permission"); return }
        let child = Process(), out = Pipe()
        child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0]); child.arguments = ["app"]; child.standardOutput = out
        try! child.run()
        defer { child.terminate() }
        func line() -> String { String(decoding: out.fileHandleForReading.availableData, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines) }
        let ready = line()
        precondition(ready.hasPrefix("ready"), ready)
        Thread.sleep(forTimeInterval: 0.4)
        let pid = child.processIdentifier, found = windows(pid)
        precondition(found.count == 2, "both windows are found: \(found.count)")
        let one = found.first { text($0, "AXTitle") == "Away 0" }!, number = windowNumber(one)
        precondition(axWindow(pid, number) != nil && axWindow(pid, 4_000_000) == nil)
        func button(_ e: AXUIElement) -> AXUIElement? {
            if text(e, "AXRole") == "AXButton", label(e) == "Save" { return e }
            return (attr(e, "AXChildren") as? [AXUIElement] ?? []).lazy.compactMap(button).first
        }
        let save = button(one)!, targets = PressTargets()
        func remember(_ name: String = "Save", frame: CGRect? = nil) { targets.remember(["k": .init(control: save, window: one, frame: frame ?? bounds(save)!, role: "AXButton", name: name)]) }
        // Covered by something else and listed at a place it has left since: still the same button.
        remember(frame: CGRect(x: 1, y: 1, width: 5, height: 5))
        var started = ProcessInfo.processInfo.systemUptime
        precondition(targets.press("k") { _ in true }["failure"] == nil, "a covered, moved button is still pressed")
        print("press took \(Int((ProcessInfo.processInfo.systemUptime - started) * 1000)) ms")
        precondition(line() == "saved 0")
        precondition(targets.press("k") { _ in true }["failure"] != nil, "a key works once")
        remember("Delete")
        precondition(targets.press("k") { _ in true }["failure"] != nil, "another name is another button")
        remember()
        precondition(targets.press("k") { _ in false }["failure"] != nil, "never while the person has the mouse")
        let hands = Hands(eyes: Eyes()) { _, _, _ in 0 }
        precondition(hands.close([[Int(pid), Int(number)]])["closed"] as? Int == 1)
        Thread.sleep(forTimeInterval: 0.3)
        started = ProcessInfo.processInfo.systemUptime
        precondition(windows(pid).map(windowNumber).contains(number) == false, "it is closed")
        precondition((hands.front(pid, number) as? Object)?["failure"] as? String == "that window has closed")
        print("PASS windows on any Space, covered and moved buttons, closing own windows")
    }
}
