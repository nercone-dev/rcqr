import SwiftUI

/// The button that saves a code, and tells whether it is saved.
struct SaveButton: View {
    let isSaved: Bool
    let action: () -> Void

    var body: some View {
        Button(isSaved ? "Saved" : "Save", systemImage: isSaved ? "bookmark.fill" : "bookmark", action: action)
            .disabled(isSaved)
    }
}
