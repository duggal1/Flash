import AppKit
import ApplicationServices

typealias Object = [String: Any]

// Run only when a visible, isolated browser check is requested.
@main struct VisibleChrome {
    @MainActor static func main() async throws {
        let calendar = CommandLine.arguments.contains("--calendar")
        let site = calendar ? "https://calendar.google.com/calendar/" : "https://mail.google.com/mail/"
        guard let browser = Chrome.application, let link = URL(string: site) else { exit(1) }
        let profile = FileManager.default.temporaryDirectory.appendingPathComponent("FlashChrome-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: false)
        let options = NSWorkspace.OpenConfiguration()
        options.createsNewApplicationInstance = true
        options.activates = false
        options.arguments = ["--user-data-dir=" + profile.path, "--no-first-run", "--no-default-browser-check"]
        let start = ProcessInfo.processInfo.systemUptime
        let app: NSRunningApplication = try await withCheckedThrowingContinuation { continuation in
            Chrome.open(link, in: browser, configuration: options) { app, failure in
                if let app { continuation.resume(returning: app) }
                else { continuation.resume(throwing: failure ?? CocoaError(.executableNotLoadable)) }
            }
        }
        let pid = app.processIdentifier
        print("Chrome pid", pid, "profile", profile.path)
        let root = AXUIElementCreateApplication(pid)
        var visible = false
        for _ in 0..<100 {
            try await Task.sleep(for: .milliseconds(100))
            let windows = CGWindowListCopyWindowInfo(.optionOnScreenOnly, kCGNullWindowID) as? [[String: Any]] ?? []
            guard let window = windows.first(where: {
                guard $0["kCGWindowOwnerPID"] as? Int32 == pid, $0["kCGWindowLayer"] as? Int == 0,
                      let rect = $0["kCGWindowBounds"] as? [String: Double] else { return false }
                return (rect["Width"] ?? 0) > 300 && (rect["Height"] ?? 0) > 200
            }) else { continue }
            if !visible {
                print("Visible after ms", Int((ProcessInfo.processInfo.systemUptime-start)*1000))
                visible = true
            }
            var title = window["kCGWindowName"] as? String ?? ""
            if AXIsProcessTrusted() {
                var w: CFTypeRef?, value: CFTypeRef?
                if AXUIElementCopyAttributeValue(root, "AXMainWindow" as CFString, &w) == .success, let w,
                   CFGetTypeID(w) == AXUIElementGetTypeID(),
                   AXUIElementCopyAttributeValue(w as! AXUIElement, "AXTitle" as CFString, &value) == .success {
                    title = value as? String ?? title
                }
            }
            if title.hasPrefix("accounts.google.com/") {
                print("Google sign-in redirect")
            }
            if title.contains(calendar ? "Calendar" : "Gmail") || title.contains("Sign in") || title.contains("Google Accounts") {
                print("Observed service or sign-in title", "after ms", Int((ProcessInfo.processInfo.systemUptime-start)*1000))
                let eyes = Eyes()
                for exact in [false, false, true] {
                    let began = ProcessInfo.processInfo.systemUptime
                    guard let scene = eyes.read(app, exact: exact) as? Object,
                          let controls = scene["controls"] as? [Object], !controls.isEmpty else { exit(3) }
                    print("AX ms",Int((ProcessInfo.processInfo.systemUptime-began)*1000),
                          "exact",exact,"controls",controls.count,"complete",scene["complete"] ?? false)
                    if exact && scene["complete"] as? Bool != true { exit(4) }
                }
                return
            }
        }
        print("visible", visible, "AX trusted", AXIsProcessTrusted(), "destination unverified")
        exit(2)
    }
}
