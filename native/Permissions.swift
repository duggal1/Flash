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
    /// Everything past microphone, app control and screen.
    static var rest: Bool { automation && input && calendars && reminders && contacts && photos }

    private static func allowed(_ bundle: String, ask: Bool) -> Bool {
        var target = AEAddressDesc()
        guard let id = bundle.data(using: .utf8) else { return false }
        let made = id.withUnsafeBytes { AECreateDesc(typeApplicationBundleID, $0.baseAddress, id.count, &target) }
        guard made == noErr else { return false }
        defer { AEDisposeDesc(&target) }
        return AEDeterminePermissionToAutomateTarget(&target, typeWildCard, typeWildCard, ask) == noErr
    }

    /// Asks for everything not yet allowed, one prompt after another, off the main thread.
    static var files: Bool { FileManager.default.isReadableFile(atPath: FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Safari/Bookmarks.plist").path) }
    /// What is still missing is asked for at launch, once for each build, after the first setup.
    static func askMissing(done: @escaping () -> Void) {
        let build = (try? FileManager.default.attributesOfItem(atPath: Bundle.main.executablePath ?? "")[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
        guard AXIsProcessTrusted(), AVCaptureDevice.authorizationStatus(for: .audio) == .authorized, !rest || !files,
              UserDefaults.standard.double(forKey: "askedBuild") != build else { return }
        UserDefaults.standard.set(build, forKey: "askedBuild")
        askAll(done: done)
    }
    static func askAll(done: @escaping () -> Void) {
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
            // Full Disk Access has no prompt. Its page is opened once, last.
            if !FileManager.default.isReadableFile(atPath: home.appendingPathComponent("Library/Safari/Bookmarks.plist").path),
               let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles") {
                DispatchQueue.main.async { NSWorkspace.shared.open(url) }
            }
            DispatchQueue.main.async(execute: done)
        }
    }
}
