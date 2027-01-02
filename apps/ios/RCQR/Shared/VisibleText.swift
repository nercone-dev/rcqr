import Foundation

/// Texts of codes as they can be shown without misleading anybody.
nonisolated enum VisibleText {
    /// The text with characters that hide or reorder others written out, as `\u{202E}`.
    static func of(_ text: String) -> String {
        var out = String.UnicodeScalarView()
        for scalar in text.unicodeScalars {
            if isMisleading(scalar) {
                out.append(contentsOf: "\\u{\(String(scalar.value, radix: 16, uppercase: true))}".unicodeScalars)
            } else {
                out.append(scalar)
            }
        }
        return String(out)
    }

    /// Bytes in hexadecimal digits.
    static func hex(_ data: Data) -> String {
        data.map { String(format: "%02X", $0) }.joined(separator: " ")
    }

    /// Whether nobody sees a character, though it belongs to emoji, names and some scripts:
    /// the joiners and the variation selectors.
    static func isSelectorOrJoiner(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.value {
        case 0x200C ... 0x200D, 0xFE00 ... 0xFE0F, 0xE0100 ... 0xE01EF: true
        default: false
        }
    }

    private static func isMisleading(_ scalar: Unicode.Scalar) -> Bool {
        if isSelectorOrJoiner(scalar) { return false }
        switch scalar {
        case "\n", "\t": return false
        // Separators of lines and paragraphs, marks of direction, annotations, and an empty pattern of Braille.
        case "\u{2028}", "\u{2029}", "\u{200E}", "\u{200F}", "\u{061C}", "\u{2800}": return true
        default:
            let properties = scalar.properties
            return properties.generalCategory == .control || properties.isDefaultIgnorableCodePoint
                || (0x202A ... 0x202E).contains(scalar.value) || (0x2066 ... 0x2069).contains(scalar.value)
                || (0xFFF9 ... 0xFFFB).contains(scalar.value)
        }
    }
}
