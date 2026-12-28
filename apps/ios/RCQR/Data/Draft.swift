import Foundation

/// What a code is made from.
nonisolated struct Draft: Hashable, Codable, Sendable {
    var text: String = ""
    var colors: PaletteColors = .dark
    var errorCorrection: ErrorCorrection = .medium

    /// By the bytes of the text, which make the code: Swift takes texts for equal that only look the same.
    static func == (a: Draft, b: Draft) -> Bool {
        a.text.utf8.elementsEqual(b.text.utf8) && a.colors == b.colors && a.errorCorrection == b.errorCorrection
    }

    func hash(into hasher: inout Hasher) {
        hasher.combine(Array(text.utf8))
        hasher.combine(colors)
        hasher.combine(errorCorrection)
    }
}
