import AppKit
import ScreenCaptureKit
import CoreImage

/// Capture, encoding and planner reads run independently. Only the newest pending frame survives.
final class ScreenChanges: NSObject, SCStreamOutput, SCStreamDelegate {
    static let frameInterval = CMTime(value: 1, timescale: 60)
    private let queue = DispatchQueue(label: "studio.flash.screen.changes", qos: .userInitiated)
    private let lock = NSCondition()
    private var stream: SCStream?
    private var display: CGDirectDisplayID?
    private var window: [Int] = []
    private let encoder = DispatchQueue(label: "studio.flash.visual.encode", qos: .userInitiated)
    private let context = CIContext(options: [.cacheIntermediates: false])
    private var visual = false
    private var latest: VisualFrame?
    private var pending: (CVPixelBuffer, Double, Int)?
    private var scheduled = false
    private var readers = 0
    private var encodingSeconds = 0.0
    private var lastComplete = 0.0
    private var idleThrough = 0.0
    private var sequence: UInt64 = 0
    private var boundary = 0.0
    private var lastEncode = 0.0
    /// Pictures are made ahead of time only while something reads them. Otherwise the newest
    /// frame waits untouched and is encoded when asked for, so an idle Flash costs almost nothing.
    static let ahead = 2.0
    private var wantedUntil = 0.0
    static var now: Double { CMClockGetTime(CMClockGetHostTimeClock()).seconds }

    // One read during the speech pause. A complete frame (even a small change), input,
    // a different window or a stale stream makes it unusable. No request ever waits for it.
    private var preview: (started: Double, scene: [String: Any])?

    private func unchanged(_ started: Double, _ target: [Int], _ id: CGDirectDisplayID) -> Bool {
        visual && window == target && display == id && lastComplete > 0 &&
            max(boundary, lastComplete) <= started && Self.now - started <= 0.35 &&
            Self.now - max(idleThrough, lastComplete) <= 0.15
    }

    func prepareRead(_ target: [Int], on id: CGDirectDisplayID, read: () -> [String: Any]?) {
        let started = Self.now
        lock.lock()
        let eligible = unchanged(started, target, id)
        lock.unlock()
        guard eligible, let scene = read(), scene["complete"] as? Bool == true,
              scene["sensitive"] as? Bool != true, scene["menu"] as? Bool != true,
              let pid = scene["pid"] as? Int, let number = scene["window"] as? Int,
              [pid, number] == target else { return }
        lock.lock()
        defer { lock.unlock() }
        guard unchanged(started, target, id) else { return }
        preview = (started, scene)
        queue.asyncAfter(deadline: .now() + 0.35) { [weak self] in
            guard let self else { return }
            self.lock.lock()
            if self.preview?.started == started { self.preview = nil }
            self.lock.unlock()
        }
    }

    func takeRead(validate: ([String: Any]) -> [String: Any]? = { $0 }) -> [String: Any]? {
        lock.lock()
        let candidate = preview
        preview = nil
        lock.unlock()
        guard let candidate, let scene = validate(candidate.scene) else { return nil }
        // Recheck after Accessibility calls, which can block while the window changes.
        lock.lock()
        defer { lock.unlock() }
        guard let display, unchanged(candidate.started, window, display) else { return nil }
        return scene
    }

    func actionStarted() {
        lock.lock()
        preview = nil
        boundary = Self.now
        pending = nil
        latest = nil
        lock.unlock()
    }

    func frame(for expected: [Int], waitMS: Int) -> VisualFrame? {
        lock.lock()
        defer { lock.unlock() }
        guard visual, expected.count == 2, expected == window, display != nil else { return nil }
        readers += 1
        defer { readers -= 1 }
        let deadline = Date(timeIntervalSinceNow: Double(waitMS) / 1000)
        let token = generation
        wantedUntil = Self.now + Self.ahead
        scheduleLocked()
        while visual && expected.count == 2 && expected == window && token == generation && display != nil {
            if let latest, latest.usable(after: boundary, now: Self.now, revision: major, idleThrough: latest.captured == lastComplete ? idleThrough : 0),
               lastComplete - latest.captured <= 0.05 { return latest }
            if !lock.wait(until: deadline) { break }
        }
        return nil
    }

    // Keep a single mailbox instead of queuing every video buffer behind JPEG compression.
    private func scheduleLocked() {
        guard !scheduled, pending != nil, Self.now < wantedUntil else { return }
        scheduled = true
        // A waiting planner gets priority. Under load leave some time for speech
        // between background encodes and discard superseded frames in the mailbox.
        let interval = min(0.033, max(Self.frameInterval.seconds, encodingSeconds * 1.25))
        let delay = readers > 0 || latest == nil || latest?.major != major ? 0 : max(0, lastEncode + interval - Self.now)
        encoder.asyncAfter(deadline: .now() + delay) { [weak self] in self?.encodeLatest() }
    }

    private func encodeLatest() {
        lock.lock()
        guard let (buffer, time, revision) = pending, let id = display else {
            scheduled = false
            lock.unlock()
            return
        }
        pending = nil
        let token = generation
        let previous = latest
        lastEncode = Self.now
        lock.unlock()

        let pixels = CIImage(cvPixelBuffer: buffer)
        let image = context.createCGImage(pixels, from: pixels.extent)
        let encoded = image.flatMap { image -> Picture? in
            guard let data = image.dataProvider?.data as Data? else { return nil }
            if let previous, previous.picture.matches(id, image, data) { return previous.picture }
            return Picture(id, image, data)
        }
        lock.lock()
        defer { lock.unlock() }
        scheduled = false
        if generation == token {
            encodingSeconds = 0.8 * encodingSeconds + 0.2 * (Self.now - lastEncode)
        }
        if let encoded, let image, generation == token, time >= boundary, major == revision,
           lastComplete - time <= 0.05, visual {
            sequence &+= 1
            latest = VisualFrame(sequence: sequence, captured: time, major: revision, picture: encoded, image: image)
            lock.broadcast()
        }
        scheduleLocked()
    }

    #if FLASH_FRAME_TEST
    func inject(_ image: CVPixelBuffer, at time: Double, window target: [Int]) {
        lock.lock()
        defer { lock.unlock() }
        if display == nil {
            display = 1
            window = target
            visual = true
        }
        guard target == window, time >= boundary else { return }
        lastComplete = time
        pending = (image, time, major)
        scheduleLocked()
    }
    #endif

    private var generation = 0
    private var samples = [UInt8]()
    private var tick = 0
    private var major = 0

    func watch(_ id: CGDirectDisplayID?, window next: [Int] = [], visual requested: Bool = false) {
        lock.lock()
        if requested { wantedUntil = Self.now + Self.ahead }
        if next != window {
            preview = nil
            window = next
            boundary = Self.now
            lastComplete = 0
            latest = nil
            pending = nil
            lock.broadcast()
        }
        guard id != display || visual != requested else { lock.unlock(); return }
        preview = nil
        visual = requested
        generation += 1
        encodingSeconds = 0
        let token = generation
        display = id
        let old = stream
        stream = nil
        pending = nil
        latest = nil
        samples = []
        tick += 1
        major += 1
        lock.broadcast()
        lock.unlock()
        old?.stopCapture { _ in }
        guard let id else { return }
        SCShareableContent.getExcludingDesktopWindows(false, onScreenWindowsOnly: true) { [weak self] content, _ in
            guard let self else { return }
            self.lock.lock()
            defer { self.lock.unlock() }
            guard self.generation == token else { return }
            guard let content, let screen = content.displays.first(where: { $0.displayID == id }) else {
                self.invalidateLocked()
                return
            }
            let excluded = content.applications.filter { $0.processID == getpid() }
            let filter = SCContentFilter(display: screen, excludingApplications: excluded, exceptingWindows: [])
            let config = SCStreamConfiguration()
            let area = CGDisplayBounds(id)
            config.width = requested ? Int(Picture.targetWidth) : 160
            config.height = requested ? Int((Picture.targetWidth * area.height / area.width).rounded()) : 100
            config.pixelFormat = kCVPixelFormatType_32BGRA
            config.showsCursor = false
            config.capturesAudio = false
            config.queueDepth = 3
            config.minimumFrameInterval = Self.frameInterval
            let source = SCStream(filter: filter, configuration: config, delegate: self)
            do {
                try source.addStreamOutput(self, type: .screen, sampleHandlerQueue: self.queue)
            } catch { self.invalidateLocked(); return }
            self.stream = source
            source.startCapture { [weak self, weak source] failure in
                if let failure, let source { self?.stream(source, didStopWithError: failure) }
            }
        }
    }

    func stream(_ source: SCStream, didStopWithError error: Error) {
        lock.lock()
        defer { lock.unlock() }
        guard source === stream else { return }
        invalidateLocked()
    }

    private func invalidateLocked() {
        preview = nil
        generation += 1
        encodingSeconds = 0
        stream = nil
        pending = nil
        latest = nil
        display = nil
        samples = []
        major += 1
        lock.broadcast()
    }

    func stream(_ source: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, buffer.isValid,
              let entries = CMSampleBufferGetSampleAttachmentsArray(buffer, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]],
              let status = entries.first?[.status] as? Int else { return }
        let time = buffer.presentationTimeStamp.seconds
        guard time.isFinite else { return }
        if status != SCFrameStatus.complete.rawValue {
            lock.lock()
            defer { lock.unlock() }
            guard source === stream, time >= boundary else { return }
            if status == SCFrameStatus.idle.rawValue {
                idleThrough = time
            } else {
                latest = nil
                pending = nil
                boundary = Self.now
                major += 1
            }
            lock.broadcast()
            return
        }
        guard let image = buffer.imageBuffer,
              CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else { return }
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(image) else { return }
        let width = CVPixelBufferGetWidth(image), height = CVPixelBufferGetHeight(image)
        var next = [UInt8]()
        next.reserveCapacity(160 * 100)
        let strideBytes = CVPixelBufferGetBytesPerRow(image)
        for y in stride(from: 0, to: height, by: max(1, height / 100)) {
            let row = base.advanced(by: y * strideBytes).assumingMemoryBound(to: UInt8.self)
            for x in stride(from: 0, to: width * 4, by: max(1, width / 160) * 4) {
                next.append(UInt8((Int(row[x]) + 2 * Int(row[x+1]) + Int(row[x+2])) >> 2))
            }
        }
        lock.lock()
        defer { lock.unlock() }
        guard source === stream else { return }
        guard time >= boundary else { return }
        lastComplete = time
        update(next)
        if visual {
            pending = (image, time, major)
            scheduleLocked()
        }
    }

    // Caller holds the lock. Ignore small compositing noise and blinking carets.
    private func update(_ next: [UInt8]) {
        defer { samples = next }
        guard samples.count == next.count else { return }
        let delta = Self.difference(samples, next)
        if delta > 0.18 { major += 1 }
        if delta > 0.002 {
            tick += 1
            lock.broadcast()
        }
    }

    static func difference(_ a: [UInt8], _ b: [UInt8]) -> Double {
        guard !a.isEmpty, a.count == b.count else { return 1 }
        var count = 0
        for i in a.indices where abs(Int(a[i]) - Int(b[i])) > 18 { count += 1 }
        return Double(count) / Double(a.count)
    }

    func marker() -> [String: Int] {
        lock.lock()
        defer { lock.unlock() }
        return ["tick": tick, "major": major]
    }

    func changed(since previous: Int, timeoutMS: Int = 180) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        let deadline = Date(timeIntervalSinceNow: Double(min(180, max(0, timeoutMS))) / 1000)
        while timeoutMS > 0 && previous == tick && display != nil {
            if !lock.wait(until: deadline) { break }
        }
        return previous != tick && display != nil
    }
}
