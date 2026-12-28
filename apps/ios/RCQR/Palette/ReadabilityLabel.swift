import SwiftUI

/// Tells who can read a code in some colors.
struct ReadabilityLabel: View {
    let readability: PaletteColors.Readability

    var body: some View {
        Label {
            Text(text)
        } icon: {
            Image(systemName: symbol).foregroundStyle(color)
        }
        .onChange(of: readability) {
            AccessibilityNotification.Announcement(String(localized: text)).post()
        }
    }

    private var text: LocalizedStringResource {
        switch readability {
        case .everyone: "Ordinary QR code readers can read it, too"
        case .readersOfRCQR: "Some QR code readers cannot read it"
        case .nobody: "Cannot be used: the colors are too similar"
        }
    }

    private var symbol: String {
        switch readability {
        case .everyone: "checkmark.circle.fill"
        case .readersOfRCQR: "exclamationmark.triangle.fill"
        case .nobody: "xmark.octagon.fill"
        }
    }

    private var color: Color {
        switch readability {
        case .everyone: .green
        case .readersOfRCQR: .orange
        case .nobody: .red
        }
    }
}
