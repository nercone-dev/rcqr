import CoreGraphics
import CoreVideo
import Foundation
import ImageIO
import Synchronization
import Testing
@testable import RCQR

nonisolated struct CoreTests {
    static let presets: [PaletteColors] = [.dark, .light, .vivid]
    static let text: String = "https://nercone.dev/ 日本語"

    @Test(arguments: presets, ErrorCorrection.allCases)
    func imagesAreReadBack(colors: PaletteColors, errorCorrection: ErrorCorrection) async throws {
        let symbol = try CodeSymbol(text: Self.text, colors: colors, errorCorrection: errorCorrection)
        let reading = try await ImageSource.read(try symbol.png(side: 512)).readings[0]
        #expect(reading.text == Self.text)
        #expect(reading.data == Data(Self.text.utf8))
        #expect(reading.isLayered)
        #expect(reading.corners.count == 4)
    }

    @Test func twoCopiesKeepTheirOwnCorners() throws {
        let image = try CodeSymbol(text: Self.text, colors: .light, errorCorrection: .medium).image()
        let side = image.width * 5
        let context = try #require(CGContext(
            data: nil, width: side * 2, height: side, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
        ))
        context.interpolationQuality = .none
        for x in [0, side] { context.draw(image, in: CGRect(x: x, y: 0, width: side, height: side)) }
        let readings = try CodeReading.all(image: #require(context.makeImage()))
        try #require(readings.count == 2)
        #expect(readings.map(\.text) == [Self.text, Self.text])
        #expect(readings[0].corners[0].x < CGFloat(side))
        #expect(readings[1].corners[0].x > CGFloat(side))
    }

    @Test func pngHasAtLeastTheWidthAskedFor() async throws {
        let symbol = try CodeSymbol(text: "a", colors: .dark, errorCorrection: .low)
        let png = try symbol.png(side: 1024)
        let source = try #require(CGImageSourceCreateWithData(png as CFData, nil))
        let image = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        #expect(image.width >= 1024 && image.width == image.height)
    }

    @Test func svgIsAnImage() throws {
        let svg = try CodeSymbol(text: "a", colors: .light, errorCorrection: .low).svg()
        #expect(String(decoding: svg, as: UTF8.self).hasPrefix("<svg"))
    }

    @Test func previewsHaveOnePixelPerModule() throws {
        let symbol = try CodeSymbol(text: Self.text, colors: .dark, errorCorrection: .medium)
        #expect(try symbol.image().width == symbol.size + 8)
    }

    /// A frame as the camera gives it: blue first, with bytes after each row.
    @Test func framesAreReadWithTheirCorners() throws {
        let symbol = try CodeSymbol(text: Self.text, colors: .dark, errorCorrection: .medium)
        let image = try symbol.image()
        var buffer: CVPixelBuffer?
        CVPixelBufferCreate(nil, 1280, 720, kCVPixelFormatType_32BGRA, nil, &buffer)
        let frame = try #require(buffer)
        CVPixelBufferLockBaseAddress(frame, [])
        let context = try #require(CGContext(
            data: CVPixelBufferGetBaseAddress(frame), width: 1280, height: 720, bitsPerComponent: 8,
            bytesPerRow: CVPixelBufferGetBytesPerRow(frame), space: CGColorSpace(name: CGColorSpace.sRGB)!,
            bitmapInfo: CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
        ))
        context.setFillColor(gray: 0.5, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: 1280, height: 720))
        context.interpolationQuality = .none
        let side = CGFloat(image.width * 8)
        context.draw(image, in: CGRect(x: 640, y: 720 - 100 - side, width: side, height: side))
        CVPixelBufferUnlockBaseAddress(frame, [])

        let sight = try #require(Camera().sights(of: frame).first)
        #expect(sight.reading.text == Self.text)
        let (near, far) = (CGPoint(x: 672, y: 132), CGFloat(symbol.size * 8))
        let expected = [
            near, CGPoint(x: near.x + far, y: near.y), CGPoint(x: near.x + far, y: near.y + far),
            CGPoint(x: near.x, y: near.y + far),
        ]
        for (corner, place) in zip(sight.corners, expected) {
            #expect(hypot(corner.x * 1280 - place.x, corner.y * 720 - place.y) < 2)
        }
    }

    /// A long search for a code: each frame must leave nothing behind.
    @Test func thousandsOfFramesAreProcessed() throws {
        var buffer: CVPixelBuffer?
        CVPixelBufferCreate(nil, 32, 32, kCVPixelFormatType_32BGRA, nil, &buffer)
        let frame = try #require(buffer)
        let camera = Camera()
        let count = Atomic<Int>(0)
        camera.start { event in
            if case .sight = event { count.add(1, ordering: .relaxed) }
        }
        for _ in 0 ..< 50_000 { autoreleasepool { _ = camera.process(frame) } }
        camera.stop()
        camera.process(frame)
        #expect(count.load(ordering: .relaxed) == 50_000)
    }

    /// Dark modules on nothing, and light ones, which cannot be seen on white.
    @Test(arguments: [0.0, 1.0])
    func codesOnNothingAreRead(gray: Double) async throws {
        let code = try CodeSymbol(text: Self.text, colors: .light, errorCorrection: .medium)
        let modules = try code.image()
        let context = try #require(CGContext(
            data: nil, width: modules.width * 6, height: modules.width * 6, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ))
        let pixels = try #require(modules.dataProvider?.data as Data?)
        context.setFillColor(gray: gray, alpha: 1)
        for y in 0 ..< modules.width {
            for x in 0 ..< modules.width where pixels[(y * modules.width + x) * 3] == PaletteColors.light.front.red {
                context.fill(CGRect(x: x * 6, y: (modules.width - 1 - y) * 6, width: 6, height: 6))
            }
        }
        #expect(try CodeReading.all(image: try #require(context.makeImage())).first?.text == Self.text)
    }

    @Test func codesInLongImagesAreRead() async throws {
        let code = try CodeSymbol(text: Self.text, colors: .light, errorCorrection: .medium).image()
        let context = try #require(CGContext(
            data: nil, width: 1170, height: 30000, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
        ))
        context.setFillColor(gray: 1, alpha: 1)
        context.fill(CGRect(x: 0, y: 0, width: 1170, height: 30000))
        context.interpolationQuality = .none
        context.draw(code, in: CGRect(x: 100, y: 20000, width: code.width * 5, height: code.width * 5))
        let data = NSMutableData()
        let png = try #require(CGImageDestinationCreateWithData(data, "public.png" as CFString, 1, nil))
        CGImageDestinationAddImage(png, try #require(context.makeImage()), nil)
        #expect(CGImageDestinationFinalize(png))
        #expect(try await ImageSource.read(data as Data).readings.first?.text == Self.text)
    }

    @Test func failuresAreTold() async throws {
        #expect(throws: RCQRError.capacity) {
            try CodeSymbol(text: String(repeating: "a", count: 5000), colors: .dark, errorCorrection: .high)
        }
        let color = RGB(1, 2, 3)
        let same = PaletteColors(front: color, background: color, red: color, green: color, blue: color)
        #expect(throws: RCQRError.palette) {
            try CodeSymbol(text: "a", colors: same, errorCorrection: .low)
        }
        await #expect(throws: RCQRError.image) { try await ImageSource.read(Data([1, 2, 3])) }
    }

    @Test func palettesTellWhoCanReadThem() {
        #expect(PaletteColors.dark.readability == .everyone)
        #expect(PaletteColors.light.readability == .everyone)
        #expect(PaletteColors.vivid.readability == .readersOfRCQR)
        var same = PaletteColors.dark
        same.red = same.green
        #expect(same.readability == .nobody)
    }

    @Test func colorsHaveHexadecimalNames() {
        #expect(RGB(hex: "#0A141E") == RGB(10, 20, 30))
        #expect(RGB(hex: "0a141e")?.hex == "#0A141E")
        for wrong in ["", "#12345", "#1234567", "+12345", "#12345g", "１２３４５６"] {
            #expect(RGB(hex: wrong) == nil)
        }
    }
}
