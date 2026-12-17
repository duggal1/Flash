import AppKit

enum Chrome {
    static var application: URL? {
        NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.google.Chrome")
    }

    static func open(_ link: URL, in browser: URL, configuration: NSWorkspace.OpenConfiguration,
                     completion: @escaping (NSRunningApplication?, Error?) -> Void) {
        if configuration.createsNewApplicationInstance {
            configuration.arguments += ["--new-window", link.absoluteString]
            NSWorkspace.shared.openApplication(at: browser, configuration: configuration, completionHandler: completion)
            return
        }
        NSWorkspace.shared.open([link], withApplicationAt: browser, configuration: configuration,
                                completionHandler: completion)
    }
}
