import CryptoKit
import ImageIO
import UniformTypeIdentifiers

/// One entry, owned by Eyes under the observation lock. OCR still runs on request.
struct Picture {
    let display: CGDirectDisplayID
    let pixels: Data
    let width, height, stride: Int
    let hash, jpeg: String

    func matches(_ id: CGDirectDisplayID, _ image: CGImage, _ bytes: Data) -> Bool {
        display == id && width == image.width && height == image.height &&
            stride == image.bytesPerRow && pixels == bytes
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
