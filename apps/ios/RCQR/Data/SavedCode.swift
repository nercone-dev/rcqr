import Foundation

/// A code that the user has saved.
nonisolated struct SavedCode: Hashable, Codable, Identifiable, Sendable {
    var id: UUID = UUID()
    var date: Date = Date()
    var draft: Draft
}
