import ApplicationServices
import AppKit
import CoreGraphics
import CoreText
import Foundation
import QuartzCore


// MARK: - Look

/// Instrument Sans at 450 and 400. Those are the only two weights in Flash.
enum Type {
    private static let source: CTFontDescriptor? = {
        guard let url = Bundle.main.url(forResource: "InstrumentSans", withExtension: "woff2")
            ?? ProcessInfo.processInfo.environment["FLASH_FONT"].map({ URL(fileURLWithPath: $0) }),
              let found = CTFontManagerCreateFontDescriptorsFromURL(url as CFURL) as? [CTFontDescriptor] else { return nil }
        return found.first
    }()
    private static var made = [CGFloat: NSFont]()
    /// Building a variable font costs far more than drawing with it. Main thread only.
    static func ns(_ size: CGFloat, strong: Bool = false) -> NSFont {
        let key = strong ? size : -size
        if let font = made[key] { return font }
        let font = make(size, strong)
        made[key] = font
        return font
    }
    private static func make(_ size: CGFloat, _ strong: Bool) -> NSFont {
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
}

final class FloatModel {
    var live = Line()
    var cards = [Card]()
    var mic = false
    var paused = false
    var dictating = false
    var note = ""
    /// Finished caption lines; the line still being heard is added when shown.
    private var heardSoFar = ""
    var level: CGFloat?
    var motion = true { didSet { changed?() } }
    var below = true { didSet { changed?() } }
    var setup = [String: String]()
    var over = false
    var accent = NSColor(srgbRed: 0, green: 166/255, blue: 244/255, alpha: 1)
    var hovered: Int?
    var regions = [String: CGRect]()
    private var said: (text: String, at: Double)?
    private var loose = -1
    private var clearLive: Timer?
    private var sweep: Timer?
    static let shown = 3
    var showTaskDeck = false

    private var now: Double { CACurrentMediaTime() }
    var still: Bool { !motion || NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }
    var changed: (() -> Void)?
    private func move(_ change: () -> Void) { change(); changed?() }

    var progress: CGFloat = 0.12
    var loading: String? { ["listen", "speak"].compactMap { setup[$0] }.first }
    func reach(_ on: Bool) { if over != on { move { over = on } } }
    var label: String {
        return !mic ? "Not listening" : paused ? "Paused" : dictating ? "Dictating" : "Listening"
    }
    /// What the pill says while Flash works.
    var doing: String {
        if cards.contains(where: { $0.state == .waiting }) { return "Needs you" }
        if !showTaskDeck && running > 1 { return "Working" }
        return cards.first { $0.state == .working }?.status ?? ""
    }
    var running: Int { cards.filter { $0.state == .working || $0.state == .waiting }.count }
    /// Work in progress always keeps its place. Finished cards give way first.
    var visible: [Card] {
        if !showTaskDeck {
            if let pending = cards.first(where: { $0.state == .waiting }) { return [pending] }
            return Array(cards.filter { $0.id < 0 }.prefix(1))
        }
        var room = FloatModel.shown - running
        return cards.filter { card in
            if card.state == .working || card.state == .waiting { return true }
            room -= 1
            return room >= 0
        }.sorted { ($0.state == .waiting ? 0 : 1) < ($1.state == .waiting ? 0 : 1) }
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
                ($0.state == .done || $0.state == .stopped) && $0.id != self.hovered && self.now - $0.ended > ($0.reply.isEmpty && $0.result.isEmpty ? 2 : 12)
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
            let text = e["request"] as? String ?? text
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
            said = nil
            var card = Card(id: id, title: data["goal"] as? String ?? "")
            if let n = data["agent"] as? Int, let all = data["count"] as? Int, all > 1 { card.title += " · \(n) of \(all)" }
            // A new request replaces what is finished. Only work still going on stays beside it.
            move { cards.removeAll { $0.id == id || !($0.state == .working || $0.state == .waiting) }; cards.insert(card, at: 0) }
        case "title": edit(id) { $0.title = text }
        case "drop": move { cards.removeAll { $0.id == id } }
        case "waiting": edit(id) { $0.status = text }
        case "status": edit(id) { if $0.state != .waiting { $0.status = text } }
        case "delta":
            guard let i = cards.firstIndex(where: { $0.id == id }) else { return }
            cards[i].reply += text
            if cards[i].reply.count > 6000 { cards[i].reply = String(cards[i].reply.suffix(4000)) }
            let reply = cards[i].reply
            move { cards[i].line.set(reply, keep: 320) }
        case "end":
            edit(id) {
                $0.state = text == "Stopped" ? .stopped : ["Not finished", "Needs approval", "Issues found"].contains(text) ? .failed : .done
                $0.status = text
                $0.ended = now
                $0.grant = nil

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
        case "missed": tell(text, failed: true)
        case "caption":
            // Live captions of what the Mac plays: one card whose words keep rolling.
            let captions = Int.min, line = data["text"] as? String ?? ""
            if line.isEmpty { heardSoFar = ""; return move { cards.removeAll { $0.id == captions } } }
            let shown = String((heardSoFar + " " + line).suffix(1200)).trimmingCharacters(in: .whitespaces)
            if data["final"] as? Bool == true { heardSoFar = shown }
            move {
                if !cards.contains(where: { $0.id == captions }) { cards.insert(Card(id: captions, title: "What’s playing", status: "Captions"), at: 0) }
                if let i = cards.firstIndex(where: { $0.id == captions }) {
                    cards[i].reply = shown
                    cards[i].line.set(String(shown.suffix(220)))
                }
            }
        case "mic": move { mic = value as? Bool ?? false; if !mic { level = nil } }
        case "paused": move { paused = value as? Bool ?? false }
        case "dictating": move { dictating = value as? Bool ?? false }
        case "level": if mic, let v = value as? Double { level = CGFloat(min(1, max(0, v))) }
        case "listen", "speak":
            let kind = e["kind"] as? String ?? "", name = kind == "listen" ? "Hearing" : "Voice"
            if let failure = data["error"] as? String { setup[kind] = nil; return tell("\(name) isn’t working. \(failure)", failed: true) }
            // Only a real download is worth showing. Loading finishes on its own.
            var line: String?
            if data["downloading"] as? Bool == true, let done = data["done"] as? Double, let total = data["total"] as? Double, total > 0 {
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
    var tint = NSColor(srgbRed: 0, green: 166/255, blue: 244/255, alpha: 1) { didSet { model.accent = tint } }
    /// While Flash moves the mouse, its own glass lets every click through.
    var acting = false { didSet { if acting { panel.ignoresMouseEvents = true } else { aim() } } }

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
        let face = FloatView(model: model), glass = GlassView(frame: face.frame), stage = NSView(frame: face.frame)
        face.glass = glass
        stage.addSubview(glass)
        stage.addSubview(face)
        panel.contentView = stage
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
        guard grab == nil, !acting else { return }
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
        panel.setFrameOrigin(NSPoint(x: area.maxX - Capsule.size.width + 12, y: area.maxY - 8 + FloatView.pad - Capsule.size.height))
        panel.orderFrontRegardless()
    }
    func show(_ message: String) { present(); model.say(message) }
    func event(_ e: Object) { present(); model.event(e) }
}

// MARK: - Setup beside System Settings

/// What setup needs from AppKit: where the settings window is, the app itself to drag into a
/// privacy list, and a home in Applications. Trust still comes only from macOS.
enum Setup {
    /// From 27.3 macOS refuses a dragged app, so setup shows the + button instead.
    static var drag: Bool {
        let v = ProcessInfo.processInfo.operatingSystemVersion
        return (v.majorVersion, v.minorVersion) < (27, 3)
    }
    /// A download run in place, or from its disk image, runs from a hidden read-only copy that
    /// macOS may forget approvals for. Everywhere else is a fine home, including a build folder.
    static var placed: Bool {
        let path = Bundle.main.bundleURL.resolvingSymlinksInPath().path
        let downloads = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Downloads").path + "/"
        return !(path.contains("/AppTranslocation/") || path.hasPrefix("/Volumes/") || path.hasPrefix(downloads))
    }
    private static var window: NSWindow? {
        NSApp.windows.first { !($0 is NSPanel) && $0.title == "Flash" }
    }
    /// A clear native patch over the Flash tile in setup. The press lands on AppKit itself, so
    /// the drag carries the real Flash.app, the same as dragging it out of Finder.
    private final class Grip: NSView, NSDraggingSource {
        var owner = ""
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
        override func resetCursorRects() { addCursorRect(bounds, cursor: .openHand) }
        override func mouseDown(with event: NSEvent) {
            let icon = NSWorkspace.shared.icon(forFile: Bundle.main.bundlePath)
            icon.size = NSSize(width: 64, height: 64)
            let at = convert(event.locationInWindow, from: nil)
            let item = NSDraggingItem(pasteboardWriter: Bundle.main.bundleURL as NSURL)
            item.setDraggingFrame(NSRect(x: at.x - 32, y: at.y - 32, width: 64, height: 64), contents: icon)
            beginDraggingSession(with: [item], event: event, source: self)
        }
        func draggingSession(_ session: NSDraggingSession, sourceOperationMaskFor context: NSDraggingContext) -> NSDragOperation { .copy }
    }
    private static let patch = Grip()
    /// Puts the grip over the tile at `rect` (web points from the window's top left), or takes it
    /// away. Only the tile that placed it can take it away.
    static func grip(_ rect: [Double]?, owner: String) -> Any {
        guard let rect, rect.count == 4 else {
            if patch.owner == owner { patch.removeFromSuperview(); patch.owner = "" }
            return true
        }
        guard let view = window?.contentView else { return ["failure": "Setup is closed"] }
        let y = view.isFlipped ? rect[1] : view.bounds.height - rect[1] - rect[3]
        patch.frame = NSRect(x: rect[0], y: y, width: rect[2], height: rect[3])
        patch.owner = owner
        if patch.superview !== view { view.addSubview(patch, positioned: .above, relativeTo: nil) }
        view.window?.invalidateCursorRects(for: patch)
        return true
    }
    /// Frame of the System Settings window. Needs no permission.
    private static func settings() -> NSRect? {
        guard let pid = NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences").first?.processIdentifier,
              let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]],
              let info = list.first(where: { $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0 }),
              let dict = info[kCGWindowBounds as String] as? NSDictionary, let box = CGRect(dictionaryRepresentation: dict),
              let main = NSScreen.screens.first else { return nil }
        return NSRect(x: box.minX, y: main.frame.maxY - box.maxY, width: box.width, height: box.height)
    }
    private static var follow: Timer?
    /// Setup glides beside System Settings once it opens, so the list and Flash are both in reach.
    static func beside() {
        follow?.invalidate()
        var ticks = 0, moved = false
        follow = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { timer in
            ticks += 1
            guard let window, window.isVisible, ticks < 60 else { return timer.invalidate() }
            guard let box = settings(), let area = (window.screen ?? NSScreen.main)?.visibleFrame else { return }
            let size = window.frame.size, gap: CGFloat = 14
            var x = box.minX - size.width - gap
            if x < area.minX { x = box.maxX + gap }
            if x + size.width > area.maxX { x = box.minX - area.minX > area.maxX - box.maxX ? area.minX : area.maxX - size.width }
            let y = min(max(box.midY - size.height / 2, area.minY), area.maxY - size.height)
            let frame = NSRect(origin: NSPoint(x: x.rounded(), y: y.rounded()), size: size)
            guard abs(frame.minX - window.frame.minX) > 1 || abs(frame.minY - window.frame.minY) > 1 else { return }
            if moved { return window.setFrame(frame, display: true) }
            moved = true
            NSAnimationContext.runAnimationGroup { context in
                context.duration = 0.62
                context.timingFunction = CAMediaTimingFunction(controlPoints: 0.22, 1, 0.36, 1)
                window.animator().setFrame(frame, display: true)
            }
        }
    }
    /// Copies Flash into Applications and opens that copy once this one has quit.
    static func install() -> Any {
        let target = URL(fileURLWithPath: "/Applications/Flash.app"), files = FileManager.default
        guard Bundle.main.bundleURL.resolvingSymlinksInPath() != target else { return true }
        do {
            if files.fileExists(atPath: target.path) { try files.trashItem(at: target, resultingItemURL: nil) }
            try files.copyItem(at: Bundle.main.bundleURL, to: target)
        } catch { return ["failure": "Flash couldn’t move itself: \(error.localizedDescription)"] }
        // They already chose to open Flash. Without this, macOS runs the new copy hidden away again.
        let clear = Process()
        clear.executableURL = URL(fileURLWithPath: "/usr/bin/xattr")
        clear.arguments = ["-dr", "com.apple.quarantine", target.path]
        try? clear.run()
        clear.waitUntilExit()
        let reopen = Process()
        reopen.executableURL = URL(fileURLWithPath: "/bin/sh")
        reopen.arguments = ["-c", "while /bin/kill -0 $0 2>/dev/null; do sleep 0.1; done; /usr/bin/open \"$1\"", "\(getpid())", target.path]
        do { try reopen.run() } catch { return ["failure": "Flash moved but couldn’t reopen. Open it from Applications."] }
        return true
    }
}
