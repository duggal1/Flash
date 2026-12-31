import AppKit

typealias Object = [String: Any]
func flash_answer(_ grant: Int64, _ yes: Int32) {}
func flash_cancel(_ task: Int64) {}
func flash_stop() {}
func flash_toggle() {}
func flash_open() {}

/// No window, no permission and no input is needed for any of this.
@main struct HandsTests {
    static func main() {
        precondition(PressTargets.Outcome(.success) == .dispatched)
        precondition(PressTargets.Outcome(.cannotComplete) == .uncertain)
        precondition(PressTargets.Outcome(.failure) == .uncertain)
        precondition(PressTargets.Outcome(.actionUnsupported) == .refused)
        precondition(PressTargets.result(.uncertain, note: "sent")["note"] == nil)
        // Saturate both slots with unresponsive reads. A late observation
        // must not leak into the next request or trigger unbounded work.
        let reads = WindowReads(limit: 2)
        let release = DispatchSemaphore(value: 0), finished = DispatchSemaphore(value: 0)
        for _ in 0..<2 {
            let stalled = reads.read(timeout: 0.05) {
                release.wait()
                finished.signal()
                return ["old": true]
            }
            precondition(stalled["failure"] != nil)
        }
        for _ in 0..<2000 {
            precondition(reads.read { fatalError("unbounded window read") }["failure"] != nil)
        }
        for _ in 0..<2 { release.signal() }
        for _ in 0..<2 { precondition(finished.wait(timeout: .now() + 2) == .success) }
        let deadline = ProcessInfo.processInfo.systemUptime + 2
        while reads.read({ ["fresh": true] })["fresh"] as? Bool != true {
            precondition(ProcessInfo.processInfo.systemUptime < deadline)
            Thread.sleep(forTimeInterval: 0.001)
        }
        let eyes = Eyes()
        precondition(isFlashElement(AXUIElementCreateApplication(getpid())))
        precondition(axWindow(getpid(), 1) == nil && windows(getpid()).isEmpty)
        precondition(eyes.readWindow(getpid(), 1)["failure"] != nil)
        precondition((eyes.read(.current) as? Object)?["failure"] != nil)
        let left = CGRect(x: 0, y: 25, width: 720, height: 850)
        precondition(Hands.placed(left, at: left))
        precondition(!Hands.placed(left.offsetBy(dx: 720, dy: 0), at: left))
        precondition(!Hands.placed(left.insetBy(dx: 6, dy: 0), at: left))
        precondition(Eyes.selection(CFRange(location: 0, length: 3), in: "A🪴") == "all text selected")
        precondition(Eyes.selection(CFRange(location: 1, length: 2), in: "A🪴") == "selected 1..<3 of 3 UTF-16 units")
        precondition(Eyes.selection(CFRange(location: 0, length: 0), in: "") == "cursor at 0 of 0 UTF-16 units")
        precondition(Eyes.selection(CFRange(location: -1, length: 1), in: "a") == nil)
        precondition(Eyes.selection(CFRange(location: 1, length: Int.max), in: "a") == nil)
        precondition(Eyes.focusedSelection(["" as NSString, NSNumber(value: true), NSNull()]) == "selection unavailable")
        precondition(Eyes.focusedSelection(["" as NSString, NSNumber(value: false), NSNull()]) == nil)
        var caret = CFRange(location: 3, length: 0)
        let position = AXValueCreate(.cfRange, &caret)!
        precondition(Eyes.focusedSelection(["A🪴" as NSString, NSNumber(value: true), position]) == "cursor at 3 of 3 UTF-16 units")
        // Capture generated events in memory. Never send them to the session.
        var events = [CGEventType]()
        var drag: Hands!
        drag = Hands(eyes: eyes, emit: { event in
            events.append(event.type)
            if event.type == .leftMouseDragged { drag.halt() }
        }) { _, _, _ in 0 }
        drag.drag([.zero, CGPoint(x: 500, y: 0)])
        precondition(events == [.mouseMoved, .leftMouseDown, .leftMouseDragged, .leftMouseUp])
        drag = nil

        for interrupt in [true, false] {
            let field = NSTextView(frame: CGRect(x: 0, y: 0, width: 420, height: 100))
            var typing: Hands!
            var pressed = 0
            typing = Hands(eyes: eyes, emit: { event in
                if event.type == .keyUp { pressed -= 1; return }
                pressed += 1
                var data = [UniChar](repeating: 0, count: 16), count = 0
                event.keyboardGetUnicodeString(maxStringLength: 16, actualStringLength: &count, unicodeString: &data)
                field.insertText(String(decoding: data.prefix(count), as: UTF16.self),
                                 replacementRange: NSRange(location: field.string.utf16.count, length: 0))
                if interrupt && field.string == "hello" { typing.halt() }
            }) { _, _, _ in 0 }
            typing.type("hello world")
            typing.type(" and a smile — 🙂")
            precondition(pressed == 0 && field.string == (interrupt ? "hello" : "hello world and a smile — 🙂"))
            typing = nil
        }

        var delays = [Double]()
        for _ in 0..<20 {
            let moving = DispatchSemaphore(value: 0)
            let returned = DispatchSemaphore(value: 0)
            let flight = Hands(eyes: eyes, emit: { _ in preconditionFailure("Event after halt") }) { _, _, _ in
                moving.signal()
                return 5
            }
            DispatchQueue.global().async {
                flight.drag([.zero, CGPoint(x: 50, y: 0)])
                returned.signal()
            }
            precondition(moving.wait(timeout: .now() + 1) == .success)
            Thread.sleep(forTimeInterval: 0.005)
            let start = ProcessInfo.processInfo.systemUptime
            flight.halt()
            precondition(returned.wait(timeout: .now() + 1) == .success)
            delays.append((ProcessInfo.processInfo.systemUptime - start) * 1000)
        }
        delays.sort()
        print("Halt to glide return (ms), median", delays[10], "p95", delays[18], "max", delays[19])
        let hands = Hands(eyes: eyes) { _, _, _ in preconditionFailure("Unexpected cursor") }
        // While the person keeps using the mouse nothing is sent. Once they let go, the step goes on by itself.
        hands.patience = 0.2
        hands.userInput()
        let blocked = hands.act("test", [], "") { preconditionFailure("User input must win before validation") }
        precondition((blocked as? Object)?["failure"] != nil)
        hands.patience = 4
        hands.userInput()
        var went = false
        let waited = ProcessInfo.processInfo.systemUptime
        _ = hands.act("test", [], "") { went = true; return false }
        precondition(went && (0.2...2).contains(ProcessInfo.processInfo.systemUptime - waited), "It waits for them, then goes on")
        hands.halt()
        let halted = hands.act("test", [], "") as? Object
        precondition(halted?["failure"] as? String == "stopped")
        let shown = eyes.display
        precondition(eyes.point(0, 0) == shown.origin)
        precondition(eyes.point(1e9, 1e9) == CGPoint(x: shown.maxX, y: shown.maxY), "Never off the screen")
        precondition(eyes.point(Double(eyes.size.width) / 2, 0).x == shown.midX)

        let names = ["Google Chrome", "Google Chrome Canary", "Calculator", "Notes", "Voice Memos", "App Store", "Microsoft Word", "zoom.us", "System Settings", "Visual Studio Code"]
        func find(_ s: String) -> String? { Hands.match(s, names) { $0 } }
        for (said, want) in ["chrome": "Google Chrome", "Google Chrome": "Google Chrome", "notes app": "Notes", "Notes": "Notes", "word": "Microsoft Word", "zoom": "zoom.us",
                             "calculator": "Calculator", "app store": "App Store", "settings": "System Settings", "vs code": nil, "code": "Visual Studio Code", "": nil, "photoshop": nil] {
            precondition(find(said) == want, "\(said) found \(find(said) ?? "nothing")")
        }

        precondition(Hands.combo("cmd+t")! == (17, .maskCommand))
        precondition(Hands.combo("cmd+shift+t")! == (17, [.maskCommand, .maskShift]))
        precondition(Hands.combo("return")! == (36, []) && Hands.combo("esc")!.0 == 53 && Hands.combo("space")!.0 == 49)
        precondition(Hands.combo("cmd+,")!.0 == 43 && Hands.combo("cmd+=")!.0 == 24 && Hands.combo("cmd++")!.1.contains(.maskShift))
        precondition(Hands.combo("down")!.1.contains(.maskNumericPad))
        precondition(Hands.combo("cmd+nonsense") == nil && Hands.combo("") == nil && Hands.combo("cmd") == nil)
        for (i, c) in "abcdefghijklmnopqrstuvwxyz0123456789".enumerated() { precondition(Hands.combo(String(c)) != nil, "\(i) \(c)") }
        print("PASS input priority, stop, coordinates, app names and key names")
    }
}
