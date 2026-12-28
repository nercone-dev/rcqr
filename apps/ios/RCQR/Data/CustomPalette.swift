import Foundation

/// Colors that the user has put together and named.
nonisolated struct CustomPalette: Hashable, Codable, Identifiable, Sendable {
    var id: UUID = UUID()
    var name: String
    var colors: PaletteColors
}
