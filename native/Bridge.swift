import AppKit
import ApplicationServices
import AVFoundation
import Foundation

typealias Object = [String:Any]
/// Speech plays from the voice thread, never through the main thread.
let speech = Audio()
func mainThread<T>(_ f:()->T)->T {
    if Thread.isMainThread{return f()}
    return DispatchQueue.main.sync(execute:f)
}
private final class Desktop: NSObject {
    static let shared = Desktop()
    var audio: Audio { speech }
    private lazy var beacon = Beacon()
    private lazy var sketch = Sketch()
    private let pill = Capsule()
    private let hints = NumberHints()
    private var watchers = [Any]()
    private let room = Room()
    let eyes = Eyes()
    private(set) lazy var hands = Hands(eyes: eyes) { [weak self] point, shape, words in
        mainThread { self?.beacon.show(CGRect(origin: point, size: .zero), gesture: shape, label: words) ?? 0 }
    }
    override init() {
        super.init()
        hands.aside = { [weak self] on in mainThread { self?.pill.acting = on } }
        // Flash's own clicks and keys carry its mark. Only the person's input counts here.
        if let w = NSEvent.addGlobalMonitorForEvents(matching: [.leftMouseDown, .rightMouseDown, .keyDown, .scrollWheel], handler: { [weak self] event in
            guard event.cgEvent?.getIntegerValueField(.eventSourceUserData) != Hands.mark else { return }
            self?.hands.userInput()
            if self?.beacon.holding != true { self?.beacon.hide() }
            guard event.type == .keyDown else { return }
            if event.keyCode == 53 { flash_stop() }
            if event.keyCode == 3, event.modifierFlags.intersection(.deviceIndependentFlagsMask) == [.command, .option] { flash_open() }
        }) { watchers.append(w) }
        watchers.append(NotificationCenter.default.addObserver(forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main) { [weak self] _ in self?.stopWatching() })
        _ = hands
        // The Mac's own sound is heard only after the person turns it on in Settings.
        // With app control on, ask once to control apps through System Events too. macOS keeps the answer.
        if AXIsProcessTrusted() {
            DispatchQueue.global(qos: .utility).async {
                let ask = Process()
                ask.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
                ask.arguments = ["-e", "tell application \"System Events\" to count processes"]
                ask.standardOutput = FileHandle.nullDevice
                ask.standardError = FileHandle.nullDevice
                try? ask.run()
            }
        }
    }
    private func pane(_ name: String) {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?" + name) { NSWorkspace.shared.open(url) }
    }
    /// An approval given to an older build shows as on and does nothing. Clear Flash's own entry first.
    private func clear(_ service: String) {
        guard let id = Bundle.main.bundleIdentifier else { return }
        let reset = Process()
        reset.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
        reset.arguments = ["reset", service, id]
        try? reset.run()
        reset.waitUntilExit()
    }
    /// Runs on the calling thread. Looking and acting must never hold up the pill.
    private let seeing = NSLock()
    private let changes = ScreenChanges()
    private func stopWatching() {
        changes.watch(nil)
        // Never block the main thread waiting for an in-flight capture.
        DispatchQueue.global(qos: .userInitiated).async { [self] in
            seeing.lock(); defer { seeing.unlock() }
            eyes.forget()
        }
    }
    func work(_ command: String, _ obj: Object) -> Any? {
        let at = (obj["at"] as? [Any] ?? []).compactMap { ($0 as? NSNumber)?.doubleValue }
        switch command {
        case "look":
            // An early picture taken while they talk may overlap a normal one.
            seeing.lock(); defer { seeing.unlock() }
            let expected = obj["expected"] as? [Int]
            func matches() -> Bool {
                guard let expected else { return true }
                guard let (pid, window) = eyes.front() else { return false }
                return [pid, window] == expected
            }
            guard matches() else { return Object() }
            let picture = eyes.look(settle: obj["settle"] as? Bool ?? false, ocr: obj["ocr"] as? Bool ?? false)
            guard matches() else { eyes.forget(); return Object() }
            return picture
        case "read":
            seeing.lock(); defer { seeing.unlock() }
            var scene = eyes.read(exact: obj["exact"] as? Bool == true) as? Object ?? [:]
            if scene["sensitive"] as? Bool == true || scene["window"] == nil || !Eyes.allowed {
                changes.watch(nil)
                eyes.forget()
            } else if obj["watch"] as? Bool == true {
                changes.watch(eyes.currentDisplay)
                scene["motion"] = changes.marker()
            }
            return scene
        case "unwatch": stopWatching(); return true
        // Stop must never wait for the main thread: speech is silenced on the caller's thread.
        case "silence": audio.silence(); return true
        case "scroll_here":
            guard let expected = obj["expected"] as? [Int], expected.count == 2 else { return error("Missing scroll window.") }
            return hands.scrollHere(obj["lines"] as? Int ?? 0, pid: expected[0], number: expected[1])
        case "motion": return changes.marker()
        case "reaction":
            guard let tick = obj["tick"] as? Int else { return false }
            return ["changed": changes.changed(since: tick, timeoutMS: obj["timeout_ms"] as? Int ?? 180)]
        case "navigate":
            guard let pid = obj["pid"] as? Int32, pid > 0, let window = obj["window"] as? UInt32, window > 0,
                  let key = obj["key"] as? String else { return error("Missing task window") }
            return hands.navigate(pid, window, key)
        case "press": return hands.press(obj["key"] as? String ?? "")
        case "spot": return eyes.spot(at)
        case "sketch":
            let line = obj["text"] as? String ?? "", eyes = self.eyes
            let drawn: Any = mainThread { sketch.draw(line, map: eyes.point, area: eyes.display) }
            return drawn
        case "act":
            let result = hands.act(obj["verb"] as? String ?? "", at, obj["text"] as? String ?? "", fresh: obj["fresh"] as? Bool ?? false) {
                if let revision = obj["major"] as? Int, self.changes.marker()["major"] != revision { return false }
                if let expected = obj["expected"] as? [Int] {
                    guard let (pid, window) = self.eyes.front(), expected == [pid, window] else { return false }
                }
                return true
            }
            // Which window is in front after it, so the task knows where it works.
            guard var done = result as? Object, done["failure"] == nil, let (pid, window) = eyes.front() else { return result }
            done["pid"] = pid
            done["window"] = window
            return done
        case "front": return hands.front(pid_t(obj["pid"] as? Int ?? 0), CGWindowID(obj["window"] as? Int ?? 0))
        case "tile": return hands.tile((obj["windows"] as? [[Int]]) ?? [])
        case "halt":
            hands.halt()
            DispatchQueue.main.async { [self] in
                beacon.holding = false
                beacon.hide()
                hints.clear()
            }
            stopWatching()
            return true
        case "working":
            let on = obj["on"] as? Bool ?? false
            if !on { stopWatching() }
            mainThread {
                beacon.holding = on
                if on {
                    // Flash's body appears where the work starts.
                    let at = NSEvent.mouseLocation, top = NSScreen.screens.first?.frame.maxY ?? 0
                    beacon.show(CGRect(x: at.x, y: top - at.y, width: 0, height: 0), gesture: "arrow")
                } else { beacon.release() }
            }
            return true
        case "clock":
            let now = Calendar.current.dateComponents([.hour, .minute, .second], from: Date())
            return (now.hour ?? 0) * 3600 + (now.minute ?? 0) * 60 + (now.second ?? 0)
        default: return nil
        }
    }
    func handle(_ obj: Object) -> Any {
        switch obj["cmd"] as? String {
        case "numbers": return hints.show(obj["controls"] as? [Object] ?? [])
        case "number": return hints.take(obj["number"] as? Int ?? 0)
        case "hide_numbers": hints.clear()
        case "start": pill.show(""); CATransaction.flush()
        case "event": if let data = obj["event"] as? Object { pill.event(data) }
        case "settings": flash_open()
        case "close": flash_close()
        case "folder": if let path = obj["path"] as? String { return NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
        case "hide": pill.show(""); beacon.holding = false; beacon.hide(); sketch.clear()
        case "record": return audio.record(obj["path"] as? String ?? "")
        case "speed": audio.speed = Float((obj["value"] as? NSNumber)?.doubleValue ?? 100) / 100
        case "mic": return audio.mic(obj["on"] as? Bool ?? false)
        case "room":
            // Opt-in only. Off stops the tap at once and releases the system audio device.
            if obj["on"] as? Bool == true {
                guard Eyes.allowed else { return ["failure": "Screen & System Audio Recording is off.", "permission": "screen"] }
                return room.start()
            }
            room.stop()
        case "permissions":
            return ["access": AXIsProcessTrusted(), "mic": AVCaptureDevice.authorizationStatus(for: .audio) == .authorized, "screen": Eyes.allowed, "all": Permissions.rest,
                    "drag": Setup.drag, "placed": Setup.placed]
        case "everything":
            Permissions.askAll { Setup.beside() }
        case "microphone": pane("Privacy_Microphone"); Setup.beside()
        case "access":
            guard !AXIsProcessTrusted() else { break }
            clear("Accessibility")
            _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary)
            pane("Privacy_Accessibility")
            Setup.beside()
        case "screen":
            guard !Eyes.allowed else { break }
            clear("ScreenCapture")
            _ = CGRequestScreenCaptureAccess()
            pane("Privacy_ScreenCapture")
            Setup.beside()
        case "grip": return Setup.grip((obj["rect"] as? [NSNumber])?.map(\.doubleValue), owner: obj["owner"] as? String ?? "")
        case "install": return Setup.install()
        case "choose":
            let panel = NSOpenPanel()
            panel.canChooseDirectories = true
            panel.canChooseFiles = false
            NSApp.activate(ignoringOtherApps: true)
            if panel.runModal() == .OK, let url = panel.url { return url.path }
            return error("No folder chosen")
        case "appearance":
            if let hex = obj["color"] as? String, let n = Int(hex.dropFirst(), radix: 16) {
                beacon.tint = NSColor(srgbRed: CGFloat(n >> 16 & 255) / 255, green: CGFloat(n >> 8 & 255) / 255, blue: CGFloat(n & 255) / 255, alpha: 1)
            }
            beacon.travel = min(2, max(0, obj["motion"] as? Double ?? 1))
            pill.tint = beacon.tint
            pill.motion = beacon.travel > 0
        default: return error("Unknown command")
        }
        return true
    }
}
@_cdecl("flash_call") public func flashCall(_ ptr:UnsafePointer<CChar>)->UnsafeMutablePointer<CChar>?{
    guard let input = try? JSONSerialization.jsonObject(with:Data(String(cString:ptr).utf8)) as? Object else{return nil}
    if input["cmd"] as? String == "check_input" {
        let permission = AVCaptureDevice.authorizationStatus(for:.audio)
        var result: Object = ["accessibility":AXIsProcessTrusted(),"microphone":permission.rawValue]
        if permission == .authorized {
            let graph = Audio()
            if let error = graph.mic(true) as? Object, error["failure"] != nil {
                result["failure"] = error["failure"]
            } else {
                RunLoop.current.run(until: Date().addingTimeInterval(1.5))
                _ = graph.mic(false)
            }
        }
        guard let data = try? JSONSerialization.data(withJSONObject:result) else {return nil}
        return strdup(String(decoding:data,as:UTF8.self))
    }
    if input["cmd"] as? String == "event"{
        DispatchQueue.main.async{ _ = Desktop.shared.handle(input) }
        return strdup("true")
    }
    let command = input["cmd"] as? String ?? ""
    let result:Any = Desktop.shared.work(command,input) ?? mainThread{ Desktop.shared.handle(input) }
    guard let data = try? JSONSerialization.data(withJSONObject:result,options:[.fragmentsAllowed]) else{return nil}
    return strdup(String(decoding:data,as:UTF8.self))
}
@_cdecl("flash_release") public func flashRelease(_ p:UnsafeMutablePointer<CChar>){free(p)}
@_cdecl("flash_play") public func flashPlay(_ p:UnsafePointer<Float>,_ count:Int)->Double{
    speech.play(p,count)
}
