import AppKit
import QuartzCore

/// A soft body hung from the cursor's tip. The tip is always exact. The body trails the
/// motion, stretches along it, and wobbles once or twice when the tip stops.
/// `ui/Cursor.tsx` runs the same model with the same numbers.
struct Jelly {
    private(set) var pull = CGVector.zero
    private var speed = CGVector.zero
    static let reach: CGFloat = 34
    var calm: Bool { hypot(pull.dx, pull.dy) < 0.15 && hypot(speed.dx, speed.dy) < 4 }

    mutating func step(velocity v: CGVector, dt: CGFloat) {
        let rate = hypot(v.dx, v.dy), drag = Jelly.reach * tanh(rate * 0.018 / Jelly.reach)
        let aim = rate > 0.01 ? CGVector(dx: -v.dx / rate * drag, dy: -v.dy / rate * drag) : .zero
        let parts = max(1, Int(ceil(dt / 0.004))), h = dt / CGFloat(parts)
        for _ in 0..<parts {
            speed.dx += ((aim.dx - pull.dx) * 620 - speed.dx * 19) * h
            speed.dy += ((aim.dy - pull.dy) * 620 - speed.dy * 19) * h
            pull.dx += speed.dx * h
            pull.dy += speed.dy * h
        }
    }
    /// `hang` points from the tip into the body. `size` is the body's length.
    func warp(_ q: CGPoint, hang: CGVector, size: CGFloat) -> CGPoint {
        let d = hypot(pull.dx, pull.dy)
        guard d > 0.01 else { return q }
        let e = CGVector(dx: pull.dx / d, dy: pull.dy / d), s = min(1, d / size)
        let along = q.x * e.dx + q.y * e.dy, wide = 1 / pow(1 + s, 0.55)
        let side = CGPoint(x: q.x - along * e.dx, y: q.y - along * e.dy)
        // A pull toward the tip would fold the body over itself, so only the rest of it bends.
        let fold = min(0, pull.dx * hang.dx + pull.dy * hang.dy)
        let w = min(1.2, hypot(q.x, q.y) / size), bend = 0.55 * w * w
        return CGPoint(x: along * (1 + s * 0.85) * e.dx + side.x * wide + (pull.dx - fold * hang.dx) * bend,
                       y: along * (1 + s * 0.85) * e.dy + side.y * wide + (pull.dy - fold * hang.dy) * bend)
    }
}

/// Black body, light pink edge. Coordinates are the shared 50-unit box, y down.
enum CursorShape {
    static func tip(_ name: String) -> CGPoint {
        switch name {
        case "point": return CGPoint(x: 12.6, y: 3.5)
        case "open", "closed": return CGPoint(x: 26, y: 24)
        case "text", "wide": return CGPoint(x: 25, y: 25)
        default: return CGPoint(x: 11, y: 5.6)
        }
    }
    /// Where the body hangs, y down. Symmetric shapes stretch but do not hang.
    static func hang(_ name: String) -> CGVector {
        switch name {
        case "point": return CGVector(dx: 0.42, dy: 0.91)
        case "arrow": return CGVector(dx: 0.6, dy: 0.8)
        default: return .zero
        }
    }
    static func edge(_ tint: NSColor) -> [CGColor] {
        [0.62, 0.4, 0.14].map { (tint.blended(withFraction: $0, of: .white) ?? tint).cgColor }
    }
    static let body = NSColor(srgbRed: 0.035, green: 0.03, blue: 0.04, alpha: 1).cgColor
    /// The same cursor as a plain image, for the person's own pointer over the pill.
    static func pointer(_ name: String, tint: NSColor) -> NSCursor {
        let scale: CGFloat = 0.62, tip = tip(name)
        let image = NSImage(size: NSSize(width: 34, height: 34), flipped: true) { _ in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            ctx.translateBy(x: 1, y: 1)
            ctx.scaleBy(x: scale, y: scale)
            let path = cursorPath(name)
            ctx.addPath(path)
            ctx.setFillColor(body)
            ctx.fillPath()
            ctx.addPath(path.copy(strokingWithWidth: 3.4, lineCap: .round, lineJoin: .round, miterLimit: 1))
            ctx.clip()
            let space = CGColorSpace(name: CGColorSpace.sRGB)!
            if let fade = CGGradient(colorsSpace: space, colors: edge(tint) as CFArray, locations: [0, 0.5, 1]) {
                ctx.drawLinearGradient(fade, start: CGPoint(x: 8, y: 4), end: CGPoint(x: 36, y: 44), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
            }
            return true
        }
        return NSCursor(image: image, hotSpot: NSPoint(x: 1 + tip.x * scale, y: 1 + tip.y * scale))
    }
}

/// The agent's own pointer. It condenses out of a soft light, flies a slight arc, sends one
/// pulse where it lands, settles like liquid, then dissolves. Positions refer to the tip.
final class Beacon {
    static let side: CGFloat = 300
    private static let scale: CGFloat = 1.2, puffs = 22
    private let window = NSPanel(contentRect: NSRect(x: 0, y: 0, width: side, height: side), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    let root = CALayer()
    private let glow = CAGradientLayer(), pulse = CAGradientLayer()
    private let edge = CAGradientLayer(), edgeMask = CAShapeLayer(), body = CAShapeLayer()
    private var mist = [CAGradientLayer]()
    private let tag = CATextLayer(), plate = CALayer()
    private var timer: Timer?
    private var last: CGPoint?
    private var jelly = Jelly()
    private var trail = [(at: CGPoint, time: Double)]()
    var tint = NSColor(srgbRed: 0, green: 166/255, blue: 244/255, alpha: 1) { didSet { if tint != oldValue { paint() } } }
    var travel: Double = 1

    init() {
        window.isOpaque = false
        window.backgroundColor = .clear
        window.ignoresMouseEvents = true
        window.hasShadow = false
        window.level = .statusBar
        window.hidesOnDeactivate = false
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        let view = NSView(frame: NSRect(x: 0, y: 0, width: Beacon.side, height: Beacon.side))
        view.wantsLayer = true
        window.contentView = view
        root.frame = view.bounds
        let m = Beacon.side / 2
        // Overlapping radial lights read as one blurred ribbon and cost no filter pass.
        mist = (0..<Beacon.puffs).map { i in
            let light = CAGradientLayer(), size = 44 + 26 * CGFloat(i) / CGFloat(Beacon.puffs - 1)
            light.bounds = CGRect(x: 0, y: 0, width: size, height: size)
            light.opacity = 0
            return light
        }
        for light in mist + [glow, pulse] {
            light.type = .radial
            light.startPoint = CGPoint(x: 0.5, y: 0.5)
            light.endPoint = CGPoint(x: 1, y: 1)
        }
        glow.bounds = CGRect(x: 0, y: 0, width: 116, height: 116)
        pulse.bounds = CGRect(x: 0, y: 0, width: 110, height: 110)
        pulse.position = CGPoint(x: m, y: m)
        pulse.opacity = 0
        body.frame = root.bounds
        body.fillColor = CursorShape.body
        edge.frame = root.bounds
        edgeMask.frame = root.bounds
        edgeMask.fillColor = nil
        edgeMask.strokeColor = NSColor.white.cgColor
        edgeMask.lineWidth = 2.8
        edgeMask.lineJoin = .round
        edge.mask = edgeMask
        plate.backgroundColor = CursorShape.body
        plate.cornerRadius = 13
        plate.isHidden = true
        tag.font = Type.ns(14)
        tag.fontSize = 14
        tag.foregroundColor = .white
        tag.truncationMode = .end
        plate.addSublayer(tag)
        (mist + [glow, pulse, body, edge, plate]).forEach(root.addSublayer)
        view.layer?.addSublayer(root)
    }
    func paint() {
        let rose = tint.blended(withFraction: 0.35, of: .white) ?? tint
        // The trail drifts from the theme colour towards its warmer and cooler neighbours.
        func turned(_ by: CGFloat) -> NSColor {
            guard let c = tint.usingColorSpace(.sRGB) else { return rose }
            return NSColor(hue: (c.hueComponent + by + 1).truncatingRemainder(dividingBy: 1), saturation: c.saturationComponent * 0.55, brightness: 1, alpha: 1)
        }
        let peach = turned(0.04), lilac = turned(-0.08)
        func fade(_ c: NSColor, _ a: CGFloat) -> [CGColor] { [a, a * 0.42, a * 0.1, 0].map { c.withAlphaComponent($0).cgColor } }
        for (i, light) in mist.enumerated() {
            // Rose beside the cursor, drifting through peach to lilac at the far end.
            let t = CGFloat(i) / CGFloat(Beacon.puffs - 1)
            let color = t < 0.5 ? lilac.blended(withFraction: t * 2, of: peach) : peach.blended(withFraction: t * 2 - 1, of: rose)
            light.colors = fade(color ?? rose, 0.42)
            light.locations = [0, 0.3, 0.62, 1]
        }
        glow.colors = fade(rose, 0.5)
        glow.locations = [0, 0.3, 0.62, 1]
        pulse.colors = [NSColor.white.withAlphaComponent(0.95).cgColor, rose.withAlphaComponent(0.5).cgColor, rose.withAlphaComponent(0).cgColor]
        pulse.locations = [0, 0.3, 0.75]
        edge.colors = CursorShape.edge(tint)
    }
    /// Place the tip at `p` and shape the body for the motion that brought it there.
    func pose(at p: CGPoint, dt: Double, gesture: String, still: Bool = false) {
        let m = Beacon.side / 2, now = (trail.last?.time ?? 0) + dt
        let v = last.map { CGVector(dx: (p.x - $0.x) / max(0.001, dt), dy: (p.y - $0.y) / max(0.001, dt)) } ?? .zero
        if still { jelly = Jelly() } else { jelly.step(velocity: v, dt: CGFloat(dt)) }
        last = p
        trail.append((p, now))
        trail.removeAll { now - $0.time > 0.2 }

        let tip = CursorShape.tip(gesture), hang = CursorShape.hang(gesture), k = Beacon.scale
        let path = CGMutablePath()
        // AppKit is y up, the shapes are y down.
        func put(_ q: CGPoint) -> CGPoint {
            let w = jelly.warp(CGPoint(x: (q.x - tip.x) * k, y: (tip.y - q.y) * k), hang: CGVector(dx: hang.dx, dy: -hang.dy), size: 46)
            return CGPoint(x: m + w.x, y: m + w.y)
        }
        cursorPath(gesture).applyWithBlock { item in
            let q = item.pointee.points
            switch item.pointee.type {
            case .moveToPoint: path.move(to: put(q[0]))
            case .addLineToPoint: path.addLine(to: put(q[0]))
            case .addQuadCurveToPoint: path.addQuadCurve(to: put(q[1]), control: put(q[0]))
            case .addCurveToPoint: path.addCurve(to: put(q[2]), control1: put(q[0]), control2: put(q[1]))
            case .closeSubpath: path.closeSubpath()
            @unknown default: break
            }
        }
        let box = path.boundingBox, heart = CGPoint(x: box.midX, y: box.midY)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        body.path = path
        edgeMask.path = path
        // The gradient follows the stretched body, so its light end never slides off.
        edge.startPoint = CGPoint(x: box.minX / Beacon.side, y: box.maxY / Beacon.side)
        edge.endPoint = CGPoint(x: box.maxX / Beacon.side, y: box.minY / Beacon.side)
        glow.position = heart
        // Very fast flights are gathered in, so the ribbon always ends softly inside the window.
        let points = trail.map { CGPoint(x: $0.at.x - p.x, y: $0.at.y - p.y) }
        var length: CGFloat = 0
        for (a, b) in zip(points, points.dropFirst()) { length += hypot(b.x - a.x, b.y - a.y) }
        let fit = min(1, 108 / max(1, length)), shown = still ? 0 : min(1, length / 60)
        for (i, light) in mist.enumerated() {
            let t = CGFloat(i) / CGFloat(Beacon.puffs - 1), at = t * CGFloat(points.count - 1)
            let a = points[Int(at)], b = points[min(points.count - 1, Int(at) + 1)], f = at - floor(at)
            light.position = CGPoint(x: heart.x + (a.x + (b.x - a.x) * f) * fit, y: heart.y + (a.y + (b.y - a.y) * f) * fit)
            light.opacity = Swift.Float(shown * t * 0.8)
        }
        window.setFrameOrigin(CGPoint(x: p.x - m, y: p.y - m))
        CATransaction.commit()
    }
    private func dissolve(_ out: Bool, _ time: Double) {
        for (key, from, to) in [("transform.scale", 0.72, 1.0), ("opacity", 0.0, 1.0)] {
            let a = CABasicAnimation(keyPath: key)
            a.fromValue = out ? to : from
            a.toValue = out ? from : to
            a.duration = time
            a.timingFunction = CAMediaTimingFunction(controlPoints: 0.22, 1, 0.36, 1)
            root.add(a, forKey: key)
        }
        root.opacity = out ? 0 : 1
    }
    /// While Flash works, its cursor stays on screen between steps. It is Flash's body.
    var holding = false
    func hide() { timer?.invalidate(); timer = nil; window.orderOut(nil); last = nil; trail = []; jelly = Jelly() }
    /// Work is over: the cursor rests a moment, then dissolves.
    func release() {
        holding = false
        guard window.isVisible, let at = last, let main = NSScreen.screens.first else { return }
        show(CGRect(x: at.x, y: main.frame.maxY - at.y, width: 0, height: 0), gesture: "arrow")
    }
    private func land() {
        let grow = CABasicAnimation(keyPath: "transform.scale"), fade = CABasicAnimation(keyPath: "opacity")
        grow.fromValue = 0.1; grow.toValue = 1.5
        fade.fromValue = 1; fade.toValue = 0
        for a in [grow, fade] {
            a.duration = 0.62
            a.timingFunction = CAMediaTimingFunction(controlPoints: 0.22, 1, 0.36, 1)
            pulse.add(a, forKey: a.keyPath)
        }
    }
    /// Beside the tip, on the side the cursor's body does not cover.
    private func name(_ text: String, _ scale: CGFloat) {
        plate.isHidden = text.isEmpty
        guard !text.isEmpty else { return }
        let m = Beacon.side / 2, width = min(128, ceil((text as NSString).size(withAttributes: [.font: Type.ns(14)]).width) + 1)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        tag.string = text
        tag.contentsScale = scale
        plate.frame = CGRect(x: m + 4, y: m + 12, width: width + 20, height: 26)
        tag.frame = CGRect(x: 10, y: 4, width: width, height: 18)
        CATransaction.commit()
    }
    /// Returns how long the flight takes, so the click lands with the cursor.
    @discardableResult func show(_ rect: CGRect, gesture: String, label: String = "") -> Double {
        guard let main = NSScreen.screens.first else { return 0 }
        let target = CGPoint(x: rect.midX, y: main.frame.maxY - rect.midY)
        guard let screen = NSScreen.screens.first(where: { $0.frame.insetBy(dx: -1, dy: -1).contains(target) }) else { return 0 }
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || travel == 0
        let fresh = !window.isVisible || last == nil
        // A new cursor flies in from just below and beside, so you see where it came from.
        let start = fresh ? CGPoint(x: target.x + (target.x > screen.frame.midX ? -150 : 150),
                                    y: target.y + (target.y > screen.frame.midY ? -110 : 110)) : last!
        let dx = target.x - start.x, dy = target.y - start.y, d = max(1, hypot(dx, dy))
        let flight = still || d < 6 ? 0 : min(0.26, 0.09 + 0.0065 * sqrt(d)) * max(0.1, travel)
        // A hand never moves in a ruler line.
        func along(_ t: Double) -> CGPoint {
            let s = CGFloat(t * t * t * (10 + t * (-15 + 6 * t))), bow = min(46, d * 0.09) * 4 * s * (1 - s)
            return CGPoint(x: start.x + s * dx - dy / d * bow, y: start.y + s * dy + dx / d * bow)
        }
        timer?.invalidate()
        paint()
        name(label, screen.backingScaleFactor)
        let stay = holding ? .infinity : label.isEmpty ? 1.5 : 6.0
        if fresh { last = nil; trail = []; jelly = Jelly() }
        pose(at: flight == 0 ? target : start, dt: 0.001, gesture: flight == 0 ? gesture : "arrow", still: still)
        root.removeAllAnimations()
        root.opacity = 1
        if fresh, !still { dissolve(false, 0.3) }
        window.orderFrontRegardless()
        let began = CACurrentMediaTime()
        var before = began, landed = false, leaving = false
        let tick = Timer(timeInterval: 1 / Double(max(60, screen.maximumFramesPerSecond)), repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            let now = CACurrentMediaTime(), t = now - began, dt = min(0.05, max(0.001, now - before))
            before = now
            if t < flight || !landed || !still && t < flight + 1.2 {
                self.pose(at: t >= flight ? target : along(t / flight), dt: dt, gesture: t >= flight ? gesture : "arrow", still: still)
            }
            if !landed, t >= flight { landed = true; if !still { self.land() } }
            if !leaving, t > flight + stay { leaving = true; if !still { self.dissolve(true, 0.42) } }
            if t > flight + stay + 0.4 { timer.invalidate(); self.window.orderOut(nil) }
        }
        // Common modes keep it moving while a menu or a drag is open.
        RunLoop.main.add(tick, forMode: .common)
        timer = tick
        return flight
    }
}
