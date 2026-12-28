// Draws the app icon: `swift Scripts/make-icons.swift RCQR/Assets.xcassets/AppIcon.appiconset`
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Four finder patterns: the front of a code, and each of its layers.
struct Icon {
    let name: String
    /// `nil` leaves the background to the system.
    let background: [CGFloat]?
    /// Top left, top right, bottom left, bottom right.
    let patterns: [[CGFloat]]

    static let side: Int = 1024
    static let all: [Icon] = {
        let white: [CGFloat] = [255, 255, 255]
        let colors: [[CGFloat]] = [white, [76, 113, 174], [210, 51, 55], [75, 143, 92]]
        let grays: [[CGFloat]] = [white, [150, 150, 150], [120, 120, 120], [180, 180, 180]]
        return [
            Icon(name: "AppIcon", background: [24, 24, 24], patterns: colors),
            Icon(name: "AppIcon-dark", background: nil, patterns: colors),
            Icon(name: "AppIcon-tinted", background: [0, 0, 0], patterns: grays),
        ]
    }()

    func write(to folder: URL) {
        let info = background == nil ? CGImageAlphaInfo.premultipliedLast : .noneSkipLast
        let context = CGContext(
            data: nil, width: Self.side, height: Self.side, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: info.rawValue
        )!
        func fill(_ color: [CGFloat], _ rectangles: [CGRect]) {
            context.setFillColor(red: color[0] / 255, green: color[1] / 255, blue: color[2] / 255, alpha: 1)
            context.addRects(rectangles)
            context.fillPath(using: .evenOdd)
        }
        if let background { fill(background, [CGRect(x: 0, y: 0, width: Self.side, height: Self.side)]) }
        // Two patterns of seven modules and one between them, in the middle.
        let unit: CGFloat = 44
        let start = (CGFloat(Self.side) - 15 * unit) / 2
        for (i, color) in patterns.enumerated() {
            let x = start + CGFloat(i % 2) * 8 * unit
            // Core Graphics counts from the bottom.
            let y = start + CGFloat(1 - i / 2) * 8 * unit
            let square = { (inset: CGFloat) in
                CGRect(x: x, y: y, width: 7 * unit, height: 7 * unit).insetBy(dx: inset * unit, dy: inset * unit)
            }
            fill(color, [square(0), square(1)])
            fill(color, [square(2)])
        }
        let file = folder.appending(path: "\(name).png") as CFURL
        let destination = CGImageDestinationCreateWithURL(file, UTType.png.identifier as CFString, 1, nil)!
        CGImageDestinationAddImage(destination, context.makeImage()!, nil)
        precondition(CGImageDestinationFinalize(destination))
    }
}

let folder = URL(filePath: CommandLine.arguments[1])
for icon in Icon.all { icon.write(to: folder) }
