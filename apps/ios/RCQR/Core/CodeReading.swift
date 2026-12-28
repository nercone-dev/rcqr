import CRCQR
import CoreGraphics
import CoreVideo
import Foundation

/// What was read from an image.
nonisolated struct CodeReading: Equatable, Sendable {
    /// `nil` if the text is in a character set that is not supported.
    let text: String?
    let data: Data
    /// Whether the colored layers were read; `false` for an ordinary QR code.
    let isLayered: Bool
    let errorCorrection: ErrorCorrection
    /// The modules whose own color was wrong.
    let restored: Int
    /// The corners around the code, in pixels of the image.
    let corners: [CGPoint]

    init(
        pixels: UnsafeRawBufferPointer, width: Int, height: Int, stride: Int, format: rcqr_format
    ) throws(RCQRError) {
        var handle: OpaquePointer?
        try RCQRError.check(rcqr_read(
            pixels.bindMemory(to: UInt8.self).baseAddress, pixels.count, width, height, stride, format, &handle
        ))
        guard let handle else { throw .failure }
        defer { rcqr_reading_free(handle) }
        var details = rcqr_details()
        try RCQRError.check(rcqr_reading_details(handle, &details))
        data = try RCQRError.bytes { rcqr_reading_data(handle, $0) }
        text = (try? RCQRError.bytes { rcqr_reading_text(handle, $0) }).flatMap { String(data: $0, encoding: .utf8) }
        isLayered = details.layered
        restored = Int(details.restored)
        guard let level = ErrorCorrection.allCases.first(where: { $0.level == details.level }) else { throw .failure }
        errorCorrection = level
        let places = details.corners
        corners = [places.0, places.1, places.2, places.3].map { CGPoint(x: $0.0, y: $0.1) }
    }

    /// Reads a frame of the camera with 32 bits per pixel, blue first.
    init(frame: CVPixelBuffer) throws(RCQRError) {
        guard CVPixelBufferGetPixelFormatType(frame) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(frame, .readOnly) == kCVReturnSuccess
        else { throw .failure }
        defer { CVPixelBufferUnlockBaseAddress(frame, .readOnly) }
        guard let address = CVPixelBufferGetBaseAddress(frame) else { throw .failure }
        let (height, stride) = (CVPixelBufferGetHeight(frame), CVPixelBufferGetBytesPerRow(frame))
        try self.init(
            pixels: UnsafeRawBufferPointer(start: address, count: height * stride),
            width: CVPixelBufferGetWidth(frame), height: height, stride: stride, format: RCQR_FORMAT_BGRX
        )
    }

    /// Reads an image. What is transparent counts as white, or as black if there is no code then.
    init(image: CGImage) throws(RCQRError) {
        do throws(RCQRError) {
            try self.init(image: image, paper: 1)
        } catch .notFound where ![.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo) {
            try self.init(image: image, paper: 0)
        }
    }

    private init(image: CGImage, paper: CGFloat) throws(RCQRError) {
        let (width, height) = (image.width, image.height)
        let info = CGImageAlphaInfo.noneSkipLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(
                  data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                  space: space, bitmapInfo: info
              ),
              let address = context.data
        else { throw .outOfMemory }
        let area = CGRect(x: 0, y: 0, width: width, height: height)
        context.setFillColor(CGColor(red: paper, green: paper, blue: paper, alpha: 1))
        context.fill(area)
        context.draw(image, in: area)
        // The pixels live as long as the context.
        self = try withExtendedLifetime(context) { () throws(RCQRError) in
            try CodeReading(
                pixels: UnsafeRawBufferPointer(start: address, count: height * context.bytesPerRow),
                width: width, height: height, stride: context.bytesPerRow, format: RCQR_FORMAT_RGBX
            )
        }
    }
}
