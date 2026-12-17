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
        let eyes = Eyes()
        let hands = Hands(eyes: eyes) { _, _, _ in preconditionFailure("Unexpected cursor") }
        hands.userInput()
        let blocked = hands.act("test", [], "") { preconditionFailure("User input must win before validation") }
        precondition((blocked as? Object)?["failure"] != nil)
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
