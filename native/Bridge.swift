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
    private var activityRevision: UInt64 = 0
    private func currentActivity(_ obj: Object) -> Bool {
        guard let revision = (obj["revision"] as? NSNumber)?.uint64Value else { return true }
        guard revision >= activityRevision else { return false }
        activityRevision = revision
        return true
    }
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
            self?.changes.actionStarted()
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
    private let lingerLock = NSLock()
    private var linger: DispatchWorkItem?
    private func stopWatching() {
        keepWatching(nil)
        changes.watch(nil)
    }
    /// One stream lives from the first spoken words through every task, and a little longer, so a
    /// follow-up never waits for capture to start. It ends by itself when nothing uses it.
    private func keepWatching(_ seconds: Double?) {
        lingerLock.lock()
        defer { lingerLock.unlock() }
        linger?.cancel()
        linger = nil
        guard let seconds else { return }
        let end = DispatchWorkItem { [weak self] in self?.changes.watch(nil) }
        linger = end
        DispatchQueue.global(qos: .utility).asyncAfter(deadline: .now() + seconds, execute: end)
    }
    func work(_ command: String, _ obj: Object) -> Any? {
        let at = (obj["at"] as? [Any] ?? []).compactMap { ($0 as? NSNumber)?.doubleValue }
        switch command {
        case "permissions" where obj["only"] != nil:
            switch obj["only"] as? String {
            case "access": return ["access": AXIsProcessTrusted()]
            case "screen": return ["screen": Eyes.allowed]
            case "disk": return ["disk": Permissions.disk]
            default: return nil
            }
        case "look":
            seeing.lock(); defer { seeing.unlock() }
            guard let expected = obj["expected"] as? [Int], Eyes.allowed else { return Object() }
            func matches() -> Bool {
                guard let (pid, window) = eyes.front() else { return false }
                return [pid, window] == expected
            }
            let budget = obj["liveOnly"] as? Bool == true ? 90 : 350
            guard matches(), let frame = changes.frame(for: expected, waitMS: budget) else { return Object() }
            let picture = eyes.look(frame, ocr: obj["ocr"] as? Bool == true, width: obj["width"] as? Int)
            guard matches(), changes.marker()["major"] == frame.major else { return Object() }
            return picture
        case "read_window":
            guard let pid = obj["pid"] as? Int32, let number = obj["window"] as? UInt32 else {
                return error("Missing task window.")
            }
            return eyes.readWindow(pid, number)
        case "prepare_read":
            guard Eyes.allowed, let (id, target) = eyes.watchable() else { return false }
            changes.prepareRead(target, on: id) {
                let reader = Eyes(targets: self.eyes.targets)
                guard var scene = reader.read(budget: 0.14, prepare: false) as? Object, reader.currentDisplay == id else { return nil }
                scene["display"] = id
                return scene
            }
            return true
        case "read":
            seeing.lock(); defer { seeing.unlock() }
            let watch = obj["watch"] as? Bool == true && Eyes.allowed
            let visual = obj["visual"] as? Bool == true
            let early = watch && visual && obj["first"] as? Bool == true ? changes.takeRead(validate: eyes.reuse) : nil
            var scene = early ?? (eyes.read(exact: obj["exact"] as? Bool == true, budget: (obj["budget_ms"] as? Double).map { $0 / 1000 }, feed: obj["feed"] as? Bool == true) { id, window in
                if watch { self.changes.watch(id, window: window, visual: visual) }
            } as? Object ?? [:])
            if scene["sensitive"] as? Bool == true || (scene["window"] as? Int ?? 0) == 0 || !Eyes.allowed {
                changes.watch(nil)
            } else if watch {
                scene["live"] = visual
                scene["motion"] = changes.marker()
            }
            return scene
        case "unwatch": stopWatching(); return true
        case "observe":
            seeing.lock(); defer { seeing.unlock() }
            guard Eyes.allowed, let target = eyes.watchable() else { return false }
            changes.watch(target.0, window: target.1, visual: true)
            if obj["busy"] as? Bool != true { keepWatching(60) }
            eyes.prepareTree(pid_t(target.1[0]))
            return true
        case "front_window":
            guard let (pid, window) = eyes.front() else { return error("No active window.") }
            return [pid, window]
        // Stop must never wait for the main thread: speech is silenced on the caller's thread.
        case "silence": audio.silence(); return true
        case "scroll_slice":
            guard let expected = obj["expected"] as? [Int], let pixels = obj["pixels"] as? Int,
                  let seconds = obj["seconds"] as? Double else { return error("Missing scroll parameters.") }
            if let major = obj["major"] as? Int, changes.marker()["major"] != major { return error("Screen changed.") }
            changes.actionStarted()
            return hands.scrollSlice(at, expected: expected, anchor: obj["anchor"] as? [Double], pixels: pixels, seconds: seconds)
        case "scroll_here":
            changes.actionStarted()
            guard let expected = obj["expected"] as? [Int], expected.count == 2 else { return error("Missing scroll window.") }
            return hands.scrollHere(obj["lines"] as? Int ?? 0, pid: expected[0], number: expected[1], feed: obj["feed"] as? Bool == true)
        case "motion": return changes.marker()
        case "reaction":
            guard let tick = obj["tick"] as? Int else { return false }
            let changed = changes.changed(since: tick, timeoutMS: obj["timeout_ms"] as? Int ?? 180)
            return ["changed": changed, "tick": changes.marker()["tick"] ?? tick]
        case "navigate":
            guard let pid = obj["pid"] as? Int32, pid > 0, let window = obj["window"] as? UInt32, window > 0,
                  let key = obj["key"] as? String else { return error("Missing task window") }
            changes.actionStarted()
            return hands.navigate(pid, window, key)
        case "seek":
            guard let expected = obj["expected"] as? [Int], expected.count == 2 else { return ["found": false] }
            changes.actionStarted()
            return hands.seek(obj["name"] as? String ?? "", pid: expected[0], number: expected[1])
        case "press": changes.actionStarted(); return hands.press(obj["key"] as? String ?? "")
        case "spot": return eyes.spot(at)
        case "act":
            changes.actionStarted()
            let result = hands.act(obj["verb"] as? String ?? "", at, obj["text"] as? String ?? "", fresh: obj["fresh"] as? Bool ?? false,
                                   mine: obj["mine"] as? String ?? "", add: obj["add"] as? Bool ?? false, expected: obj["expected"] as? [Int]) {
                if let revision = obj["major"] as? Int, self.changes.marker()["major"] != revision { return false }
                if let expected = obj["expected"] as? [Int] {
                    guard let (pid, window) = self.eyes.front(), expected == [pid, window] else { return false }
                }
                return true
            }
            // Which window is in front after it, so the task knows where it works.
            // `open` already says which window it opened, also when that one is not in front yet.
            guard var done = result as? Object, done["failure"] == nil, (done["window"] as? Int ?? 0) == 0, let (pid, window) = eyes.front() else { return result }
            done["pid"] = pid
            done["window"] = window
            return done
        case "front": return hands.front(pid_t(obj["pid"] as? Int ?? 0), CGWindowID(obj["window"] as? Int ?? 0))
        case "close_windows": return hands.close((obj["windows"] as? [[Int]]) ?? [])
        case "tile": return hands.tile((obj["windows"] as? [[Int]]) ?? [])
        case "halt":
            hands.halt()
            DispatchQueue.main.async { [self] in
                guard currentActivity(obj) else { return }
                beacon.holding = false
                beacon.hide()
                hints.clear()
            }
            stopWatching()
            return true
        case "working":
            let on = obj["on"] as? Bool ?? false
            DispatchQueue.main.async { [self] in
                guard currentActivity(obj) else { return }
                keepWatching(on ? nil : 60)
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
        case "installed": return hands.installs(obj["name"] as? String ?? "")
        case "arrange": return hands.arrange(obj["place"] as? String ?? "", expected: obj["expected"] as? [Int])
        case "numbers": return hints.show(obj["controls"] as? [Object] ?? [])
        case "number": return hints.take(obj["number"] as? Int ?? 0)
        case "input": return ["name": Audio.pick(obj["kind"] as? String ?? "") as Any? ?? NSNull()]
        case "hide_numbers": hints.clear()
        case "start": pill.show(""); CATransaction.flush()
        case "event": if let data = obj["event"] as? Object { pill.event(data) }
        case "settings": flash_open()
        case "close": flash_close()
        case "folder": if let path = obj["path"] as? String { return NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
        case "hide": if currentActivity(obj) { pill.show(""); beacon.holding = false; beacon.hide() }
        case "record": return audio.record(obj["path"] as? String ?? "")
        case "speed":
            // Without a value it only answers how fast the voice is now.
            if let value = obj["value"] as? NSNumber { audio.speed = Float(value.doubleValue) / 100 }
            return Int((audio.speed * 100).rounded())
        case "mic": return audio.mic(obj["on"] as? Bool ?? false)
        case "room":
            // Opt-in only. Off stops the tap at once and releases the system audio device.
            if obj["on"] as? Bool == true {
                guard Eyes.allowed else { return ["failure": "Screen & System Audio Recording is off.", "permission": "screen"] }
                return room.start()
            }
            room.stop()
        case "permissions":
            return ["access": AXIsProcessTrusted(), "mic": AVCaptureDevice.authorizationStatus(for: .audio) == .authorized, "screen": Eyes.allowed, "missing": Permissions.missing, "disk": Permissions.disk,
                    "drag": Setup.drag, "placed": Setup.placed]
        case "disk":
            guard Permissions.showDisk() else { return error("Open Privacy & Security, then Full Disk Access.") }
            Setup.beside()
            return ["disk": Permissions.disk]
        case "everything":
            Permissions.askAll(includeDisk: obj["includeDisk"] as? Bool ?? true) { Setup.beside() }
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
