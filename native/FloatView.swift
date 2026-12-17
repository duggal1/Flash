import AppKit
import QuartzCore

// Real controls keep assistive technology and pointer hit testing in agreement.
private final class Hit: NSButton {
    var invoke: () -> Void = {}
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override func draw(_ dirtyRect: NSRect) {}
    @objc func invokeControl() { invoke() }
    static let pointer = CursorShape.pointer("point", tint: NSColor(srgbRed: 250/255, green: 66/255, blue: 141/255, alpha: 1))
    override func resetCursorRects() { addCursorRect(bounds, cursor: Hit.pointer) }
}
private func measure(_ text: String, _ font: NSFont) -> CGFloat {
    ceil((text as NSString).size(withAttributes: [.font: font]).width)
}
private func label(_ text: String, in rect: CGRect, size: CGFloat, color: NSColor, center: Bool = false, wrap: Bool = false) {
    let style = NSMutableParagraphStyle()
    style.alignment = center ? .center : .left
    style.lineBreakMode = wrap ? .byWordWrapping : .byTruncatingTail
    let attrs: [NSAttributedString.Key: Any] = [.font: Type.ns(size, strong: size >= 16), .foregroundColor: color, .paragraphStyle: style]
    (text as NSString).draw(with: rect, options: wrap ? [.usesLineFragmentOrigin] : [.usesLineFragmentOrigin, .truncatesLastVisibleLine], attributes: attrs)
}

final class FloatView: NSView {
    static let pad: CGFloat = 30
    /// The face in the theme colour, remade only when the colour changes.
    private var faceTint: NSColor?
    private var faceImage = NSImage()
    private func face(_ tint: NSColor) -> NSImage {
        if faceTint != tint, let c = tint.usingColorSpace(.sRGB) {
            func hex(_ c: NSColor) -> String { String(format: "#%02x%02x%02x", Int(c.redComponent * 255), Int(c.greenComponent * 255), Int(c.blueComponent * 255)) }
            let svg = flashSVG.replacingOccurrences(of: "#ff388c", with: hex(c))
                .replacingOccurrences(of: "#1c0410", with: hex(c.blended(withFraction: 0.86, of: .black) ?? c))
            faceImage = NSImage(data: Data(svg.utf8)) ?? faceImage
            faceTint = tint
        }
        return faceImage
    }
    private let model: FloatModel
    private let fluid = Fluid()
    /// Set when a GPU layer sits behind this view. Offscreen drawing paints the same glass itself.
    weak var glass: GlassView?
    private var frames: Timer?
    private var buttons = [String: Hit]()
    private var used = Set<String>()
    private var scrolling = [Int: CGFloat]()
    private var overflow = [Int: CGFloat]()
    private var animateTo = 0.0
    private var level: CGFloat = 0
    private var scroll: CGFloat = 0
    private var scrollLimit: CGFloat = 0
    private var cardClip = CGRect.zero
    private var dark: Bool { effectiveAppearance.bestMatch(from: [.darkAqua,.aqua]) == .darkAqua }
    private var ink: NSColor { dark ? .white : NSColor(white: 0.07, alpha: 1) }
    override var isFlipped: Bool { true }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    private var arrowTint: NSColor?
    private var arrowCursor: NSCursor?
    /// Flash's own arrow over the pill, in the theme colour.
    private var arrow: NSCursor {
        if arrowTint != model.accent || arrowCursor == nil {
            arrowCursor = CursorShape.pointer("arrow", tint: model.accent)
            arrowTint = model.accent
            window?.invalidateCursorRects(for: self)
        }
        return arrowCursor!
    }
    override func resetCursorRects() { addCursorRect(bounds, cursor: arrow) }

    init(model: FloatModel) {
        self.model = model
        super.init(frame: NSRect(x: 0, y: 0, width: 444, height: 860))
        model.changed = { [weak self] in self?.needsDisplay = true }
        setAccessibilityRole(.group)
    }
    required init?(coder: NSCoder) { nil }
    deinit { frames?.invalidate() }

    private func control(_ key: String, _ description: String, _ rect: CGRect, _ action: @escaping () -> Void) {
        guard bounds.contains(rect) else { return }
        guard ["settings","mic","stop"].contains(key) || cardClip.contains(rect) else { return }
        used.insert(key)
        let hit: Hit
        if let current = buttons[key] { hit = current }
        else {
            hit = Hit(frame: rect)
            hit.isBordered = false
            hit.target = hit
            hit.action = #selector(Hit.invokeControl)
            hit.focusRingType = .none
            buttons[key] = hit
            addSubview(hit)
        }
        hit.frame = rect
        hit.setAccessibilityLabel(description)
        hit.invoke = action
    }

    private func words(_ line: Line, box: CGRect, card: Int?, now: Double, context: CGContext) {
        guard box.width > 1, box.height > 1 else { return }
        let font = Type.ns(card == nil ? 19 : 20, strong: true)
        var origins = [CGPoint]()
        var x: CGFloat = 0, y: CGFloat = 0
        for word in line.words {
            let w = measure(word.text, font)
            if card != nil && x > 0 && x + w > box.width { x = 0; y += 26 }
            origins.append(CGPoint(x: x, y: y))
            x += w + 4.2
        }
        let dx = card == nil ? min(0,box.width - x) : 0
        let excess = max(0, y + 25 - box.height)
        var dy: CGFloat = 0
        if let id = card {
            overflow[id] = excess
            let offset = min(scrolling[id] ?? 0, excess)
            scrolling[id] = offset
            dy = offset - excess
        }
        context.saveGState()
        context.clip(to: box)
        for (w,p) in zip(line.words, origins) {
            let opacity = model.still ? 1 : min(1, max(0,(now - w.born) / 0.17))
            if opacity < 1 { animateTo = max(animateTo,w.born + 0.18) }
            let at = CGPoint(x: box.minX + p.x + dx, y: box.minY + p.y + dy + 3 * (1 - opacity))
            if at.y + 26 < box.minY || at.y > box.maxY { continue }
            (w.text as NSString).draw(at: at, withAttributes: [.font: font, .foregroundColor: ink.withAlphaComponent(opacity)])
        }
        context.restoreGState()
    }

    override func scrollWheel(with event: NSEvent) {
        let point = convert(event.locationInWindow, from: nil)
        let amount = event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 1 : 12)
        if let card = model.visible.first(where: { model.regions["card\($0.id)"]?.contains(point) == true }) {
            let old = scrolling[card.id] ?? 0
            let next = min(overflow[card.id] ?? 0, max(0, old + amount))
            if next != old {
                scrolling[card.id] = next
                needsDisplay = true
                return
            }
        }
        scroll = min(scrollLimit, max(0, scroll - (model.below ? amount : -amount)))
        needsDisplay = true
    }

    private func drawPill(_ r: CGRect, text: String, now: Double, context: CGContext) {
        _ = arrow
        let face = CGRect(x: r.minX, y: r.midY - 34, width: 68, height: 68)
        let scale = 17 * (1 + 0.16 * level)
        let icon = face.insetBy(dx: 34 - scale, dy: 34 - scale)
        self.face(model.accent).draw(in: icon, from: .zero, operation: .sourceOver, fraction: model.mic || model.loading != nil ? 1 : 0.5, respectFlipped: true, hints: nil)
        control("mic", model.mic ? "Stop listening" : "Listen", face) { flash_toggle() }
        var right = r.maxX - 13
        if model.over {
            right -= 36
            let box = CGRect(x: right, y: r.midY - 18, width: 36, height: 36)
            label("⚙", in: box.offsetBy(dx: 0, dy: 4), size: 22, color: ink, center: true)
            control("settings", "Settings", box) { flash_open() }
        }
        if model.running > 0 {
            right -= 36
            let box = CGRect(x: right, y: r.midY - 18, width: 36, height: 36)
            ink.setFill()
            NSBezierPath(roundedRect: box.insetBy(dx: 11, dy: 11), xRadius: 3, yRadius: 3).fill()
            control("stop","Stop",box) { flash_stop() }
        }
        let row = CGRect(x: face.maxX, y: r.midY - 12, width: max(0,right - face.maxX - 5), height: 26)
        if !model.live.words.isEmpty { words(model.live, box: row, card: nil, now: now, context: context) }
        else if row.width > 0 { label(text, in: row, size: 19, color: ink) }
    }

    private func drawCard(_ card: Card, rect r: CGRect, now: Double, context: CGContext) {
        let id = card.id
        let waiting = card.grant != nil
        overflow[id] = 0
        let left = r.minX + 22
        let quiet = ink.withAlphaComponent(0.67)
        let dot: NSColor = card.state == .failed ? .systemRed : card.state == .working || waiting ? model.accent : quiet
        dot.setFill()
        NSBezierPath(ovalIn: CGRect(x: left,y: r.minY + 23,width: 8,height: 8)).fill()
        let header = CGRect(x:left + 15, y:r.minY + 18, width:r.width - 84,height:20)
        label(card.title.isEmpty ? card.status : card.title, in: header, size:13,color:quiet)
        let compact = r.height < 92
        let box = CGRect(x:left,y:r.minY + (compact ? 38 : 46),width:r.width - 44,height:r.height - (compact ? 44 : 60))
        if let grant = card.grant {
            let preview = card.preview
            let body = CGRect(x: box.minX,y:box.minY,width:box.width,height:box.height - 46)
            let font = Type.ns(17,strong:true)
            let size = (preview as NSString).boundingRect(with: CGSize(width:body.width,height:10000),options:[.usesLineFragmentOrigin], attributes:[.font:font]).height
            let excess = max(0,ceil(size) - body.height + 2)
            overflow[id] = excess
            let offset = min(scrolling[id] ?? excess,excess)
            scrolling[id] = offset
            context.saveGState()
            context.clip(to:body)
            label(preview,in:CGRect(x:left,y:body.minY - (excess-offset),width:body.width,height:ceil(size)+3),size:17,color:ink,wrap:true)
            context.restoreGState()
            for (i,title) in ["Yes","No"].enumerated() {
                let bead = CGRect(x:left + CGFloat(i)*109,y:r.maxY - 51,width:100,height:35)
                (i==0 ? ink : ink.withAlphaComponent(0.09)).setFill()
                NSBezierPath(roundedRect:bead,xRadius:17.5,yRadius:17.5).fill()
                label(title,in:bead.offsetBy(dx:0,dy:8),size:15,color:i==0 ? (dark ? .black : .white) : ink,center:true)
                control("\(grant)-\(title)",title,bead) { flash_answer(Int64(grant), i==0 ? 1 : 0) }
            }
        } else {
            let close = CGRect(x:r.maxX-48,y:r.minY+9,width:34,height:34)
            if card.state == .working {
                ink.setFill()
                NSBezierPath(roundedRect:close.insetBy(dx:11,dy:11),xRadius:2,yRadius:2).fill()
                control("cancel\(id)","Stop this",close) { flash_cancel(Int64(id)) }
            } else {
                label("×",in:close.offsetBy(dx:0,dy:4),size:21,color:quiet,center:true)
                control("close\(id)","Dismiss",close) { [weak self] in self?.model.dismiss(id) }
            }
            if card.line.words.isEmpty {
                let text = card.result.isEmpty ? card.status : card.result
                let size: CGFloat = card.result.isEmpty ? 16 : 19
                let h = ceil((text as NSString).boundingRect(with: CGSize(width:box.width,height:CGFloat.greatestFiniteMagnitude),options:[.usesLineFragmentOrigin],attributes:[.font:Type.ns(size,strong:true)]).height) + 2
                let excess = max(0,h-box.height)
                overflow[id] = excess
                let offset = min(scrolling[id] ?? excess,excess)
                scrolling[id] = offset
                context.saveGState()
                context.clip(to:box)
                label(text,in:CGRect(x:left,y:box.minY - (excess-offset),width:box.width,height:h),size:size,color:ink,wrap:true)
                context.restoreGState()
            } else {
                let haveResult = !card.result.isEmpty
                words(card.line,box:CGRect(x:left,y:box.minY,width:box.width,height:box.height-(haveResult ? 24:0)),card:id,now:now,context:context)
                if haveResult {label(card.result,in:CGRect(x:left,y:box.maxY-20,width:box.width,height:20),size:14,color:quiet)}
            }
        }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        let now = CACurrentMediaTime(), still = model.still
        used.removeAll(keepingCapacity: true)
        level = model.mic ? min(1, max(0, model.level ?? 0)) : 0
        let status = !model.note.isEmpty ? model.note : model.over || model.paused || model.dictating ? model.label : ""
        let text = !model.live.words.isEmpty ? model.live.text : model.loading ?? (status.isEmpty ? model.doing : status)
        let buttonsWidth: CGFloat = (model.running > 0 ? 36 : 0) + (model.over ? 36 : 0)
        let extra = buttonsWidth + (text.isEmpty ? 0 : measure(text, Type.ns(19,strong:true)) + 12)
        let width = min(bounds.width - Self.pad * 2, 68 + extra + (extra > 0 ? 18 : 0))
        let pill = CGRect(x:bounds.midX-width/2,y:model.below ? Self.pad : bounds.height-Self.pad-68,width:width,height:68)
        var goals = [Fluid.Goal(name:"pill",rect:pill,radius:34,energy:level * 3,fill:model.loading == nil ? nil : model.progress,glow:0,feeding:false)]
        let visible = model.visible
        let ids = Set(visible.map(\.id))
        overflow = overflow.filter { ids.contains($0.key) }
        scrolling = scrolling.filter { ids.contains($0.key) }
        let room = min(bounds.height, window?.screen?.visibleFrame.height ?? bounds.height) - 2 * Self.pad - pill.height
        let heights: [CGFloat] = visible.map { card in
            if card.grant != nil { return 212 }
            return card.line.words.count > 10 || card.result.count > 65 ? 166 : 104
        }
        scrollLimit = max(0, heights.reduce(0,+) + 11 * CGFloat(heights.count) - room)
        scroll = min(scrollLimit,scroll)
        var distance = -scroll
        let stack = CGRect(x:0,y:model.below ? pill.maxY + 4 : pill.minY - room, width:bounds.width,height:room-4)
        for (card,h) in zip(visible, heights) {
            distance += 11
            let r = CGRect(x:Self.pad,y:model.below ? pill.maxY + distance : pill.minY - distance - h,width:bounds.width-2*Self.pad,height:h)
            if r.intersects(stack) {
                goals.append(.init(name:"card\(card.id)",rect:r,radius:32,energy:0,fill:nil,glow:0,feeding:card.state == .working && distance < 12))
            }
            distance += h
        }
        cardClip = stack
        fluid.step(goals, now, still:still)
        let path = fluid.outline(now)
        var shown = path
        if scrollLimit > 0 {
            let room = CGMutablePath()
            room.addRect(stack)
            room.addRect(pill.insetBy(dx:-12,dy:-4))
            shown = path.intersection(room)
        }
        if let glass { glass.show(shown,tint:model.accent,dark:dark) }
        else { GlassLight.paint(shown,in:context,tint:model.accent,dark:dark) }
        model.regions.removeAll(keepingCapacity:true)
        for mass in fluid.masses where !mass.leaving {
            let r = mass.rect
            let key = mass.goal.name
            if key == "pill" {
                model.regions[key] = r
                if model.loading != nil {
                    context.saveGState()
                    context.addPath(path)
                    context.clip()
                    let h = r.height * min(1, max(0, mass.fill))
                    context.setFillColor(model.accent.withAlphaComponent(0.36).cgColor)
                    context.fill(CGRect(x:r.minX,y:r.maxY-h,width:r.width,height:h))
                    context.restoreGState()
                }
                drawPill(r,text:text,now:now,context:context)
            } else if let card = visible.first(where:{ "card\($0.id)" == key }), r.width >= 280, r.height >= (card.grant == nil ? 72 : 170), r.intersects(stack) {
                model.regions[key] = r.intersection(stack)
                context.saveGState()
                context.clip(to:stack)
                drawCard(card,rect:r,now:now,context:context)
                context.restoreGState()
            }
        }
        for key in buttons.keys where !used.contains(key) { buttons.removeValue(forKey:key)?.removeFromSuperview() }
        if !still && (!fluid.calm || now < animateTo) {
            if frames == nil {
                frames = Timer.scheduledTimer(withTimeInterval:1.0/60,repeats:true) { [weak self] _ in self?.needsDisplay = true }
            }
        } else { frames?.invalidate(); frames = nil }
    }
}

final class GuideView: NSView {
    var close: (() -> Void)?
    var done = false { didSet { tile.isHidden = done || !Control.drag; finder.isHidden = done; needsDisplay = true } }
    var right = true { didSet { needsDisplay = true } }
    private let tile = Tile(frame:NSRect(x:71,y:140,width:234,height:70))
    private let finder = NSButton(title:"Show in Finder",target:nil,action:nil)
    override var isFlipped: Bool { true }
    init() {
        super.init(frame:NSRect(x:0,y:0,width:376,height:360))
        addSubview(tile)
        finder.target = self
        finder.action = #selector(reveal)
        finder.frame = NSRect(x:108,y:248,width:160,height:32)
        addSubview(finder)
        let dismiss = NSButton(title:"×",target:self,action:#selector(hideGuide))
        dismiss.setAccessibilityLabel("Close")
        dismiss.isBordered = false
        dismiss.frame = NSRect(x:291,y:44,width:36,height:36)
        addSubview(dismiss)
    }
    required init?(coder:NSCoder) { nil }
    @objc private func reveal() { NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL]) }
    @objc private func hideGuide() { close?() }
    override func draw(_ dirtyRect:NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        let dark = effectiveAppearance.bestMatch(from:[.darkAqua,.aqua]) == .darkAqua
        let box = bounds.insetBy(dx:30,dy:30)
        GlassLight.paint(CGPath(roundedRect:box,cornerWidth:33,cornerHeight:33,transform:nil),in:ctx,tint:.systemPink,dark:dark)
        let title = done ? "Flash is ready" : Control.drag ? "Drag Flash into the list" : "Add Flash with the + button"
        label(title,in:CGRect(x:50,y:87,width:276,height:52),size:19,color:.labelColor,center:true,wrap:true)
        NSWorkspace.shared.icon(forFile:Bundle.main.bundlePath).draw(in:CGRect(x:87,y:151,width:48,height:48))
        label(right ? "Flash  →" : "←  Flash",in:CGRect(x:146,y:162,width:138,height:35),size:20,color:.labelColor,center:true)
        if !done { label("Then turn on Accessibility.",in:CGRect(x:50,y:212,width:276,height:32),size:15,color:.labelColor,center:true) }
    }
}
