import CoreGraphics
import CoreTransferable
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// An image and all the codes in it.
nonisolated struct ReadImage: @unchecked Sendable {
    /// Never changed, so threads can share it.
    let image: CGImage
    let readings: [CodeReading]
}

/// A photo as the file that the system gives, so that its size is known before it is in the memory.
nonisolated struct PhotoFile: Transferable {
    let data: Data

    static var transferRepresentation: some TransferRepresentation {
        // The file is gone once this has ended.
        FileRepresentation(importedContentType: .image) { PhotoFile(data: try await ImageSource.load($0.file)) }
    }
}

/// Reads the code in an image file.
nonisolated enum ImageSource {
    /// Larger images are made smaller: a code takes a few pixels per module only. By the
    /// number of pixels, not by a side, as a long screenshot is narrow already.
    static let maxPixels: Double = 32_000_000
    /// No usual image has more bytes.
    static let maxBytes: Int = 1 << 27
    /// The most pixels that an image may have before it is made smaller. A file of some hundred
    /// kilobytes can have billions, for which the system would take gigabytes of memory.
    static let maxSourcePixels: Double = 200_000_000
    /// The same for the kinds of images that the system decodes as a whole, with up to 8 bytes per pixel.
    static let maxWholePixels: Double = 64_000_000
    /// The kinds that it makes smaller while it decodes them.
    private static let reducible: Set<String> = [UTType.jpeg, .heic, .heif, .png].reduce(into: []) { $0.insert($1.identifier) }

    /// Reads one image at a time, as each takes much memory, also after it was given up.
    private actor Turn {
        func read(_ data: Data) throws(RCQRError) -> ReadImage { try ImageSource.image(in: data) }
    }

    private static let turn: Turn = Turn()

    /// The contents of a file that the user has chosen.
    @concurrent
    static func load(_ file: URL) async throws -> Data {
        let isScoped = file.startAccessingSecurityScopedResource()
        defer { if isScoped { file.stopAccessingSecurityScopedResource() } }
        if let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size > maxBytes { throw RCQRError.tooLarge }
        return try Data(contentsOf: file)
    }

    /// Fails early if the task was cancelled, whose result nobody uses.
    static func read(_ data: Data) async throws(RCQRError) -> ReadImage {
        try await turn.read(data)
    }

    private static func image(in data: Data) throws(RCQRError) -> ReadImage {
        guard !Task.isCancelled else { throw .failure }
        guard data.count <= maxBytes else { throw .tooLarge }
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Double,
              let height = properties[kCGImagePropertyPixelHeight] as? Double,
              width >= 1, height >= 1
        else { throw .image }
        let isReducible = (CGImageSourceGetType(source) as String?).map(reducible.contains) ?? false
        guard width * height <= (isReducible ? maxSourcePixels : maxWholePixels) else { throw .tooLarge }
        let scale = min((maxPixels / (width * height)).squareRoot(), 1)
        // As a "thumbnail", an image is turned as its metadata say.
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: Int((max(width, height) * scale).rounded(.up)),
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { throw .image }
        guard !Task.isCancelled else { throw .failure }
        return ReadImage(image: image, readings: try CodeReading.all(image: image))
    }
}
