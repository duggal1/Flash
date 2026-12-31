import AppKit
import ApplicationServices
import AVFoundation
import Contacts
import CoreGraphics
import EventKit
import IOKit.hid
import Photos

/// Every macOS permission Flash can use, asked for in one go, so someone who cannot reach a
/// keyboard is set up once and then has the whole Mac. Each one is still the person's choice:
/// macOS shows its own prompt, and a no is respected.
enum Permissions {
    /// Apps controlled through Apple Events, asked for when they are running.
    private static let apps = ["com.apple.systemevents", "com.apple.finder", "com.apple.Safari", "com.google.Chrome",
                               "com.apple.Music", "com.apple.mail", "com.apple.Notes", "com.apple.iCal", "com.apple.MobileSMS",
                               "com.apple.Terminal", "com.googlecode.iterm2", "com.apple.systempreferences"]

    static var automation: Bool { allowed("com.apple.systemevents", ask: false) }
    static var input: Bool { IOHIDCheckAccess(kIOHIDRequestTypeListenEvent) == kIOHIDAccessTypeGranted }
    static var calendars: Bool { EKEventStore.authorizationStatus(for: .event) == .fullAccess }
    static var reminders: Bool { EKEventStore.authorizationStatus(for: .reminder) == .fullAccess }
    static var contacts: Bool { CNContactStore.authorizationStatus(for: .contacts) == .authorized }
    static var photos: Bool { PHPhotoLibrary.authorizationStatus(for: .readWrite) == .authorized }
    static var missing: [String] {
        let checks = [("Input Monitoring", input), ("Post events", CGPreflightPostEventAccess()),
                      ("System Events", automation), ("Calendars", calendars), ("Reminders", reminders),
                      ("Contacts", contacts), ("Photos", photos)]
        return checks.compactMap { name, permitted in permitted ? nil : name }
    }

    // macOS has no public Full Disk Access status API. Probe the running app's
    // ability to open protected directories. Never enumerate or read their contents.
    static var disk: String {
        let library = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library")
        return diskStatus(["Safari", "Mail", "Messages"].map { library.appendingPathComponent($0) })
    }
    static func diskStatus(_ folders: [URL]) -> String {
        var opened = 0
        for folder in folders {
            let fd = Darwin.open(folder.path, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW)
            if fd < 0 {
                if errno == EPERM || errno == EACCES { return "denied" }
                continue
            }
            Darwin.close(fd)
            opened += 1
        }
        return opened >= 2 ? "detected" : "unknown"
    }

    @discardableResult static func showDisk() -> Bool {
        guard let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") else { return false }
        return NSWorkspace.shared.open(url)
    }

    private static func allowed(_ bundle: String, ask: Bool) -> Bool {
        var target = AEAddressDesc()
        guard let id = bundle.data(using: .utf8) else { return false }
        let made = id.withUnsafeBytes { AECreateDesc(typeApplicationBundleID, $0.baseAddress, id.count, &target) }
        guard made == noErr else { return false }
        defer { AEDisposeDesc(&target) }
        return AEDeterminePermissionToAutomateTarget(&target, typeWildCard, typeWildCard, ask) == noErr
    }

    private static var requesting = false
    static func askAll(includeDisk: Bool, done: @escaping () -> Void) {
        dispatchPrecondition(condition: .onQueue(.main))
        guard !requesting else { return }
        requesting = true
        DispatchQueue.global(qos: .userInitiated).async {
            let wait = DispatchSemaphore(value: 0)
            if AVCaptureDevice.authorizationStatus(for: .audio) == .notDetermined {
                AVCaptureDevice.requestAccess(for: .audio) { _ in wait.signal() }
                wait.wait()
            }
            if !AXIsProcessTrusted() {
                DispatchQueue.main.sync { _ = AXIsProcessTrustedWithOptions(["AXTrustedCheckOptionPrompt": true] as CFDictionary) }
            }
            if !CGPreflightScreenCaptureAccess() { _ = CGRequestScreenCaptureAccess() }
            if !input { _ = IOHIDRequestAccess(kIOHIDRequestTypeListenEvent) }
            if !IOHIDRequestAccess(kIOHIDRequestTypePostEvent) { _ = CGRequestPostEventAccess() }
            let running = Set(NSWorkspace.shared.runningApplications.compactMap(\.bundleIdentifier))
            for app in apps where app == "com.apple.systemevents" || running.contains(app) {
                _ = allowed(app, ask: true)
            }
            let store = EKEventStore()
            if EKEventStore.authorizationStatus(for: .event) == .notDetermined {
                store.requestFullAccessToEvents { _, _ in wait.signal() }
                wait.wait()
            }
            if EKEventStore.authorizationStatus(for: .reminder) == .notDetermined {
                store.requestFullAccessToReminders { _, _ in wait.signal() }
                wait.wait()
            }
            if CNContactStore.authorizationStatus(for: .contacts) == .notDetermined {
                CNContactStore().requestAccess(for: .contacts) { _, _ in wait.signal() }
                wait.wait()
            }
            if PHPhotoLibrary.authorizationStatus(for: .readWrite) == .notDetermined {
                PHPhotoLibrary.requestAuthorization(for: .readWrite) { _ in wait.signal() }
                wait.wait()
            }
            // Touching each folder is what asks for it.
            let home = FileManager.default.homeDirectoryForCurrentUser
            for folder in ["Desktop", "Documents", "Downloads"] {
                _ = try? FileManager.default.contentsOfDirectory(atPath: home.appendingPathComponent(folder).path)
            }
            let needsDisk = includeDisk && disk != "detected"
            DispatchQueue.main.async {
                requesting = false
                if needsDisk { showDisk() }
                done()
            }
        }
    }
}
