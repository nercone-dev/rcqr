import CRCQR

/// The colors of a code: the dark modules of the QR code (the front), the
/// background, and the three half-transparent layers between them.
nonisolated struct PaletteColors: Hashable, Codable, Sendable {
    var front: RGB
    var background: RGB
    var red: RGB
    var green: RGB
    var blue: RGB

    /// Who can be expected to read a code in these colors.
    enum Readability: Sendable {
        /// Ordinary QR code readers and RCQR readers.
        case everyone
        /// Only RCQR readers.
        case readersOfRCQR
        /// Nobody: the colors cannot be told apart.
        case nobody
    }

    static let dark = PaletteColors(preset: RCQR_PRESET_DARK)
    static let light = PaletteColors(preset: RCQR_PRESET_LIGHT)
    static let vivid = PaletteColors(preset: RCQR_PRESET_VIVID)

    init(front: RGB, background: RGB, red: RGB, green: RGB, blue: RGB) {
        (self.front, self.background) = (front, background)
        (self.red, self.green, self.blue) = (red, green, blue)
    }

    private init(preset: rcqr_preset) {
        var palette = rcqr_palette()
        let status = rcqr_palette_preset(preset, &palette)
        precondition(status == RCQR_OK, "the presets exist")
        let color = { (value: (UInt8, UInt8, UInt8)) in RGB(value.0, value.1, value.2) }
        self.init(
            front: color(palette.front),
            background: color(palette.background),
            red: color(palette.layers.0),
            green: color(palette.layers.1),
            blue: color(palette.layers.2)
        )
    }

    var palette: rcqr_palette {
        let part = { (color: RGB) in (color.red, color.green, color.blue) }
        return rcqr_palette(
            front: part(front),
            background: part(background),
            layers: (part(red), part(green), part(blue))
        )
    }

    var readability: Readability {
        var palette = palette
        var compatible = false
        guard rcqr_palette_check(&palette, &compatible) == RCQR_OK else { return .nobody }
        return compatible ? .everyone : .readersOfRCQR
    }
}
