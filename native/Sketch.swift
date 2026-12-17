import AppKit
import QuartzCore

/// Flash draws on the screen: diagrams, notes and pictures, hand-drawn and in full colour. Every
/// click goes through the canvas to the app below. Lines arrive one by one while the model writes,
/// so a drawing builds up in front of the person.
///
///     box X Y W H COLOR [TEXT]           rounded box, tinted, with a soft shadow
///     circle X Y R COLOR [TEXT]
///     arrow X Y X Y COLOR [TEXT]         gently curved, with a head
///     text X Y SIZE COLOR TEXT
///     pen COLOR WIDTH X Y X Y ...        a smooth stroke through the points
///     fill COLOR [COLOR] X Y X Y X Y ... a filled shape with straight sides, two colours make a gradient
///     blob COLOR [COLOR] X Y X Y X Y ... the same with smooth curves through the points
///     ball X Y R COLOR [COLOR]           a filled circle, lit from the top left
///     brush COLOR WIDTH X Y X Y ...      a paintbrush stroke: tapered ends and bristle texture
///     spray COLOR X Y R [DOTS]           an airbrush: soft dots, thickest in the middle
///     glow X Y R COLOR                   soft light fading out, for suns, lamps, moons and highlights
///     paper [COLOR] [X Y W H]            a clean sheet under what follows, so it reads over any screen
///     clear
///
/// X and Y are picture pixels. COLOR is a name or #RRGGBB, light... or dark..., and /50 after it
/// makes it see-through: black/30 is a shadow.
final class Sketch {
    private let panel: NSPanel
    private let canvas = CALayer()
    private var random = SystemRandomNumberGenerator()
    private var shapes = 0
    private var display = CGRect.zero
    /// Draws without ever showing a window. For pictures made headless.
    var offscreen = false

    static let palette: [String: UInt32] = [
        "red": 0xE5484D, "orange": 0xF76B15, "amber": 0xFFB224, "yellow": 0xFFE629, "lime": 0x99D52A, "green": 0x30A46C,
        "teal": 0x12A594, "cyan": 0x00A2C7, "sky": 0x7CE2FE, "blue": 0x3E63DD, "indigo": 0x5B5BD6, "violet": 0x6E56CF,
        "purple": 0x8E4EC6, "pink": 0xE93D82, "rose": 0xFF8DCC, "brown": 0xAD7F58, "tan": 0xD4B48C, "gold": 0xD8B04B,
        "gray": 0x8B8D98, "slate": 0x5A6270, "black": 0x1C2024, "white": 0xFFFFFF, "skin": 0xF2C6A0, "navy": 0x1F2D5C,
        "cream": 0xFBF4E2, "beige": 0xE8DCC0, "ivory": 0xFFFDF0, "maroon": 0x7A1F2B, "olive": 0x7C8A3A, "mint": 0x9FE3C4,
        "coral": 0xFF7F66, "peach": 0xFFC9A3, "lavender": 0xC6B8F0, "silver": 0xC4C8CF, "charcoal": 0x33363B, "forest": 0x2F6B3A,
        "ocean": 0x1E6FA8, "sand": 0xE9D3A0, "chocolate": 0x5C3A21, "caramel": 0xC88A4A, "honey": 0xE8B04B, "cherry": 0xC8102E,
        "grass": 0x5FAE3E, "leaf": 0x4C9A2A, "stone": 0x9A9488, "wood": 0x8B5A2B, "sun": 0xFFC83D, "night": 0x141A33,
    ]
    static func color(_ name: String) -> NSColor? {
        var name = name.lowercased(), hex: UInt32?, alpha: CGFloat = 1
        if let cut = name.firstIndex(of: "/") {
            guard let percent = Double(name[name.index(after: cut)...]), (0...100).contains(percent) else { return nil }
            alpha = CGFloat(percent / 100)
            name = String(name[..<cut])
        }
        if name.hasPrefix("#"), name.count == 7 { hex = UInt32(name.dropFirst(), radix: 16) }
        var shade: CGFloat = 0
        for (prefix, amount) in [("light", 0.45), ("dark", -0.35)] where name.hasPrefix(prefix) && name.count > prefix.count {
            name.removeFirst(prefix.count)
            shade = amount
        }
        guard let rgb = hex ?? palette[name] else { return nil }
        let c = NSColor(srgbRed: CGFloat(rgb >> 16 & 255) / 255, green: CGFloat(rgb >> 8 & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
        let shaded = shade > 0 ? c.blended(withFraction: shade, of: .white)! : shade < 0 ? c.blended(withFraction: -shade, of: .black)! : c
        return shaded.withAlphaComponent(alpha)
    }

    init() {
        panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.ignoresMouseEvents = true
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        let root = NSView()
        root.wantsLayer = true
        canvas.isGeometryFlipped = true
        root.layer?.addSublayer(canvas)
        panel.contentView = root
    }

    /// One line of drawing. `map` turns picture pixels into screen points, top left first.
    func draw(_ line: String, map: (Double, Double) -> CGPoint, area: CGRect) -> Any {
        var words = line.split(separator: " ", omittingEmptySubsequences: true).map(String.init)
        guard !words.isEmpty else { return ["failure": "nothing to draw"] }
        let kind = words.removeFirst().lowercased()
        if kind == "clear" { clear(); return true }
        if shapes > 600 { return ["failure": "the drawing is full, clear it first"] }
        if display != area { place(area) }
        let number = { (i: Int) -> Double? in
            guard i < words.count, let value = Double(words[i]), value.isFinite, abs(value) <= 100_000 else { return nil }
            return value
        }
        func point(_ i: Int) -> CGPoint? {
            guard let x = number(i), let y = number(i + 1) else { return nil }
            let p = map(x, y)
            return CGPoint(x: p.x - area.minX, y: p.y - area.minY)
        }
        func scale(_ v: Double) -> CGFloat { CGFloat(v) * area.width / Eyes.width }
        func rest(_ from: Int) -> String { words.count > from ? words[from...].joined(separator: " ") : "" }
        func points(_ from: Int) -> [CGPoint] {
            let count = words.count - from
            guard count > 0, count.isMultiple(of: 2), count <= 800 else { return [] }
            let result = stride(from: from, to: words.count, by: 2).compactMap { point($0) }
            return result.count == count / 2 ? result : []
        }
        show()
        switch kind {
        case "pet":
            guard words.count == 5, let center = point(0), let width = number(2), (40...1280).contains(width),
                  ["dog", "cat"].contains(words[3]), let coat = Sketch.color(words[4]) else { return usage(kind) }
            portrait(cat: words[3] == "cat", center: center, width: scale(width), coat: coat)
        case "box":
            guard let a = point(0), let w = number(2), let h = number(3), words.count > 4, let c = Sketch.color(words[4]) else { return usage(kind) }
            let rect = CGRect(x: a.x, y: a.y, width: scale(w), height: scale(h))
            // Clean and bright: soft rounded corners, a gentle top-lit gradient, one crisp outline.
            let radius = min(24, rect.height / 3, rect.width / 4)
            let shape = CGPath(roundedRect: rect, cornerWidth: radius, cornerHeight: radius, transform: nil)
            add(fill: shape, c.blended(withFraction: 0.78, of: .white)!, to: c.blended(withFraction: 0.6, of: .white)!, shadow: true)
            add(stroke: shape, c.blended(withFraction: 0.08, of: .black)!, width: 2)
            label(rest(5), in: rect, c.blended(withFraction: 0.5, of: .black)!)
        case "circle":
            guard let a = point(0), let r = number(2), words.count > 3, let c = Sketch.color(words[3]) else { return usage(kind) }
            let rect = CGRect(x: a.x - scale(r), y: a.y - scale(r), width: scale(r) * 2, height: scale(r) * 2)
            add(fill: CGPath(ellipseIn: rect, transform: nil), c.blended(withFraction: 0.72, of: .white)!, shadow: true)
            add(stroke: oval(rect), c.blended(withFraction: 0.25, of: .black)!, width: 2.4)
            label(rest(4), in: rect.insetBy(dx: rect.width * 0.12, dy: rect.height * 0.12), c.blended(withFraction: 0.55, of: .black)!)
        case "arrow":
            guard let a = point(0), let b = point(2), words.count > 4, let c = Sketch.color(words[4]) else { return usage(kind) }
            let (path, head) = arrow(a, b)
            add(stroke: path, c, width: 2.8)
            add(stroke: head, c, width: 2.8, delay: 0.16)
            let text = rest(5)
            if !text.isEmpty {
                let mid = CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 - 16)
                label(text, in: CGRect(x: mid.x - 110, y: mid.y - 14, width: 220, height: 28), c.blended(withFraction: 0.3, of: .black)!, size: 17, backed: true)
            }
        case "text":
            guard let a = point(0), let size = number(2), words.count > 3, let c = Sketch.color(words[3]) else { return usage(kind) }
            let text = rest(4), font = scale(max(10, min(size, 140)))
            label(text, in: CGRect(x: a.x, y: a.y - font * 0.2, width: area.width - a.x, height: font * 1.5), c, size: font, centred: false)
        case "pen":
            guard words.count > 1, let c = Sketch.color(words[0]), let w = number(1) else { return usage(kind) }
            let p = points(2)
            guard p.count >= 2 else { return usage(kind) }
            add(stroke: smooth(p, closed: false), c, width: scale(max(0.5, min(w, 60))))
        case "fill", "blob":
            // Colours first, as many words as they wrote; then the points. Two points are corners.
            let lead = words.prefix { Double($0) == nil }
            let colours = lead.compactMap(Sketch.color)
            guard let c = colours.first else { return usage(kind) }
            let second = colours.count > 1 ? colours[1] : nil
            var p = points(lead.count)
            if p.count == 2 {
                let (a, b) = (p[0], p[1])
                p = [a, CGPoint(x: b.x, y: a.y), b, CGPoint(x: a.x, y: b.y)]
            }
            guard p.count >= 3 else { return usage(kind) }
            let path = CGMutablePath()
            if kind == "fill" { path.addLines(between: p); path.closeSubpath() } else { path.addPath(smooth(p, closed: true)) }
            add(fill: path, c, to: second)
        case "ball":
            guard let a = point(0), let r = number(2), words.count > 3, let c = Sketch.color(words[3]) else { return usage(kind) }
            let rect = CGRect(x: a.x - scale(r), y: a.y - scale(r), width: scale(r) * 2, height: scale(r) * 2)
            let light = words.count > 4 ? Sketch.color(words[4]) : nil
            add(fill: CGPath(ellipseIn: rect, transform: nil), light ?? c.blended(withFraction: 0.45, of: .white)!, to: c, radial: true)
        case "brush":
            guard words.count > 1, let c = Sketch.color(words[0]), let w = number(1) else { return usage(kind) }
            let p = points(2)
            guard p.count >= 2 else { return usage(kind) }
            brush(sample(p), c, width: scale(max(1, min(w, 120))))
        case "spray":
            guard let c = words.first.flatMap(Sketch.color), let a = point(1), let r = number(3) else { return usage(kind) }
            spray(a, radius: scale(max(2, min(r, 400))), c, dots: Int(min(max(number(4) ?? 260, 20), 1500)))
        case "glow":
            guard let a = point(0), let r = number(2), words.count > 3, let c = Sketch.color(words[3]) else { return usage(kind) }
            let rect = CGRect(x: a.x - scale(r), y: a.y - scale(r), width: scale(r) * 2, height: scale(r) * 2)
            let glow = CAGradientLayer()
            glow.type = .radial
            glow.frame = rect
            glow.colors = [c.cgColor, c.withAlphaComponent(c.alphaComponent * 0.35).cgColor, c.withAlphaComponent(0).cgColor]
            glow.locations = [0, 0.45, 1]
            glow.startPoint = CGPoint(x: 0.5, y: 0.5)
            glow.endPoint = CGPoint(x: 1, y: 1)
            appear(glow)
        case "paper":
            let c = words.first.flatMap(Sketch.color) ?? NSColor(srgbRed: 0.99, green: 0.98, blue: 0.95, alpha: 0.96)
            let start = words.first.flatMap(Sketch.color) == nil ? 0 : 1
            let rect: CGRect
            if let a = point(start), let w = number(start + 2), let h = number(start + 3) {
                rect = CGRect(x: a.x, y: a.y, width: scale(w), height: scale(h))
            } else {
                rect = CGRect(origin: .zero, size: canvas.bounds.size).insetBy(dx: canvas.bounds.width * 0.03, dy: canvas.bounds.height * 0.05)
            }
            add(fill: CGPath(roundedRect: rect, cornerWidth: 22, cornerHeight: 22, transform: nil), c, shadow: true)
        default:
            return ["failure": "draw with box, circle, arrow, text, pen, brush, spray, glow, fill, blob, ball, paper or clear"]
        }
        shapes += 1
        return true
    }

    /// The drawing as an image, without showing anything. For tests.
    func image() -> CGImage? {
        let size = canvas.bounds.size
        guard size.width > 0, let ctx = CGContext(data: nil, width: Int(size.width), height: Int(size.height), bitsPerComponent: 8, bytesPerRow: 0,
                                                  space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { return nil }
        ctx.setFillColor(NSColor.white.cgColor)
        ctx.fill(CGRect(origin: .zero, size: size))
        // Rendered inside a plain parent, the canvas flips exactly as it does on screen.
        let home = canvas.superlayer, holder = CALayer()
        holder.frame = canvas.frame
        holder.addSublayer(canvas)
        holder.render(in: ctx)
        home?.addSublayer(canvas)
        return ctx.makeImage()
    }
    func clear() {
        canvas.sublayers?.forEach { $0.removeFromSuperlayer() }
        if panel.isVisible { panel.orderOut(nil) }
        shapes = 0
    }

    private func usage(_ kind: String) -> Any { ["failure": "\(kind) is missing numbers or a colour"] }

    private func place(_ area: CGRect) {
        display = area
        guard let screen = NSScreen.screens.first(where: {
            ($0.deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber).map { CGDisplayBounds($0.uint32Value) } == area
        }) ?? NSScreen.main else { return }
        panel.setFrame(screen.frame, display: false)
        canvas.frame = CGRect(origin: .zero, size: screen.frame.size)
    }
    private func show() {
        if !offscreen, !panel.isVisible { panel.orderFrontRegardless() }
    }

    // MARK: Hand-drawn strokes

    private func jitter(_ amount: CGFloat) -> CGFloat { CGFloat.random(in: -amount...amount, using: &random) }
    /// A line as a pen draws it: slightly bowed, ends not quite exact, twice over.
    private func scribble(_ a: CGPoint, _ b: CGPoint, into path: CGMutablePath) {
        let length = hypot(b.x - a.x, b.y - a.y), wobble = min(3, max(0.6, length / 140))
        for _ in 0..<2 {
            let s = CGPoint(x: a.x + jitter(wobble), y: a.y + jitter(wobble)), e = CGPoint(x: b.x + jitter(wobble), y: b.y + jitter(wobble))
            let bow = length * 0.018
            let mid = CGPoint(x: (s.x + e.x) / 2 + jitter(bow), y: (s.y + e.y) / 2 + jitter(bow))
            path.move(to: s)
            path.addQuadCurve(to: e, control: mid)
        }
    }
    private func rough(_ r: CGRect) -> CGPath {
        let path = CGMutablePath(), c = [CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY), CGPoint(x: r.minX, y: r.maxY)]
        for i in 0..<4 { scribble(c[i], c[(i + 1) % 4], into: path) }
        return path
    }
    private func oval(_ r: CGRect) -> CGPath {
        let path = CGMutablePath()
        for pass in 0..<2 {
            let turn = CGFloat(pass) * 0.3 + jitter(0.2)
            let p = (0...24).map { i -> CGPoint in
                let t = CGFloat(i) / 24 * 2 * .pi + turn, k = 1 + jitter(0.025)
                return CGPoint(x: r.midX + cos(t) * r.width / 2 * k, y: r.midY + sin(t) * r.height / 2 * k)
            }
            path.addPath(smooth(p, closed: false))
        }
        return path
    }
    /// Catmull-Rom through every point, so a few points make an organic curve.
    private func smooth(_ p: [CGPoint], closed: Bool) -> CGPath {
        let path = CGMutablePath()
        guard p.count > 2 else { path.addLines(between: p); return path }
        let n = p.count
        func at(_ i: Int) -> CGPoint { closed ? p[(i + n) % n] : p[min(max(i, 0), n - 1)] }
        path.move(to: p[0])
        for i in 0..<(closed ? n : n - 1) {
            let p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2)
            path.addCurve(to: p2, control1: CGPoint(x: p1.x + (p2.x - p0.x) / 6, y: p1.y + (p2.y - p0.y) / 6),
                          control2: CGPoint(x: p2.x - (p3.x - p1.x) / 6, y: p2.y - (p3.y - p1.y) / 6))
        }
        if closed { path.closeSubpath() }
        return path
    }
    private func arrow(_ a: CGPoint, _ b: CGPoint) -> (CGPath, CGPath) {
        let length = hypot(b.x - a.x, b.y - a.y), bend = length * 0.08
        let normal = CGPoint(x: -(b.y - a.y) / max(length, 1), y: (b.x - a.x) / max(length, 1))
        let control = CGPoint(x: (a.x + b.x) / 2 + normal.x * bend, y: (a.y + b.y) / 2 + normal.y * bend)
        let line = CGMutablePath()
        line.move(to: a)
        line.addQuadCurve(to: b, control: control)
        let angle = atan2(b.y - control.y, b.x - control.x), size = min(16, max(9, length * 0.12))
        let head = CGMutablePath()
        for side in [-0.45, 0.45] {
            scribble(b, CGPoint(x: b.x - cos(angle + side) * size, y: b.y - sin(angle + side) * size), into: head)
        }
        return (line, head)
    }

    /// Points along the Catmull-Rom curve through `p`, close enough to look smooth.
    private func sample(_ p: [CGPoint]) -> [CGPoint] {
        guard p.count > 2 else { return p.count == 2 ? (0...12).map { i in let t = CGFloat(i) / 12; return CGPoint(x: p[0].x + (p[1].x - p[0].x) * t, y: p[0].y + (p[1].y - p[0].y) * t) } : p }
        let n = p.count
        func at(_ i: Int) -> CGPoint { p[min(max(i, 0), n - 1)] }
        var out = [CGPoint]()
        for i in 0..<(n - 1) {
            let p0 = at(i - 1), p1 = at(i), p2 = at(i + 1), p3 = at(i + 2)
            let steps = max(4, Int(hypot(p2.x - p1.x, p2.y - p1.y) / 6))
            for s in 0..<steps {
                let t = CGFloat(s) / CGFloat(steps), t2 = t * t, t3 = t2 * t
                func f(_ a: CGFloat, _ b: CGFloat, _ c: CGFloat, _ d: CGFloat) -> CGFloat {
                    0.5 * (2 * b + (-a + c) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (-a + 3 * b - 3 * c + d) * t3)
                }
                out.append(CGPoint(x: f(p0.x, p1.x, p2.x, p3.x), y: f(p0.y, p1.y, p2.y, p3.y)))
            }
        }
        out.append(p[n - 1])
        return out
    }
    /// A loaded brush: a body that swells and tapers, then thin bristle streaks in lighter and
    /// darker paint along it.
    private func brush(_ p: [CGPoint], _ color: NSColor, width: CGFloat) {
        func outline(_ offset: CGFloat, _ w: CGFloat) -> CGPath {
            var left = [CGPoint](), right = [CGPoint]()
            for i in p.indices {
                let a = p[max(i - 1, 0)], b = p[min(i + 1, p.count - 1)]
                let len = max(hypot(b.x - a.x, b.y - a.y), 0.001), nx = -(b.y - a.y) / len, ny = (b.x - a.x) / len
                let t = CGFloat(i) / CGFloat(max(p.count - 1, 1))
                let half = w / 2 * (0.25 + 0.75 * sin(.pi * min(1, t * 1.15 + 0.04))) * (1 + jitter(0.06))
                let c = CGPoint(x: p[i].x + nx * offset, y: p[i].y + ny * offset)
                left.append(CGPoint(x: c.x + nx * half, y: c.y + ny * half))
                right.append(CGPoint(x: c.x - nx * half, y: c.y - ny * half))
            }
            let path = CGMutablePath()
            path.addLines(between: left + right.reversed())
            path.closeSubpath()
            return path
        }
        add(fill: outline(0, width), color.withAlphaComponent(color.alphaComponent * 0.92))
        for k in 0..<max(3, Int(width / 5)) {
            let tone = k % 2 == 0 ? color.blended(withFraction: 0.3, of: .white)! : color.blended(withFraction: 0.3, of: .black)!
            let offset = jitter(width * 0.32)
            add(fill: outline(offset, max(0.8, width * CGFloat.random(in: 0.05...0.14, using: &random))), tone.withAlphaComponent(0.45 * color.alphaComponent))
        }
    }
    /// An airbrush: many small soft dots, denser towards the middle.
    private func spray(_ at: CGPoint, radius: CGFloat, _ color: NSColor, dots: Int) {
        let path = CGMutablePath()
        for _ in 0..<dots {
            let r = radius * pow(CGFloat.random(in: 0...1, using: &random), 1.6), t = CGFloat.random(in: 0...(2 * .pi), using: &random)
            let size = CGFloat.random(in: 0.6...2.4, using: &random) * max(1, radius / 60)
            path.addEllipse(in: CGRect(x: at.x + cos(t) * r - size / 2, y: at.y + sin(t) * r - size / 2, width: size, height: size))
        }
        add(fill: path, color.withAlphaComponent(color.alphaComponent * 0.7))
    }
    private func appear(_ layer: CALayer) {
        canvas.addSublayer(layer)
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        fade.duration = 0.25
        layer.add(fade, forKey: "fade")
    }

    // MARK: Layers

    private func add(stroke path: CGPath, _ color: NSColor, width: CGFloat, delay: Double = 0) {
        let layer = CAShapeLayer()
        layer.path = path
        layer.fillColor = nil
        layer.strokeColor = color.cgColor
        layer.lineWidth = width
        layer.lineCap = .round
        layer.lineJoin = .round
        canvas.addSublayer(layer)
        let grow = CABasicAnimation(keyPath: "strokeEnd")
        grow.fromValue = 0
        grow.toValue = 1
        grow.duration = 0.28
        grow.beginTime = CACurrentMediaTime() + delay
        grow.fillMode = .backwards
        grow.timingFunction = CAMediaTimingFunction(name: .easeOut)
        layer.add(grow, forKey: "draw")
    }
    private func add(fill path: CGPath, _ color: NSColor, to second: NSColor? = nil, shadow: Bool = false, radial: Bool = false) {
        let shape = CAShapeLayer()
        shape.path = path
        let layer: CALayer
        if let second {
            let gradient = CAGradientLayer()
            gradient.frame = path.boundingBoxOfPath
            gradient.colors = [color.cgColor, second.cgColor]
            if radial {
                gradient.type = .radial
                gradient.startPoint = CGPoint(x: 0.35, y: 0.3)
                gradient.endPoint = CGPoint(x: 1.05, y: 1.05)
            }
            shape.frame = gradient.bounds
            shape.path = path.copy(using: [CGAffineTransform(translationX: -gradient.frame.minX, y: -gradient.frame.minY)])
            gradient.mask = shape
            layer = gradient
        } else {
            shape.fillColor = color.cgColor
            layer = shape
        }
        if shadow {
            layer.shadowColor = NSColor.black.cgColor
            layer.shadowOpacity = 0.14
            layer.shadowRadius = 14
            layer.shadowOffset = CGSize(width: 0, height: 6)
        }
        canvas.addSublayer(layer)
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        fade.duration = 0.2
        layer.add(fade, forKey: "fade")
    }
    private func label(_ text: String, in rect: CGRect, _ color: NSColor, size: CGFloat = 0, centred: Bool = true, backed: Bool = false) {
        guard !text.isEmpty else { return }
        var points = size > 0 ? size : min(26, max(12, rect.height * 0.32))
        let face = { (p: CGFloat) in NSFont(name: "Noteworthy-Bold", size: p) ?? NSFont(name: "MarkerFelt-Wide", size: p) ?? .boldSystemFont(ofSize: p) }
        let style = NSMutableParagraphStyle()
        style.alignment = centred ? .center : .left
        var string = NSAttributedString(string: text, attributes: [.font: face(points), .foregroundColor: color, .paragraphStyle: style])
        let room = rect.insetBy(dx: centred ? 8 : 0, dy: 2)
        // Smaller until it fits, and no word is ever broken across two lines.
        let longest = text.split(separator: " ").map(String.init).max { $0.count < $1.count } ?? text
        func wide(_ p: CGFloat) -> Bool { (longest as NSString).size(withAttributes: [.font: face(p)]).width > room.width }
        while centred, points > 10, string.boundingRect(with: CGSize(width: room.width, height: .greatestFiniteMagnitude), options: .usesLineFragmentOrigin).height > room.height || centred && points > 10 && wide(points) {
            points -= 1
            string = NSAttributedString(string: text, attributes: [.font: face(points), .foregroundColor: color, .paragraphStyle: style])
        }
        let height = min(room.height, string.boundingRect(with: CGSize(width: room.width, height: .greatestFiniteMagnitude), options: .usesLineFragmentOrigin).height + 4)
        let layer = CATextLayer()
        layer.string = string
        layer.isWrapped = true
        layer.alignmentMode = centred ? .center : .left
        if backed {
            // A label over lines stays readable.
            let width = min(room.width, string.boundingRect(with: CGSize(width: room.width, height: .greatestFiniteMagnitude), options: .usesLineFragmentOrigin).width + 14)
            let back = CALayer()
            back.frame = CGRect(x: room.midX - width / 2, y: room.midY - height / 2 - 1, width: width, height: height + 2)
            back.backgroundColor = NSColor.white.withAlphaComponent(0.94).cgColor
            back.cornerRadius = min(12, (height + 2) / 2)
            canvas.addSublayer(back)
        }
        layer.contentsScale = panel.screen?.backingScaleFactor ?? 2
        if !centred {
            // Free text sits straight on the live screen: a soft halo keeps it readable over anything.
            layer.shadowColor = NSColor.white.cgColor
            layer.shadowOpacity = 1
            layer.shadowRadius = 3.5
            layer.shadowOffset = .zero
        }
        layer.frame = CGRect(x: room.minX, y: centred ? room.midY - height / 2 : room.minY, width: room.width, height: height)
        canvas.addSublayer(layer)
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 0
        fade.toValue = 1
        fade.duration = 0.25
        layer.add(fade, forKey: "fade")
    }
}

private extension Sketch {
    /// Portrait coordinates are fractions of a 200-unit square, reflected about the nose.
    func portrait(cat: Bool, center: CGPoint, width: CGFloat, coat: NSColor) {
        let unit = width / 200
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: center.x + x * unit, y: center.y + y * unit)
        }
        func shade(_ amount: CGFloat) -> NSColor {
            coat.blended(withFraction: abs(amount), of: amount < 0 ? .black : .white) ?? coat
        }
        func oval(_ x: CGFloat, _ y: CGFloat, _ rx: CGFloat, _ ry: CGFloat, _ color: NSColor, _ end: NSColor? = nil) {
            let rect = CGRect(origin: p(x - rx, y - ry), size: CGSize(width: 2 * rx * unit, height: 2 * ry * unit))
            add(fill: CGPath(ellipseIn: rect, transform: nil), color, to: end, radial: true)
        }
        let ink = NSColor(white: 0.08, alpha: 1)
        for side: CGFloat in [-1, 1] {
            let ear = cat ? [p(18*side,-50),p(79*side,-94),p(72*side,-11),p(51*side,4)] :
                [p(36*side,-59),p(83*side,-44),p(94*side,14),p(77*side,65),p(50*side,48)]
            add(fill: smooth(ear, closed: true), shade(-0.1), to: shade(-0.58))
            if cat {
                add(fill: smooth([p(39*side,-50),p(74*side,-84),p(64*side,-25)], closed: true),
                    NSColor.systemPink.withAlphaComponent(0.32))
            }
        }
        oval(0, 0, 70, 72, shade(0.32), shade(-0.37))
        for side: CGFloat in [-1, 1] {
            func q(_ x: CGFloat, _ y: CGFloat) -> CGPoint { p(side*x, y) }
            for i in 0..<120 {
                let x = CGFloat(i % 15) * 4 + jitter(2)
                let y = CGFloat(i / 15) * 8 - 46 + jitter(4)
                let path = smooth([q(x,y),q(x+6,y-7),q(x+11,y-9)], closed: false)
                add(stroke: path, shade(i.isMultiple(of: 3) ? -0.6 : 0.85).withAlphaComponent(0.24), width: unit * 0.6)
            }
            let x = side * 30
            oval(x, -7, 17, 13, shade(-0.72), shade(-0.14))
            oval(x, -6, 12, 10, ink)
            oval(x, -5, 8.7, 8.7, cat ? .systemGreen : .systemBrown, ink)
            oval(x, -5, cat ? 2.5 : 6, 7, ink)
            oval(x-3, -9, 2.3, 2.3, .white)
            oval(x+4, -2, 0.9, 0.9, .white)
        }
        let nose: CGFloat = cat ? 20 : 32
        oval(0, nose+28, 21, 14, shade(0.5), shade(-0.2))
        for side: CGFloat in [-1,1] {
            oval(side*14, nose+11, 21, 19, shade(0.78), shade(0.2))
            for i in 0..<6 {
                let y = nose + CGFloat(i)*2 + 5
                oval(side*(16 + CGFloat(i%2)*5), y, 0.7, 0.7, shade(-0.55))
                if cat {
                    let whisker = smooth([p(side*21,y),p(side*53,y-6),p(side*92,y+CGFloat(i)*4-18)], closed: false)
                    add(stroke: whisker, .white.withAlphaComponent(0.8), width: unit*0.65)
                }
            }
        }
        let r: CGFloat = cat ? 10 : 19
        add(fill: smooth([p(-r,nose-4),p(0,nose-r*0.55),p(r,nose-4),p(0,nose+r*0.65)], closed: true),
            cat ? .systemPink : .darkGray, to: ink)
        for side: CGFloat in [-1,1] {
            oval(side*r*0.53, nose, r*0.23, r*0.14, ink)
            add(stroke: smooth([p(0,nose+5),p(0,nose+18),p(side*12,nose+26),p(side*26,nose+24)], closed: false),
                ink, width: unit*1.1)
        }
    }
}
