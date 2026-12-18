import CryptoKit
import ImageIO
import UniformTypeIdentifiers

/// Immutable JPEG and source pixels, shared by the encoder and the active decision.
struct Picture {
    static let targetWidth: CGFloat = 1280
    let display: CGDirectDisplayID
    let pixels: Data
    let width, height, stride: Int
    let hash, jpeg: String

    func matches(_ id: CGDirectDisplayID, _ image: CGImage, _ bytes: Data) -> Bool {
        display == id && width == image.width && height == image.height &&
            stride == image.bytesPerRow && pixels == bytes
    }

    static func small(_ image: CGImage, width: Int) -> String? {
        let height = image.height * width / max(1, image.width)
        guard width > 0, height > 0, let space = CGColorSpace(name: CGColorSpace.sRGB),
              let canvas = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                     bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        canvas.interpolationQuality = .medium
        canvas.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        let data = NSMutableData()
        guard let made = canvas.makeImage(), let out = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(out, made, [kCGImageDestinationLossyCompressionQuality: 0.6] as CFDictionary)
        return CGImageDestinationFinalize(out) ? (data as Data).base64EncodedString() : nil
    }

    init?(_ id: CGDirectDisplayID, _ image: CGImage, _ bytes: Data) {
        let data = NSMutableData()
        guard !bytes.isEmpty, let out = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(out, image, [kCGImageDestinationLossyCompressionQuality: 0.6] as CFDictionary)
        guard CGImageDestinationFinalize(out) else { return nil }
        display = id
        pixels = bytes
        width = image.width
        height = image.height
        stride = image.bytesPerRow
        hash = Insecure.MD5.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
        jpeg = (data as Data).base64EncodedString()
    }
}

/// ScreenCaptureKit presentation times and action boundaries use the host clock.
struct VisualFrame {
    let sequence: UInt64
    let captured: Double
    let major: Int
    let picture: Picture
    let image: CGImage

    func usable(after boundary: Double, now: Double, revision: Int, idleThrough: Double = 0) -> Bool {
        let verified = max(captured, idleThrough)
        return captured >= boundary && verified <= now && now - verified <= 1 && major == revision
    }
}
