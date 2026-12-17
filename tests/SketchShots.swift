import AppKit

/// Headless pictures of Flash's drawing canvas. Nothing is shown on screen.
/// Usage: SketchShots LINES.txt OUTDIR [EVERY] [SCREEN.png]
/// With SCREEN, each frame is drawn over that picture, as it would be over the live screen.
/// Draws each sketch line in order and writes OUTDIR/frame-0001.png ... every EVERY lines, then final.png.
enum Eyes { static let width: CGFloat = 1280 }

@main struct SketchShots {
    static var screen: CGImage?
    static func save(_ image: CGImage, _ path: String) {
        var image = image
        if let screen, let ctx = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                                           space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
            let all = CGRect(x: 0, y: 0, width: image.width, height: image.height)
            ctx.draw(screen, in: all)
            ctx.draw(image, in: all)
            image = ctx.makeImage() ?? image
        }
        let rep = NSBitmapImageRep(cgImage: image)
        try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: path))
    }
    static func main() {
        let args = CommandLine.arguments
        guard args.count >= 3, let text = try? String(contentsOfFile: args[1], encoding: .utf8) else {
            print("usage: SketchShots LINES.txt OUTDIR [EVERY]"); exit(2)
        }
        let every = args.count > 3 ? max(1, Int(args[3]) ?? 1) : 1
        if args.count > 4, let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: args[4]) as CFURL, nil) {
            screen = CGImageSourceCreateImageAtIndex(source, 0, nil)
        }
        _ = NSApplication.shared
        let sketch = Sketch()
        sketch.offscreen = true
        // The picture's 1280 pixels across map onto a 1440 by 900 point screen.
        let area = CGRect(x: 0, y: 0, width: 1440, height: 900)
        let map = { (x: Double, y: Double) in CGPoint(x: x * 1440 / 1280, y: y * 1440 / 1280) }
        var frame = 0, failures = 0
        let lines = text.split(separator: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
            .map { $0.hasPrefix("sketch ") ? String($0.dropFirst(7)) : $0 }.filter { !$0.isEmpty }
        for (i, line) in lines.enumerated() {
            if let failed = sketch.draw(line, map: map, area: area) as? [String: Any] { failures += 1; print("not drawn: \(line) (\(failed["failure"] ?? ""))") }
            if (i + 1) % every == 0 || i == lines.count - 1, let image = sketch.image() {
                frame += 1
                save(image, String(format: "%@/frame-%04d.png", args[2], frame))
            }
        }
        if let image = sketch.image() { save(image, args[2] + "/final.png") }
        print("\(lines.count) lines, \(failures) not drawn, \(frame) frames")
    }
}
