import AppKit
import ScreenCaptureKit

/// A local motion signal, not a recording. No frame is retained or sent to a planner.
final class ScreenChanges: NSObject, SCStreamOutput, SCStreamDelegate {
    static let frameInterval = CMTime(value: 1, timescale: 60)
    private let queue = DispatchQueue(label: "studio.flash.screen.changes", qos: .userInitiated)
    private let lock = NSCondition()
    private var stream: SCStream?
    private var display: CGDirectDisplayID?
    private var generation = 0
    private var samples = [UInt8]()
    private var tick = 0
    private var major = 0

    func watch(_ id: CGDirectDisplayID?) {
        lock.lock()
        guard id != display else { lock.unlock(); return }
        generation += 1
        let token = generation
        display = id
        let old = stream
        stream = nil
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
            config.width = 160
            config.height = 100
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
        generation += 1
        stream = nil
        display = nil
        samples = []
        major += 1
        lock.broadcast()
    }

    func stream(_ source: SCStream, didOutputSampleBuffer buffer: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, buffer.isValid, let image = buffer.imageBuffer,
              CVPixelBufferGetPixelFormatType(image) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(image, .readOnly) == kCVReturnSuccess else { return }
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        guard let base = CVPixelBufferGetBaseAddress(image) else { return }
        let width = CVPixelBufferGetWidth(image), height = CVPixelBufferGetHeight(image)
        var next = [UInt8]()
        next.reserveCapacity(width * height)
        let strideBytes = CVPixelBufferGetBytesPerRow(image)
        for y in 0..<height {
            let row = base.advanced(by: y * strideBytes).assumingMemoryBound(to: UInt8.self)
            for x in stride(from: 0, to: width * 4, by: 4) {
                next.append(UInt8((Int(row[x]) + 2 * Int(row[x+1]) + Int(row[x+2])) >> 2))
            }
        }
        lock.lock()
        defer { lock.unlock() }
        guard source === stream else { return }
        update(next)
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
