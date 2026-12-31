import Foundation
import CoreVideo
import CoreGraphics

@main struct ScreenChangesTests {
    static func picture() {
        let width = 1280, height = 800
        let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                                bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
        for y in 0..<height {
            context.setFillColor(red: CGFloat(y % 120) / 120, green: 0.3, blue: 0.7, alpha: 1)
            context.fill(CGRect(x: 0, y: y, width: width, height: 1))
        }
        let image = context.makeImage()!
        let data = image.dataProvider!.data! as Data
        let copy = data.withUnsafeBytes { Data($0) }
        let first = Picture(1, image, data)!
        var different = copy
        different[different.count - 1] ^= 1
        precondition(!first.matches(2, image, copy))
        precondition(!first.matches(1, image, different))
        precondition(!first.matches(1, image.cropping(to: CGRect(x: 0, y: 0, width: 80, height: 80))!, copy))
        precondition(Picture(1, image, Data()) == nil)
        var fresh = [UInt64](), repeated = [UInt64]()
        for _ in 0..<9 {
            let start = DispatchTime.now().uptimeNanoseconds
            let encoded = Picture(1, image, copy)!
            let next = DispatchTime.now().uptimeNanoseconds
            precondition(first.matches(1, image, copy))
            repeated.append(DispatchTime.now().uptimeNanoseconds - next)
            fresh.append(next - start)
            precondition(encoded.hash == first.hash && encoded.jpeg == first.jpeg && !encoded.jpeg.isEmpty)
        }
        print("PASS synthetic frame median us, encode", fresh.sorted()[4]/1000, "compare", repeated.sorted()[4]/1000)
    }

    #if FLASH_FRAME_TEST
    static func stream() {
        var buffer: CVPixelBuffer?
        precondition(CVPixelBufferCreate(nil, 1280, 800, kCVPixelFormatType_32BGRA, nil, &buffer) == kCVReturnSuccess)
        let pixels = buffer!
        CVPixelBufferLockBaseAddress(pixels, [])
        memset(CVPixelBufferGetBaseAddress(pixels), 255, CVPixelBufferGetDataSize(pixels))
        CVPixelBufferUnlockBaseAddress(pixels, [])
        let monitor = ScreenChanges(), window = [2, 3]
        let scene: [String: Any] = ["pid": 2, "window": 3, "complete": true]
        monitor.inject(pixels, at: ScreenChanges.now, window: window)
        monitor.prepareRead(window, on: 1) { scene }
        precondition(monitor.takeRead() != nil && monitor.takeRead() == nil)
        monitor.prepareRead(window, on: 1) { scene }
        monitor.actionStarted()
        precondition(monitor.takeRead() == nil)
        monitor.inject(pixels, at: ScreenChanges.now, window: window)
        for key in ["sensitive", "menu"] {
            monitor.prepareRead(window, on: 1) { scene.merging([key:true]) { _, new in new } }
            precondition(monitor.takeRead() == nil)
        }
        monitor.prepareRead([2, 4], on: 1) { preconditionFailure("wrong window") }
        monitor.prepareRead(window, on: 1) {
            monitor.inject(pixels, at: ScreenChanges.now, window: window)
            return scene
        }
        precondition(monitor.takeRead() == nil)
        monitor.prepareRead(window, on: 1) { scene }
        let stale = monitor.takeRead { candidate in
            monitor.actionStarted()
            return candidate
        }
        precondition(stale == nil)
        let before = ScreenChanges.now
        monitor.inject(pixels, at: before, window: window)
        let first = monitor.frame(for: window, waitMS: 2000)!
        precondition(!first.picture.jpeg.isEmpty && first.sequence == 1)
        precondition(monitor.frame(for: [2, 4], waitMS: 0) == nil)
        let start = DispatchTime.now().uptimeNanoseconds
        for _ in 0..<1000 {
            precondition(monitor.frame(for: window, waitMS: 0)?.sequence == first.sequence)
        }
        print("PASS ready frame mean ns", (DispatchTime.now().uptimeNanoseconds - start) / 1000)
        monitor.actionStarted()
        monitor.inject(pixels, at: before, window: window)
        precondition(monitor.frame(for: window, waitMS: 5) == nil)
        monitor.inject(pixels, at: ScreenChanges.now, window: window)
        let next = monitor.frame(for: window, waitMS: 1000)!
        precondition(next.sequence > first.sequence)
        precondition(!next.usable(after: before, now: next.captured + 2, revision: next.major))
        precondition(next.usable(after: before, now: next.captured + 2, revision: next.major, idleThrough: next.captured + 1.9))
        precondition(!next.usable(after: next.captured + 1, now: next.captured + 2, revision: next.major, idleThrough: next.captured + 1.9))
        precondition(!next.usable(after: before, now: next.captured, revision: next.major + 1))
        for _ in 0..<100 {
            monitor.inject(pixels, at: ScreenChanges.now, window: window)
        }
        let newest = ScreenChanges.now
        monitor.inject(pixels, at: newest, window: window)
        let until = newest + 2
        while ScreenChanges.now < until && monitor.frame(for: window, waitMS: 0)?.captured != newest {
            Thread.sleep(forTimeInterval: 0.005)
        }
        let drained = monitor.frame(for: window, waitMS: 0)!
        precondition(drained.captured == newest && drained.sequence - next.sequence < 10)
        print("PASS 101 updates coalesced to", drained.sequence - next.sequence, "encoded frames")
        // With nobody reading, changes cost no encoding. The next read still gets the newest one.
        Thread.sleep(forTimeInterval: ScreenChanges.ahead + 0.1)
        for _ in 0..<30 {
            monitor.inject(pixels, at: ScreenChanges.now, window: window)
            Thread.sleep(forTimeInterval: 0.01)
        }
        let last = ScreenChanges.now
        monitor.inject(pixels, at: last, window: window)
        let asked = ScreenChanges.now
        let woken = monitor.frame(for: window, waitMS: 1000)!
        precondition(woken.captured == last && woken.sequence == drained.sequence + 1, "Encoded while idle")
        print("PASS idle encodes nothing, first picture after ms", Int((ScreenChanges.now - asked) * 1000))
        var waits = [Double]()
        for _ in 0..<200 {
            monitor.actionStarted()
            let onset = ScreenChanges.now
            monitor.inject(pixels, at: onset, window: window)
            guard let frame = monitor.frame(for: window, waitMS: 500), frame.captured == onset else {
                preconditionFailure("Stale or missing post-action frame")
            }
            waits.append(1000 * (ScreenChanges.now - onset))
        }
        waits.sort()
        print("Post-action frame ms, median", waits[99], "p95", waits[189], "max", waits[199])
        monitor.watch(nil)
        precondition(monitor.frame(for: window, waitMS: 0) == nil)
        print("PASS window identity, deadline, action barrier, revision and shutdown")
    }
    #endif

    static func main() {
        #if FLASH_FRAME_TEST
        stream()
        #endif
        precondition(ScreenChanges.frameInterval.value == 1 && ScreenChanges.frameInterval.timescale == 60)
        picture()
        let base = [UInt8](repeating: 100, count: 16000)
        var next = base
        for count in [0, 1, 32, 33, 2880, 2881, 16000] {
            for i in 0..<count { next[i] = 135 }
            let delta = ScreenChanges.difference(base, next)
            precondition((delta > 0.002) == (count > 32))
            precondition((delta > 0.18) == (count > 2880))
        }
        precondition(ScreenChanges.difference(base, base.map { $0 + 18 }) == 0)
        precondition(ScreenChanges.difference(base, []) == 1)
        let monitor = ScreenChanges()
        precondition(!monitor.changed(since: 0))
        precondition(!monitor.changed(since: 0, timeoutMS: 0))
        print("PASS idle, noise, caret, repaint and major change thresholds")
    }
}
