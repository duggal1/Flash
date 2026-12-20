import AppKit

/// Chrome by its own scripting: the one way that says which tab a page went into, so Flash can go on
/// in its own tab, never opens a page twice and can close exactly what it opened.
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

    /// `how` is "window" for a window of its own, "add" for one more tab whatever is open, else "".
    /// `mine` is a tab Flash opened for this task and may go on in.
    static let script = """
    on run argv
      set u to item 1 of argv
      set how to item 2 of argv
      set mine to item 3 of argv
      with timeout of 2 seconds
        tell application id "com.google.Chrome"
          if mine is not "" then
            repeat with w in windows
              set ids to id of tabs of w
              repeat with i from 1 to count of ids
                if ((item i of ids) as text) is mine then
                  set URL of tab i of w to u
                  set active tab index of w to i
                  set index of w to 1
                  return "mine " & mine
                end if
              end repeat
            end repeat
          end if
          if how is "" then
            repeat with w in windows
              set urls to URL of tabs of w
              repeat with i from 1 to count of urls
                if (item i of urls) is u or (item i of urls) is (u & "/") then
                  set t to (id of tab i of w) as text
                  set active tab index of w to i
                  set index of w to 1
                  return "there " & t
                end if
              end repeat
            end repeat
          end if
          if how is "window" or (count of windows) is 0 then
            make new window
            set URL of active tab of front window to u
            return "new " & ((id of active tab of front window) as text)
          end if
          tell front window to make new tab with properties {URL:u}
          return "new " & ((id of active tab of front window) as text)
        end tell
      end timeout
    end run
    """

    /// What was done and the tab's id, or nil when Chrome can't be scripted: then the plain way is used.
    static func show(_ link: URL, how: String, mine: String) -> (did: String, tab: String)? {
        guard let said = run(script, [link.absoluteString, how, mine]) else { return nil }
        let parts = said.split(separator: " ")
        return parts.count == 2 && ["mine", "there", "new"].contains(parts[0]) ? (String(parts[0]), String(parts[1])) : nil
    }

    private static func run(_ script: String, _ arguments: [String]) -> String? {
        let process = Process(), out = Pipe()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        process.arguments = ["-e", script] + arguments
        process.standardOutput = out
        process.standardError = FileHandle.nullDevice
        let ended = DispatchSemaphore(value: 0)
        process.terminationHandler = { _ in ended.signal() }
        guard (try? process.run()) != nil else { return nil }
        guard ended.wait(timeout: .now() + 2.5) == .success else { process.terminate(); return nil }
        guard process.terminationStatus == 0 else { return nil }
        return String(decoding: out.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
