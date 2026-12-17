import AppKit
import QuartzCore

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

    static func base(dark: Bool) -> CGColor {
        let opaque = NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency
        return NSColor(white: dark ? 0.125 : 0.995, alpha: opaque ? 1 : dark ? 0.91 : 0.88).cgColor
    }
    static func paint(_ path: CGPath, in context: CGContext, tint: NSColor, dark: Bool) {
        guard let (light, box) = light(path, tint: tint, dark: dark) else { return }
        context.saveGState()
        context.addPath(path)
        context.clip()
        context.setFillColor(base(dark: dark))
        context.fill(box)
        context.interpolationQuality = .low
        context.draw(light, in: box)
        context.restoreGState()
    }
    /// The edge light for a shape, at a third of its size.
    static func light(_ path: CGPath, tint: NSColor, dark: Bool) -> (CGImage, CGRect)? {
        let box = path.boundingBoxOfPath.insetBy(dx: -20, dy: -20).integral
        guard box.width > 40, box.height > 40 else { return nil }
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
        // Mix all three lights once, at the mask's size, and draw one image. Filling through a
        // scaled mask three times took longer than a whole display frame.
        let lights: [(shift: CGFloat, r: Float, g: Float, b: Float, a: Float)] = [
            (4, .white, dark ? 0.20 : 0.67), (-5, tint, dark ? 0.28 : 0.24), (-2, .black, dark ? 0.17 : 0.095)
        ].map { (shift: CGFloat, color: NSColor, alpha: CGFloat) in
            let c = color.usingColorSpace(.sRGB) ?? color
            return (shift * CGFloat(height) / box.height, Float(c.redComponent), Float(c.greenComponent), Float(c.blueComponent), Float(alpha))
        }
        var pixels = [UInt8](repeating: 0, count: width * height * 4)
        for row in 0..<height {
            // Memory runs top down while the view's y runs along the mask's, so a shift adds rows.
            let rows = lights.map { light -> (Int, Int, Float) in
                let at = min(CGFloat(height - 1), max(0, CGFloat(row) + light.shift)), low = Int(at)
                return (low * width, min(height - 1, low + 1) * width, Float(at) - Float(low))
            }
            for x in 0..<width {
                var r: Float = 0, g: Float = 0, b: Float = 0, a: Float = 0
                for k in 0..<3 {
                    let (near, far, part) = rows[k], light = lights[k]
                    let covered = Float(mask[near + x]) * (1 - part) + Float(mask[far + x]) * part
                    let alpha = light.a * (1 - covered / 255), keep = 1 - alpha
                    r = r * keep + light.r * alpha
                    g = g * keep + light.g * alpha
                    b = b * keep + light.b * alpha
                    a = a * keep + alpha
                }
                let i = (row * width + x) * 4
                pixels[i] = UInt8(r * 255); pixels[i + 1] = UInt8(g * 255); pixels[i + 2] = UInt8(b * 255); pixels[i + 3] = UInt8(a * 255)
            }
        }
        guard let provider = CGDataProvider(data: Data(pixels) as CFData),
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let light = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: width * 4, space: space,
                                  bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider,
                                  decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { return nil }
        return (light, box)
    }
}

/// The glass behind the pill. The GPU scales and clips it, so the main thread only draws text.
final class GlassView: NSView {
    private let sheet = CALayer(), shine = CALayer(), shape = CAShapeLayer()
    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        sheet.frame = bounds
        shape.frame = bounds
        sheet.mask = shape
        // Image rows follow the pill's downward y.
        shine.transform = CATransform3DMakeScale(1, -1, 1)
        sheet.addSublayer(shine)
        layer?.addSublayer(sheet)
    }
    required init?(coder: NSCoder) { nil }
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
    /// `path` uses the pill's coordinates, with y pointing down.
    func show(_ path: CGPath, tint: NSColor, dark: Bool) {
        guard let (light, box) = GlassLight.light(path, tint: tint, dark: dark) else { return }
        var up = CGAffineTransform(a: 1, b: 0, c: 0, d: -1, tx: 0, ty: bounds.height)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        sheet.backgroundColor = GlassLight.base(dark: dark)
        shape.path = path.copy(using: &up)
        shine.contents = light
        shine.bounds = CGRect(origin: .zero, size: box.size)
        shine.position = CGPoint(x: box.midX, y: bounds.height - box.midY)
        CATransaction.commit()
    }
}
