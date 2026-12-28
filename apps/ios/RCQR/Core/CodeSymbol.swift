import CRCQR
import CoreGraphics
import Foundation

/// An RCQR for a text. It never changes, so threads can share it.
nonisolated final class CodeSymbol: @unchecked Sendable {
    /// The width of the margin, in modules.
    static let quietZone: Int = 4

    let colors: PaletteColors
    /// The number of modules on each side.
    let size: Int
    private let handle: OpaquePointer

    init(text: String, colors: PaletteColors, errorCorrection: ErrorCorrection) throws(RCQRError) {
        var palette = colors.palette
        var handle: OpaquePointer?
        let bytes = Array(text.utf8)
        try RCQRError.check(bytes.withUnsafeBufferPointer { bytes in
            // An empty array has no address, which the library does not take for a text.
            let empty: UInt8 = 0
            return withUnsafePointer(to: empty) { empty in
                rcqr_symbol_new(bytes.baseAddress ?? empty, bytes.count, &palette, errorCorrection.level, &handle)
            }
        })
        guard let handle else { throw .failure }
        self.handle = handle
        self.colors = colors
        size = rcqr_symbol_size(handle)
    }

    deinit {
        rcqr_symbol_free(handle)
    }

    func svg() throws(RCQRError) -> Data {
        try RCQRError.bytes { rcqr_symbol_svg(handle, Self.quietZone, $0) }
    }

    /// A PNG image with sides of at least `side` pixels.
    func png(side: Int) throws(RCQRError) -> Data {
        let modules = size + 2 * Self.quietZone
        let moduleSize = max((side + modules - 1) / modules, 1)
        return try RCQRError.bytes { rcqr_symbol_png(handle, moduleSize, Self.quietZone, $0) }
    }

    /// An image with one pixel per module, and the margin.
    func image() throws(RCQRError) -> CGImage {
        let modules = try RCQRError.bytes { rcqr_symbol_colors(handle, $0) }
        let side = size + 2 * Self.quietZone
        let margin = [colors.background.red, colors.background.green, colors.background.blue]
        var pixels = Data(capacity: side * side * 3)
        for row in 0 ..< side {
            for column in 0 ..< side {
                let (y, x) = (row - Self.quietZone, column - Self.quietZone)
                if (0 ..< size).contains(y), (0 ..< size).contains(x) {
                    let start = (y * size + x) * 3
                    pixels.append(modules[start ..< start + 3])
                } else {
                    pixels.append(contentsOf: margin)
                }
            }
        }
        guard let provider = CGDataProvider(data: pixels as CFData),
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let image = CGImage(
                  width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 24, bytesPerRow: side * 3,
                  space: space, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.none.rawValue),
                  provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent
              )
        else { throw .failure }
        return image
    }
}
