import SwiftUI

/// A code in a list of several, with the number that it has in the picture.
struct CodeRow: View {
    /// `nil` if there is no other.
    let number: Int?
    let reading: CodeReading
    /// What `reading.preview` gives.
    let preview: String

    var body: some View {
        HStack(spacing: 12) {
            if let number {
                Text(verbatim: String(number))
                    .font(.headline.monospacedDigit())
                    .foregroundStyle(.white)
                    .frame(minWidth: 36, minHeight: 36)
                    .background(Color(.prominentButton), in: .circle)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(reading.isLayered ? "RCQR" : "QR code").font(.headline)
                if let text = reading.text, text.isEmpty {
                    Text("This code is empty.")
                } else {
                    Text(verbatim: preview).lineLimit(2)
                }
            }
            Spacer(minLength: 0)
            Image(systemName: "chevron.right").foregroundStyle(.secondary)
        }
        .contentShape(.rect)
    }
}

extension CodeReading {
    /// The text as it can be shown, or the bytes if there is none.
    var preview: String { text.map(VisibleText.of) ?? VisibleText.hex(data) }
}
