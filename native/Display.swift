import ApplicationServices
import AppKit
import CoreGraphics
import CoreText
import Foundation
import QuartzCore


// MARK: - Cursor

/// The agent's own pointer: a gradient arrow with a soft light around it and a comet tail. It condenses out of blur, flies a
/// slight arc, sends one pulse of light where it lands, then dissolves. Positions refer to the tip.
final class Beacon {
    private static let side: CGFloat = 300
    private let window = NSPanel(contentRect: NSRect(x: 0, y: 0, width: side, height: side), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let root = CALayer(), glow = CAGradientLayer(), pulse = CAGradientLayer()
    private let tail = CAGradientLayer(), tailMask = CAShapeLayer()
    private let edge = CAShapeLayer(), body = CAGradientLayer(), bodyMask = CAShapeLayer()
    private var timer: Timer?
    private var last: CGPoint?
    private var trail = [(at: CGPoint, time: Double)]()
    var tint = NSColor(srgbRed: 250/255, green: 66/255, blue: 141/255, alpha: 1)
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
        for light in [glow, pulse] {
            light.type = .radial
            light.startPoint = CGPoint(x: 0.5, y: 0.5)
            light.endPoint = CGPoint(x: 1, y: 1)
            light.bounds = CGRect(x: 0, y: 0, width: 110, height: 110)
            light.position = CGPoint(x: Beacon.side / 2 + 5, y: Beacon.side / 2 - 8)
        }
        pulse.position = CGPoint(x: Beacon.side / 2, y: Beacon.side / 2)
        pulse.opacity = 0
        tail.frame = root.bounds
        tail.type = .radial
        tail.startPoint = CGPoint(x: 0.5, y: 0.5)
        tail.endPoint = CGPoint(x: 1, y: 1)
        tail.mask = tailMask
        edge.fillColor = NSColor.white.cgColor
        edge.strokeColor = NSColor.white.cgColor
        edge.lineWidth = 3
        edge.lineJoin = .round
        edge.shadowColor = NSColor.black.cgColor
        edge.shadowOpacity = 0.3
        edge.shadowRadius = 5
        edge.shadowOffset = CGSize(width: 0, height: -3)
        body.frame = root.bounds
        body.mask = bodyMask
        [glow, pulse, tail, edge, body].forEach(root.addSublayer)
        view.layer?.addSublayer(root)
    }
    private func paint() {
        let warm = NSColor(srgbRed: 1, green: 0.72, blue: 0.55, alpha: 1)
        let deep = tint.blended(withFraction: 0.18, of: .black) ?? tint
        func c(_ color: NSColor, _ a: CGFloat) -> CGColor { color.withAlphaComponent(a).cgColor }
        glow.colors = [c(tint, 0.42), c(tint, 0.14), c(tint, 0)]
        glow.locations = [0, 0.32, 0.7]
        pulse.colors = [c(.white, 0.9), c(tint, 0.5), c(tint, 0)]
        pulse.locations = [0, 0.3, 0.7]
        tail.colors = [c(tint, 0.75), c(warm, 0.4), c(warm, 0)]
        tail.locations = [0, 0.4, 0.95]
        body.colors = [warm.cgColor, tint.cgColor, deep.cgColor]
        // The gradient spans the arrow itself, not the whole canvas.
        let m = Beacon.side / 2
        body.startPoint = CGPoint(x: (m - 4) / Beacon.side, y: (m + 2) / Beacon.side)
        body.endPoint = CGPoint(x: (m + 18) / Beacon.side, y: (m - 30) / Beacon.side)
    }
    private func mist(_ out: Bool, _ time: Double) {
        for (key, from, to) in [("transform.scale", 0.84, 1.0), ("opacity", 0.0, 1.0)] {
            let a = CABasicAnimation(keyPath: key)
            a.fromValue = out ? to : from
            a.toValue = out ? from : to
            a.duration = time
            a.timingFunction = CAMediaTimingFunction(controlPoints: 0.22, 1, 0.36, 1)
            root.add(a, forKey: key)
        }
        root.opacity = out ? 0 : 1
    }
    func hide() { timer?.invalidate(); timer = nil; window.orderOut(nil); last = nil; trail = [] }
    private func draw(_ t: Double, from start: CGPoint, to target: CGPoint, hand: String) {
        let dx = target.x - start.x, dy = target.y - start.y, d = max(1, hypot(dx, dy))
        let s = t * t * t * (10 + t * (-15 + 6 * t)), speed = 16 * t * t * (1 - t) * (1 - t)
        // A hand never moves in a ruler line.
        let bow = min(46, d * 0.09) * 4 * s * (1 - s)
        let p = CGPoint(x: start.x + s * dx - dy / d * bow, y: start.y + s * dy + dx / d * bow)
        let now = CACurrentMediaTime(), m = Beacon.side / 2
        trail.append((p, now))
        trail.removeAll { now - $0.time > 0.16 }
        let gesture = t >= 1 ? hand : "arrow"
        let hot = gesture == "arrow" ? CGPoint(x: 11, y: 6) : CGPoint(x: 13, y: 4)
        var tx = CGAffineTransform(translationX: m, y: m)
        tx = tx.rotated(by: -0.26 * speed * dx / d)
        tx = tx.scaledBy(x: 0.92, y: -0.92 * (1 + 0.12 * speed))
        tx = tx.translatedBy(x: -hot.x, y: -hot.y)
        let path = cursorPath(gesture).copy(using: &tx)
        // The tail is one tapered shape through the last few positions.
        let points = trail.map { CGPoint(x: $0.at.x - p.x + m, y: $0.at.y - p.y + m) }
        let comet = CGMutablePath()
        if points.count > 2 {
            var left = [CGPoint](), right = [CGPoint]()
            for i in points.indices {
                let a = points[max(0, i - 1)], b = points[min(points.count - 1, i + 1)], l = max(0.01, hypot(b.x - a.x, b.y - a.y))
                let w = 9 * CGFloat(i) / CGFloat(points.count - 1)
                let n = CGPoint(x: -(b.y - a.y) / l * w, y: (b.x - a.x) / l * w), q = CGPoint(x: points[i].x + 5, y: points[i].y - 10)
                left.append(CGPoint(x: q.x + n.x, y: q.y + n.y))
                right.append(CGPoint(x: q.x - n.x, y: q.y - n.y))
            }
            comet.addLines(between: left + right.reversed())
            comet.closeSubpath()
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        edge.path = path
        bodyMask.path = path
        tailMask.path = comet
        tail.opacity = Swift.Float(min(1, speed * 1.4))
        window.setFrameOrigin(CGPoint(x: p.x - m, y: p.y - m))
        CATransaction.commit()
        last = p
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
        let press = CAKeyframeAnimation(keyPath: "transform.scale")
        press.values = [1, 0.86, 1]
        press.keyTimes = [0, 0.3, 1]
        press.duration = 0.28
        for layer in [edge, body] as [CALayer] { layer.add(press, forKey: "press") }
    }
    func show(_ rect: CGRect, gesture: String) {
        guard let main = NSScreen.screens.first else { return }
        let target = CGPoint(x: rect.midX, y: main.frame.maxY - rect.midY)
        guard let screen = NSScreen.screens.first(where: { $0.frame.contains(target) }) else { return }
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion || travel == 0
        let fresh = !window.isVisible || last == nil
        // A new cursor flies in from just below and beside, so you see where it came from.
        let start = fresh ? CGPoint(x: target.x + 90, y: target.y - 70) : last!
        let d = hypot(target.x - start.x, target.y - start.y)
        let flight = still || d < 6 ? 0 : min(0.34, 0.12 + 0.007 * sqrt(d)) * max(0.1, travel)
        timer?.invalidate()
        paint()
        trail = []
        edge.frame = root.bounds
        draw(flight == 0 ? 1 : 0, from: start, to: target, hand: gesture)
        if fresh { still ? (root.opacity = 1) : mist(false, 0.3) } else { root.removeAllAnimations(); root.filters = nil; root.opacity = 1 }
        window.orderFrontRegardless()
        let began = CACurrentMediaTime()
        var landed = false, leaving = false
        timer = Timer.scheduledTimer(withTimeInterval: 1 / Double(max(60, screen.maximumFramesPerSecond)), repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            let t = CACurrentMediaTime() - began
            if !landed {
                self.draw(flight == 0 ? 1 : min(1, t / flight), from: start, to: target, hand: gesture)
                if t >= flight { landed = true; if !still { self.land() } }
            }
            if !leaving, t > flight + 0.5 { self.root.filters = nil }
            if !leaving, t > flight + 1.5 { leaving = true; if !still { self.mist(true, 0.42) } }
            if t > flight + 1.9 { timer.invalidate(); self.window.orderOut(nil); self.root.filters = nil }
        }
    }
}

// MARK: - Look

/// Instrument Sans at 450 and 400. Those are the only two weights in Flash.
enum Type {
    private static let source: CTFontDescriptor? = {
        guard let url = Bundle.main.url(forResource: "InstrumentSans", withExtension: "woff2")
            ?? ProcessInfo.processInfo.environment["FLASH_FONT"].map({ URL(fileURLWithPath: $0) }),
              let found = CTFontManagerCreateFontDescriptorsFromURL(url as CFURL) as? [CTFontDescriptor] else { return nil }
        return found.first
    }()
    static func ns(_ size: CGFloat, strong: Bool = false) -> NSFont {
        guard let source else { return .systemFont(ofSize: size, weight: .regular) }
        let weight = [kCTFontVariationAttribute: [0x77676874: strong ? 450 : 400]] as CFDictionary
        return CTFontCreateWithFontDescriptor(CTFontDescriptorCreateCopyWithAttributes(source, weight), size, nil) as NSFont
    }
}
/// A rounded body whose surface can ripple, like liquid held together by its own tension.
struct Liquid {
    var radius: CGFloat
    var energy: CGFloat = 0
    var phase: Double = 0
    func path(in box: CGRect) -> CGPath {
        let r = min(radius, box.width / 2, box.height / 2)
        guard energy > 0.02 else { return CGPath(roundedRect: box, cornerWidth: r, cornerHeight: r, transform: nil) }
        // Walk the outline and push each point along its normal. Waves are counted along the length, so a wide body keeps its scale.
        let w = box.width - 2 * r, h = box.height - 2 * r, arc = CGFloat.pi * r / 2, total = 2 * (w + h) + 4 * arc
        let count = max(40, Int(total / 9)), waves = max(2, Double(total / 120).rounded())
        let sides: [(length: CGFloat, start: CGPoint, along: CGPoint, angle: CGFloat)] = [
            (w, CGPoint(x: box.minX + r, y: box.minY), CGPoint(x: 1, y: 0), -.pi / 2),
            (h, CGPoint(x: box.maxX, y: box.minY + r), CGPoint(x: 0, y: 1), 0),
            (w, CGPoint(x: box.maxX - r, y: box.maxY), CGPoint(x: -1, y: 0), .pi / 2),
            (h, CGPoint(x: box.minX, y: box.maxY - r), CGPoint(x: 0, y: -1), .pi)]
        var points = [CGPoint]()
        for i in 0..<count {
            let u = Double(i) / Double(count), t = u * 2 * .pi
            var d = CGFloat(u) * total, p = CGPoint.zero, n = CGPoint.zero
            for side in sides {
                let v = side.along
                if d <= side.length {
                    p = CGPoint(x: side.start.x + v.x * d, y: side.start.y + v.y * d)
                    n = CGPoint(x: v.y, y: -v.x)
                    break
                }
                d -= side.length
                if d <= arc {
                    let a = side.angle + d / max(r, 0.01)
                    n = CGPoint(x: cos(a), y: sin(a))
                    p = CGPoint(x: side.start.x + v.x * side.length - v.y * r + n.x * r, y: side.start.y + v.y * side.length + v.x * r + n.y * r)
                    break
                }
                d -= arc
            }
            let ripple = 0.55 * sin(t * waves + phase * 2.3) + 0.3 * sin(t * (waves + 1) - phase * 3.1) + 0.25 * sin(t * 2 + phase * 1.4)
            points.append(CGPoint(x: p.x + n.x * energy * CGFloat(ripple), y: p.y + n.y * energy * CGFloat(ripple)))
        }
        func mid(_ a: CGPoint, _ b: CGPoint) -> CGPoint { CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2) }
        let path = CGMutablePath()
        path.move(to: mid(points[count - 1], points[0]))
        for i in 0..<count { path.addQuadCurve(to: mid(points[i], points[(i + 1) % count]), control: points[i]) }
        path.closeSubpath()
        return path
    }
}
final class Fluid {
    struct Goal: Equatable { var name: String; var rect: CGRect; var radius: CGFloat; var energy: CGFloat; var fill: CGFloat?; var glow: Double; var feeding: Bool }
    struct Mass {
        var goal: Goal
        var at: [CGFloat], speed: [CGFloat] = [0, 0, 0, 0]
        var fill: CGFloat, glow = 0.0, neck: CGFloat = 0, energy: CGFloat = 0, age = 0.0, leaving = false
        var rect: CGRect { CGRect(x: at[0] - max(2, at[2]) / 2, y: at[1] - max(2, at[3]) / 2, width: max(2, at[2]), height: max(2, at[3])) }
    }
    var masses = [Mass]()
    private var clock = 0.0
    private(set) var calm = false
    private static func pack(_ r: CGRect) -> [CGFloat] { [r.midX, r.midY, r.width, r.height] }
    func step(_ goals: [Goal], _ now: Double, still: Bool) {
        let dt = CGFloat(min(1.0 / 30, max(0, now - clock)))
        clock = now
        for goal in goals {
            if let i = masses.firstIndex(where: { $0.goal.name == goal.name }) { masses[i].goal = goal; masses[i].leaving = false; continue }
            var seed = goal.rect
            if !still, let source = masses.first(where: { $0.goal.name == "pill" }) {
                seed = CGRect(x: source.rect.midX - 22, y: source.rect.midY - 14, width: 44, height: 28)
            }
            masses.append(Mass(goal: goal, at: Fluid.pack(seed), fill: goal.fill ?? 0, glow: goal.glow, neck: goal.feeding ? 1 : 0))
        }
        let names = Set(goals.map(\.name))
        for i in masses.indices where !names.contains(masses[i].goal.name) { masses[i].leaving = true }
        if still { masses.removeAll(where: \.leaving) }
        var moving: CGFloat = 0
        for i in masses.indices {
            let goal = masses[i].goal
            let aim = masses[i].leaving ? Fluid.pack(CGRect(x: goal.rect.midX, y: goal.rect.midY, width: 0, height: 0)) : Fluid.pack(goal.rect)
            if still { masses[i].at = aim; masses[i].fill = goal.fill ?? 0; masses[i].glow = goal.glow; masses[i].neck = goal.feeding ? 1 : 0; continue }
            for k in 0..<4 {
                // Width and height follow a little softer than position, which is what gives it body.
                let stiff: CGFloat = masses[i].leaving ? 320 : k < 2 ? 230 : 190, damp: CGFloat = masses[i].leaving ? 34 : k < 2 ? 24 : 18.5
                for _ in 0..<2 {
                    masses[i].speed[k] += ((aim[k] - masses[i].at[k]) * stiff - masses[i].speed[k] * damp) * dt / 2
                    masses[i].at[k] += masses[i].speed[k] * dt / 2
                }
            }
            let rush = masses[i].speed.map(abs).max() ?? 0
            moving = max(moving, rush, abs(aim[2] - masses[i].at[2]))
            let ease = 1 - exp(-dt * 7)
            masses[i].age += Double(dt)
            masses[i].energy += (goal.energy + min(5, rush / 130) - masses[i].energy) * ease
            masses[i].fill += ((goal.fill ?? 0) - masses[i].fill) * ease * 0.6
            masses[i].glow += (goal.glow - masses[i].glow) * Double(ease)
            masses[i].neck += ((goal.feeding && !masses[i].leaving ? 1 : 0) - masses[i].neck) * ease
            moving = max(moving, masses[i].fill, CGFloat(masses[i].glow) * 10, masses[i].energy * 10, goal.energy * 10)
        }
        masses.removeAll { $0.leaving && ($0.rect.width < 8 || $0.age > 60 && $0.rect.width < 20) }
        calm = moving < 0.6
    }
    /// The whole outline as one shape, necks included, so light and shadow run through it without a seam.
    func outline(_ phase: Double) -> CGPath {
        var whole: CGPath?
        for mass in masses {
            let one = Liquid(radius: mass.goal.radius, energy: mass.energy, phase: phase + Double(mass.goal.radius)).path(in: mass.rect)
            whole = whole?.union(one) ?? one
        }
        guard let pill = masses.first(where: { $0.goal.name == "pill" })?.rect else { return whole ?? CGMutablePath() }
        for mass in masses where mass.neck > 0.04 && mass.goal.name != "pill" {
            let (upper, lower) = mass.rect.midY > pill.midY ? (pill, mass.rect) : (mass.rect, pill)
            let gap = lower.minY - upper.maxY
            guard gap > -20, gap < 26 else { continue }
            let y0 = upper.maxY - 9, y1 = lower.minY + 9, x = pill.midX, wide: CGFloat = 25, waist = 17 * mass.neck + 1.2 * CGFloat(sin(phase * 4))
            let neck = CGMutablePath()
            neck.move(to: CGPoint(x: x - wide, y: y0))
            neck.addCurve(to: CGPoint(x: x - wide, y: y1), control1: CGPoint(x: x - waist + 4, y: y0 + 8), control2: CGPoint(x: x - waist + 4, y: y1 - 8))
            neck.addLine(to: CGPoint(x: x + wide, y: y1))
            neck.addCurve(to: CGPoint(x: x + wide, y: y0), control1: CGPoint(x: x + waist - 4, y: y1 - 8), control2: CGPoint(x: x + waist - 4, y: y0 + 8))
            neck.closeSubpath()
            whole = whole?.union(neck) ?? neck
        }
        return whole ?? CGMutablePath()
    }
}
struct Word: Identifiable, Equatable {
    let id: Int
    let text: String
    let born: Double
}
/// Keeps the words on screen and touches only the ones that changed.
struct Line: Equatable {
    private(set) var words = [Word]()
    private var next = 0
    private var due = 0.0
    var text: String { words.map(\.text).joined(separator: " ") }
    mutating func set(_ value: String, keep: Int = .max) {
        let wanted = value.split(whereSeparator: \.isWhitespace).suffix(keep).map(String.init)
        var same = 0
        while same < words.count, same < wanted.count, words[same].text == wanted[same] { same += 1 }
        // When the front scrolled off, line the tails up instead of redrawing everything.
        if same == 0, keep != .max, let first = wanted.first, let at = words.firstIndex(where: { $0.text == first }),
           words[at...].map(\.text).elementsEqual(wanted.prefix(words.count - at)) {
            words.removeFirst(at)
            same = words.count
        }
        words.removeLast(words.count - same)
        let now = CACurrentMediaTime()
        for word in wanted[same...] {
            due = min(max(now, due + 0.045), now + 0.7)
            words.append(Word(id: next, text: word, born: due))
            next += 1
        }
    }
}
// MARK: - State

struct Card: Identifiable, Equatable {
    enum State { case working, done, waiting, failed, stopped }
    let id: Int
    var title: String
    var state = State.working
    var status = "Working"
    var reply = ""
    var line = Line()
    var result = ""
    var grant: Int?
    var preview = ""
    var ended = 0.0
    var brief = false
}
private let kinds = ["launch": "Open an app", "web": "Open a site", "key": "Press a key", "terminal": "Draft in the terminal",
    "numbers": "Show numbers", "clear_numbers": "Hide numbers", "press": "Press a control", "point": "Point to a control",
    "focus": "Choose a field", "youtube": "Search YouTube", "github": "Search GitHub", "gmail": "Search Gmail", "google": "Search Google"]

final class FloatModel {
    var live = Line()
    var cards = [Card]()
    var mic = false
    var paused = false
    var dictating = false
    var note = ""
    var level: CGFloat?
    var motion = true { didSet { changed?() } }
    var below = true { didSet { changed?() } }
    var setup = [String: String]()
    var over = false
    var accent = NSColor(srgbRed: 250/255, green: 66/255, blue: 141/255, alpha: 1)
    var hovered: Int?
    var regions = [String: CGRect]()
    private var said: (text: String, at: Double)?
    private var loose = -1
    private var clearLive: Timer?
    private var sweep: Timer?
    static let shown = 6

    private var now: Double { CACurrentMediaTime() }
    var still: Bool { !motion || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    var changed: (() -> Void)?
    private func move(_ change: () -> Void) { change(); changed?() }

    var progress: CGFloat = 0.12
    var loading: String? { ["listen", "speak"].compactMap { setup[$0] }.first }
    func reach(_ on: Bool) { if over != on { move { over = on } } }
    var label: String {
        return !mic ? "Microphone off" : paused ? "Paused" : dictating ? "Dictating" : "Listening"
    }
    var running: Int { cards.filter { $0.state == .working || $0.state == .waiting }.count }
    /// Running and waiting cards always keep their place. Finished ones give way first.
    var visible: [Card] {
        var room = FloatModel.shown - cards.filter { $0.state == .working || $0.state == .waiting }.count
        var out = [Card]()
        for card in cards {
            if card.state == .working || card.state == .waiting { out.append(card) }
            else if room > 0 { out.append(card); room -= 1 }
        }
        return Array(out.sorted { ($0.state == .waiting ? 0 : 1) < ($1.state == .waiting ? 0 : 1) })
    }
    private func edit(_ id: Int, _ change: (inout Card) -> Void) {
        if !cards.contains(where: { $0.id == id }) { cards.insert(Card(id: id, title: "Request"), at: 0) }
        guard let i = cards.firstIndex(where: { $0.id == id }) else { return }
        move { change(&cards[i]) }
        tidy()
    }
    func dismiss(_ id: Int) { move { cards.removeAll { $0.id == id } } }
    private func tidy() {
        guard sweep == nil else { return }
        sweep = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] timer in
            guard let self else { return timer.invalidate() }
            let old = self.cards.filter {
                ($0.state == .done || $0.state == .stopped) && $0.id != self.hovered && self.now - $0.ended > ($0.brief ? 3 : 12)
            }.map(\.id)
            if !old.isEmpty { self.move { self.cards.removeAll { old.contains($0.id) } } }
            if !self.cards.contains(where: { $0.state == .done || $0.state == .stopped }) { timer.invalidate(); self.sweep = nil }
        }
    }
    private func spoken() -> String? {
        defer { said = nil }
        guard let said, now - said.at < 1.5 else { return nil }
        return said.text
    }
    func say(_ message: String) {
        let text = message.replacingOccurrences(of: "\n", with: " ").trimmingCharacters(in: .whitespaces)
        guard !text.isEmpty else { return move { note = "" } }
        move { note = text }
        DispatchQueue.main.asyncAfter(deadline: .now() + 4) { [weak self] in
            if let self, self.note == text { self.move { self.note = "" } }
        }
    }
    /// A short message with no task behind it gets its own card, like any other answer.
    private func tell(_ message: String, failed: Bool = false) {
        guard !message.isEmpty else { return }
        loose -= 1
        var card = Card(id: loose, title: spoken() ?? "", state: failed ? .failed : .done, status: failed ? "Failed" : "Done")
        card.line.set(message)
        card.reply = message
        card.ended = now
        if let same = cards.first(where: { $0.reply == message && $0.title == card.title }) { cards.removeAll { $0.id == same.id } }
        move { cards.insert(card, at: 0) }
        tidy()
    }
    func event(_ e: Object) {
        defer { changed?() }
        let id = e["id"] as? Int ?? 0, value = e["value"], text = value as? String ?? "", data = value as? Object ?? [:]
        switch e["kind"] as? String ?? "" {
        case "partial", "transcript":
            let final = e["kind"] as? String == "transcript"
            clearLive?.invalidate()
            move { live.set(text, keep: 24) }
            if final { said = (text, now) }
            guard !text.isEmpty else { return }
            // Words linger long enough to read, then lift away as the card takes over.
            clearLive = Timer.scheduledTimer(withTimeInterval: final ? 0.9 : 4, repeats: false) { [weak self] _ in
                self?.move { self?.live.set("") }
            }
        case "begin":
            let goal = data["goal"] as? String ?? ""
            var card = Card(id: id, title: spoken() ?? kinds[goal] ?? (goal.isEmpty ? "Request" : goal))
            if let n = data["agent"] as? Int, let all = data["count"] as? Int, all > 1 { card.title += " · \(n) of \(all)" }
            card.brief = goal == "key" || goal == "Dictation"
            move { cards.removeAll { $0.id == id }; cards.insert(card, at: 0) }
        case "status": edit(id) { if $0.state != .waiting { $0.status = text } }
        case "delta":
            guard let i = cards.firstIndex(where: { $0.id == id }) else { return }
            cards[i].reply += text
            if cards[i].reply.count > 6000 { cards[i].reply = String(cards[i].reply.suffix(4000)) }
            let reply = cards[i].reply
            move { cards[i].line.set(reply, keep: 320) }
        case "receipt": edit(id) { $0.result = text }
        case "end":
            edit(id) {
                let stopped = text == "Stopped"
                $0.state = stopped ? .stopped : .done
                $0.status = stopped ? "Stopped" : "Done"
                $0.ended = now
                $0.grant = nil
                let routine = ["Answered", "Inserted", "Key sent", "Stopped", "Finished planning"].contains(text)
                if !routine, !$0.reply.contains(text) { $0.result = text }
                if !stopped, $0.reply.isEmpty, $0.result.isEmpty { $0.result = text == "Answered" ? "Done" : text }
            }
        case "error":
            if id == 0 { tell(text, failed: true) } else {
                edit(id) { $0.state = .failed; $0.status = "Failed"; $0.result = text; $0.ended = now; $0.grant = nil }
            }
        case "review":
            edit(id) { $0.state = .waiting; $0.status = "Needs you"; $0.grant = data["grant"] as? Int; $0.preview = data["preview"] as? String ?? "" }
        case "dismiss":
            let grant = value as? Int
            move {
                for i in cards.indices where cards[i].grant == grant {
                    cards[i].grant = nil
                    if cards[i].state == .waiting { cards[i].state = .working; cards[i].status = "Working" }
                }
            }
        case "notice", "audio": tell(text)
        case "mic": move { mic = value as? Bool ?? false; if !mic { level = nil } }
        case "paused": move { paused = value as? Bool ?? false }
        case "dictating": move { dictating = value as? Bool ?? false }
        case "level": if mic, let v = value as? Double { level = CGFloat(min(1, max(0, v))) }
        case "listen", "speak":
            let kind = e["kind"] as? String ?? "", name = kind == "listen" ? "Hearing" : "Voice"
            if let failure = data["error"] as? String { setup[kind] = nil; return tell("\(name) isn’t working. \(failure)", failed: true) }
            var line: String? = "Getting ready"
            if data["ready"] as? Bool == true { line = nil }
            else if data["downloading"] as? Bool == true, let done = data["done"] as? Double, let total = data["total"] as? Double, total > 0 {
                line = "\(Int(done * 100 / total))%"
                move { progress = CGFloat(0.12 + 0.8 * done / total) }
            }
            if setup[kind] != line { move { setup[kind] = line } }
        default: break
        }
    }
}

private final class Pane: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }
    override func constrainFrameRect(_ frame: NSRect, to screen: NSScreen?) -> NSRect { frame }
}
final class Capsule: NSObject {
    let panel: NSPanel
    let model = FloatModel()
    private var watchers = [Any]()
    private var watch: Timer?
    private var grab: (mouse: NSPoint, frame: NSPoint)?
    private static let size = NSSize(width: 384 + FloatView.pad * 2, height: 860)
    var motion = true { didSet { model.motion = motion } }
    var tint = NSColor.systemPink { didSet { model.accent = tint } }

    override init() {
        panel = Pane(contentRect: NSRect(origin: .zero, size: Capsule.size), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        super.init()
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        panel.hidesOnDeactivate = false
        panel.level = .floating
        panel.ignoresMouseEvents = true
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        panel.contentView = FloatView(model: model)
        // Only the glass takes clicks. Everything between the cards belongs to the app behind.
        let moved: NSEvent.EventTypeMask = [.mouseMoved, .leftMouseDragged]
        if let w = NSEvent.addGlobalMonitorForEvents(matching: moved, handler: { [weak self] _ in self?.aim() }) { watchers.append(w) }
        if let w = NSEvent.addLocalMonitorForEvents(matching: [.mouseMoved, .leftMouseDown, .leftMouseDragged, .leftMouseUp], handler: { [weak self] in self?.local($0) ?? $0 }) { watchers.append(w) }
        NotificationCenter.default.addObserver(self, selector: #selector(settle), name: NSApplication.didChangeScreenParametersNotification, object: nil)
    }
    private func zone(_ name: String) -> NSRect? {
        model.regions[name].map { NSRect(x: panel.frame.minX + $0.minX, y: panel.frame.maxY - $0.maxY, width: $0.width, height: $0.height) }
    }
    private func aim() {
        guard grab == nil else { return }
        let at = NSEvent.mouseLocation
        let on = model.regions.contains { key, rect in
            let p = CGPoint(x:at.x - panel.frame.minX, y:panel.frame.maxY - at.y)
            guard rect.contains(p) else {return false}
            let r = min(key == "pill" ? 34 : 32, min(rect.width,rect.height)/2)
            return CGPath(roundedRect:rect,cornerWidth:r,cornerHeight:r,transform:nil).contains(p)
        }
        if panel.ignoresMouseEvents == on { panel.ignoresMouseEvents = !on }
        // A window that is never key gets no reliable move events, so check until the pointer leaves the glass.
        if on, watch == nil {
            watch = Timer.scheduledTimer(withTimeInterval: 0.08, repeats: true) { [weak self] _ in self?.aim() }
        } else if !on { watch?.invalidate(); watch = nil }
        model.reach(zone("pill")?.contains(at) == true)
        model.hovered = model.visible.first { zone("card\($0.id)")?.contains(at) == true }?.id
    }
    private func local(_ event: NSEvent) -> NSEvent? {
        let at = NSEvent.mouseLocation
        switch event.type {
        case .leftMouseDown where event.window == panel && zone("pill")?.contains(at) == true:
            grab = (at, panel.frame.origin)
        case .leftMouseDragged:
            if let grab {
                let dx = at.x - grab.mouse.x, dy = at.y - grab.mouse.y
                if hypot(dx, dy) > 3 { panel.setFrameOrigin(NSPoint(x: grab.frame.x + dx, y: grab.frame.y + dy)); return nil }
            }
        case .leftMouseUp:
            if let start = grab {
                grab = nil
                if hypot(at.x - start.mouse.x, at.y - start.mouse.y) > 3 {
                    settle()
                    // Release outside every button, so a drag never presses one.
                    return NSEvent.mouseEvent(with: .leftMouseUp, location: NSPoint(x: -999, y: -999), modifierFlags: [], timestamp: event.timestamp,
                                              windowNumber: event.windowNumber, context: nil, eventNumber: event.eventNumber, clickCount: 1, pressure: 0)
                }
            }
        default: aim()
        }
        return event
    }
    /// Keeps the pill on screen and opens the cards toward the side that has room.
    @objc private func settle() {
        let pill = zone("pill") ?? NSRect(x: panel.frame.midX - 80, y: panel.frame.maxY - FloatView.pad - 68, width: 160, height: 68)
        guard let area = (NSScreen.screens.first { $0.frame.contains(NSPoint(x: pill.midX, y: pill.midY)) } ?? NSScreen.main)?.visibleFrame else { return }
        let y = min(max(pill.midY, area.minY + 32), area.maxY - 32)
        let below = y > area.midY
        let x = min(max(pill.midX, area.minX + Capsule.size.width / 2 - 20), area.maxX - Capsule.size.width / 2 + 20)
        if model.below != below { model.below = below }
        panel.setFrameOrigin(NSPoint(x: x - Capsule.size.width / 2, y: below ? y + 34 + FloatView.pad - Capsule.size.height : y - 34 - FloatView.pad))
    }
    private func present() {
        guard !panel.isVisible, let area = NSScreen.main?.visibleFrame else { return }
        panel.setFrameOrigin(NSPoint(x: area.midX - Capsule.size.width / 2, y: area.maxY - 8 + FloatView.pad - Capsule.size.height))
        panel.orderFrontRegardless()
    }
    func show(_ message: String) { present(); model.say(message) }
    func event(_ e: Object) { present(); model.event(e) }
}

// MARK: - Guide beside System Settings

enum Control {
    /// From 27.3 macOS refuses a dragged app, so the guide changes with it.
    static var drag: Bool {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return (v.majorVersion, v.minorVersion) < (27, 3)
    }
}
/// The pasteboard carries the installed app itself. Trust still comes only from macOS.
final class Tile: NSView, NSDraggingSource {
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func resetCursorRects() { addCursorRect(bounds, cursor: .openHand) }
    override func mouseDown(with event: NSEvent) {
        let item = NSDraggingItem(pasteboardWriter: Bundle.main.bundleURL as NSURL)
        let side = NSRect(x: 16, y: bounds.midY - 24, width: 48, height: 48)
        item.setDraggingFrame(side, contents: NSWorkspace.shared.icon(forFile: Bundle.main.bundlePath))
        beginDraggingSession(with: [item], event: event, source: self)
    }
    func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { .copy }
}
final class AccessHelper: NSObject {
    private let state = GuideView()
    private let window: NSPanel = Pane(contentRect: NSRect(x: 0, y: 0, width: 316 + FloatView.pad * 2, height: 360), styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private var poll: Timer?
    override init() {
        super.init()
        window.level = .floating
        window.isOpaque = false
        window.backgroundColor = .clear
        window.hasShadow = false
        window.hidesOnDeactivate = false
        window.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        window.contentView = state
        state.close = { [weak self] in self?.hide() }
    }
    private func hide() { poll?.invalidate(); poll = nil; window.orderOut(nil) }
    /// Frame of the System Settings window. Needs no permission.
    private func settings() -> NSRect? {
        guard let pid = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences").first?.processIdentifier,
              let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]],
              let info = list.first(where: { $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0 }),
              let dict = info[kCGWindowBounds as String] as? NSDictionary, let box = CGRect(dictionaryRepresentation: dict),
              let main = NSScreen.screens.first else { return nil }
        return NSRect(x: box.minX, y: main.frame.maxY - box.maxY, width: box.width, height: box.height)
    }
    /// Stands beside Settings, never on top of it.
    private func follow() {
        guard let area = NSScreen.main?.visibleFrame else { return }
        guard let box = settings() else { return window.setFrameOrigin(NSPoint(x: area.minX, y: area.midY - window.frame.height / 2)) }
        let left = box.minX - window.frame.width + 18, fits = left >= area.minX - FloatView.pad
        if state.right != fits { state.right = fits }
        window.setFrameOrigin(NSPoint(x: fits ? left : min(box.maxX - 18, area.maxX - window.frame.width + FloatView.pad), y: box.midY - window.frame.height / 2))
    }
    func show() {
        if AXIsProcessTrusted() { return }
        state.done = false
        follow()
        window.orderFrontRegardless()
        poll?.invalidate()
        var tick = 0
        poll = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] timer in
            guard let self, self.window.isVisible else { return timer.invalidate() }
            self.follow()
            tick += 1
            if tick % 8 == 0, AXIsProcessTrusted() {
                timer.invalidate()
                self.state.done = true
                DispatchQueue.main.asyncAfter(deadline: .now() + 2.2) { self.hide() }
            }
        }
    }
}

// MARK: - Numbers

/// Placed from live accessibility bounds. Badges never take the pointer.
final class NumberHints {
    private var panels = [NSPanel]()
    private var timeout: Timer?
    func clear() {
        timeout?.invalidate()
        panels.forEach { $0.orderOut(nil) }
        panels.removeAll()
    }
    func show(_ items: [(Int, CGRect)], accent: NSColor) {
        clear()
        guard let primary = NSScreen.screens.first else { return }
        var taken = [CGRect]()
        for (key, rect) in items {
            let at = CGPoint(x: rect.minX, y: primary.frame.maxY - rect.minY)
            guard let display = NSScreen.screens.first(where: { $0.frame.contains(at) }) else { continue }
            let area = display.visibleFrame
            var frame = CGRect(x: min(area.maxX - 30, max(area.minX, at.x - 6)), y: min(area.maxY - 22, max(area.minY, at.y - 16)), width: 29, height: 21)
            for _ in 0..<3 where taken.contains(where: { $0.intersects(frame) }) { frame.origin.y -= 22 }
            if !area.contains(frame) || taken.contains(where: { $0.intersects(frame) }) { continue }
            taken.append(frame)
            let badge = Pane(contentRect: frame, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
            badge.level = .floating
            badge.ignoresMouseEvents = true
            badge.hidesOnDeactivate = false
            badge.isOpaque = false
            badge.backgroundColor = .clear
            badge.hasShadow = false
            badge.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
            let number = NSTextField(labelWithString: String(key))
            number.alignment = .center
            number.font = Type.ns(13, strong: true)
            number.textColor = .white
            number.wantsLayer = true
            number.layer?.cornerRadius = 10
            number.layer?.backgroundColor = (accent.blended(withFraction: 0.52, of: .black) ?? .black).cgColor
            badge.contentView = number
            badge.orderFrontRegardless()
            panels.append(badge)
        }
        timeout = Timer.scheduledTimer(withTimeInterval: 25, repeats: false) { [weak self] _ in self?.clear() }
    }
}
