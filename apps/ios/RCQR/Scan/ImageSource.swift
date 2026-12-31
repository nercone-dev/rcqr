import CoreGraphics
import Foundation
import ImageIO

/// An image and all the codes in it.
nonisolated struct ReadImage: @unchecked Sendable {
    /// Never changed, so threads can share it.
    let image: CGImage
    let readings: [CodeReading]
}

/// Reads the code in an image file.
nonisolated enum ImageSource {
    /// Larger images are made smaller: a code takes a few pixels per module only. By the
    /// number of pixels, not by a side, as a long screenshot is narrow already.
    static let maxPixels: Double = 32_000_000

    /// The contents of a file that the user has chosen.
    @concurrent
    static func load(_ file: URL) async throws -> Data {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        return try Data(contentsOf: file)
    }

    @concurrent
    static func read(_ data: Data) async throws(RCQRError) -> ReadImage {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Double,
              let height = properties[kCGImagePropertyPixelHeight] as? Double,
              width >= 1, height >= 1
        else { throw .image }
        let scale = min((maxPixels / (width * height)).squareRoot(), 1)
        // As a "thumbnail", an image is turned as its metadata say, and never held in its full size.
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int((max(width, height) * scale).rounded(.up)),
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { throw .image }
        return ReadImage(image: image, readings: try CodeReading.all(image: image))
    }
}
