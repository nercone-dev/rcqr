import SwiftUI

/// A palette to choose, or the button for a new one.
struct PaletteTile<Picture: View>: View {
    let name: Text
    let isChosen: Bool
    let action: () -> Void
    @ViewBuilder let picture: Picture
    @ScaledMetric(relativeTo: .subheadline) private var side: CGFloat = 64

    var body: some View {
        Button(action: action) {
            VStack(spacing: 8) {
                picture
                    .frame(width: side, height: side)
                    .clipShape(.rect(cornerRadius: 16))
                    .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(.quaternary) }
                    .padding(4)
                    .overlay {
                        RoundedRectangle(cornerRadius: 20).strokeBorder(.tint, lineWidth: isChosen ? 3 : 0)
                    }
                name
                    .font(.subheadline)
                    .fontWeight(isChosen ? .semibold : .regular)
                    .foregroundStyle(isChosen ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                    .lineLimit(2)
                    .multilineTextAlignment(.center)
            }
            .frame(minWidth: 72, maxWidth: side * 1.5)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isChosen ? [.isButton, .isSelected] : .isButton)
    }
}
