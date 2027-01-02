import CRCQR
import CoreGraphics
import CoreVideo
import Foundation

/// What was read from an image.
nonisolated struct CodeReading: Codable, Equatable, Sendable {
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

    /// A function of the library that reads pixels: these and their number of bytes, the width, the
    /// height, the bytes from one row to the next, their format, and where the readings go.
    typealias Reader = (
        UnsafePointer<UInt8>?, Int, Int, Int, Int, rcqr_format, UnsafeMutablePointer<OpaquePointer?>
    ) -> rcqr_status

    /// The codes in an image with their numbers.
    private static func all(
        pixels: UnsafeRawBufferPointer, width: Int, height: Int, stride: Int, format: rcqr_format, reader: Reader
    ) throws(RCQRError) -> [(id: UInt64, reading: CodeReading)] {
        var handle: OpaquePointer?
        try RCQRError.check(reader(
            pixels.bindMemory(to: UInt8.self).baseAddress, pixels.count, width, height, stride, format, &handle
        ))
        guard let handle else { throw .failure }
        defer { rcqr_readings_free(handle) }
        var readings: [(id: UInt64, reading: CodeReading)] = []
        for index in 0 ..< rcqr_readings_count(handle) {
            guard let item = rcqr_readings_get(handle, index) else { throw .failure }
            readings.append((rcqr_readings_id(handle, index), try CodeReading(handle: item)))
        }
        return readings
    }

    private init(handle: OpaquePointer) throws(RCQRError) {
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
    static func all(frame: CVPixelBuffer, reader: Reader) throws(RCQRError) -> [(id: UInt64, reading: CodeReading)] {
        guard CVPixelBufferGetPixelFormatType(frame) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(frame, .readOnly) == kCVReturnSuccess
        else { throw .failure }
        defer { CVPixelBufferUnlockBaseAddress(frame, .readOnly) }
        guard let address = CVPixelBufferGetBaseAddress(frame) else { throw .failure }
        let (height, stride) = (CVPixelBufferGetHeight(frame), CVPixelBufferGetBytesPerRow(frame))
        return try all(
            pixels: UnsafeRawBufferPointer(start: address, count: height * stride),
            width: CVPixelBufferGetWidth(frame), height: height, stride: stride, format: RCQR_FORMAT_BGRX, reader: reader
        )
    }

    /// Reads an image. What is transparent counts as white, or as black if there is no code then.
    static func all(image: CGImage) throws(RCQRError) -> [CodeReading] {
        do throws(RCQRError) {
            return try all(image: image, paper: 1)
        } catch .notFound where ![.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo) {
            guard !Task.isCancelled else { throw .failure }
            return try all(image: image, paper: 0)
        }
    }

    private static func all(image: CGImage, paper: CGFloat) throws(RCQRError) -> [CodeReading] {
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
        return try withExtendedLifetime(context) { () throws(RCQRError) in
            let readings = try all(
                pixels: UnsafeRawBufferPointer(start: address, count: height * context.bytesPerRow),
                width: width, height: height, stride: context.bytesPerRow, format: RCQR_FORMAT_RGBX, reader: rcqr_read_all
            )
            guard !readings.isEmpty else { throw .notFound }
            return readings.map(\.reading)
        }
    }
}
