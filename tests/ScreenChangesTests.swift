import Foundation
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

    static func main() {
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
