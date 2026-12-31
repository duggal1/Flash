import Foundation

@main
struct PermissionsTests {
    static func main() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let folder = root.appendingPathComponent("Folder")
        let missing = root.appendingPathComponent("Missing")
        let blocked = root.appendingPathComponent("Blocked")
        let link = root.appendingPathComponent("Link")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: blocked, withIntermediateDirectories: true)
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: folder)
        defer {
            _ = chmod(blocked.path, 0o700)
            try? FileManager.default.removeItem(at: root)
        }
        precondition(Permissions.diskStatus([missing, folder]) == "unknown")
        precondition(Permissions.diskStatus([folder, link]) == "unknown")
        precondition(Permissions.diskStatus([root, folder]) == "detected")
        precondition(chmod(blocked.path, 0) == 0)
        precondition(Permissions.diskStatus([root, folder, blocked]) == "denied")
        print("PASS protected directory checks, absent folder, link and denied access")
    }
}
