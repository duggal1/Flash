import AppKit

// Blur only the light field inside our shape. Never read screen pixels.
enum GlassLight {
    // Sliding, separable box kernels. Repeat for a smooth falloff in linear time.
    static func soften(_ pixels: inout [UInt8], width: Int, height: Int, radius: Int) {
        precondition(width > 0 && height > 0 && pixels.count == width * height)
        guard radius > 0 else { return }
        var temp = pixels
        func pass(_ source: [UInt8], _ out: inout [UInt8], _ w: Int, _ h: Int) {
            for row in 0..<h {
                let base = row * w
                var sum = 0
                for x in 0..<min(radius, w) { sum += Int(source[base + x]) }
                for x in 0..<w {
                    if x + radius < w { sum += Int(source[base + x + radius]) }
                    if x > radius { sum -= Int(source[base + x - radius - 1]) }
                    let count = min(w - 1, x + radius) - max(0, x - radius) + 1
                    out[x * h + row] = UInt8((sum + count / 2) / count)
                }
            }
        }
        for _ in 0..<2 {
            pass(pixels, &temp, width, height)
            pass(temp, &pixels, height, width)
        }
    }

    static func paint(_ path: CGPath, in context: CGContext, tint: NSColor, dark: Bool) {
        let box = path.boundingBoxOfPath.insetBy(dx: -20, dy: -20).integral
        guard box.width > 40, box.height > 40 else { return }
        let width = Int(box.width / 3) + 1, height = Int(box.height / 3) + 1
        var mask = [UInt8](repeating: 0, count: width * height)
        mask.withUnsafeMutableBytes { raw in
            guard let plane = CGContext(data: raw.baseAddress, width: width, height: height,
              bitsPerComponent: 8, bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(),
              bitmapInfo: CGImageAlphaInfo.none.rawValue) else { return }
            plane.scaleBy(x: CGFloat(width)/box.width, y: CGFloat(height)/box.height)
            plane.translateBy(x: -box.minX, y: -box.minY)
            plane.setFillColor(gray: 1, alpha: 1)
            plane.addPath(path)
            plane.fillPath()
        }
        soften(&mask, width: width, height: height, radius: 3)
        context.saveGState()
        defer { context.restoreGState() }
        context.addPath(path)
        context.clip()
        let opaque = NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency
        context.setFillColor(NSColor(white: dark ? 0.125 : 0.995, alpha: opaque ? 1 : dark ? 0.91 : 0.88).cgColor)
        context.fill(box)
        guard let provider = CGDataProvider(data: Data(mask) as CFData),
              let edge = CGImage(maskWidth: width, height: height, bitsPerComponent: 8, bitsPerPixel: 8,
                                 bytesPerRow: width, provider: provider, decode: nil, shouldInterpolate: true)
        else { return }
        for (offset,color) in [(CGFloat(4), NSColor.white.withAlphaComponent(dark ? 0.20 : 0.67)),
                              (-5, tint.withAlphaComponent(dark ? 0.28 : 0.24)),
                              (-2, NSColor.black.withAlphaComponent(dark ? 0.17 : 0.095))] {
            context.saveGState()
            context.clip(to: box.offsetBy(dx: 0, dy: offset), mask: edge)
            context.setFillColor(color.cgColor)
            context.fill(box)
            context.restoreGState()
        }
    }
}
