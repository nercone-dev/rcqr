import SwiftUI

struct SavedRow: View {
    let code: SavedCode
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // Beside the picture, large letters would have no room.
        let layout = typeSize.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12))
            : AnyLayout(HStackLayout(spacing: 16))
        layout {
            CodePreview(draft: code.draft)
                .frame(width: 72, height: 72)
                .clipShape(.rect(cornerRadius: 12))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: VisibleText.of(code.draft.text)).lineLimit(typeSize.isAccessibilitySize ? 4 : 2)
                Group {
                    Text(code.date, format: .dateTime.year().month().day().hour().minute())
                    Text("Error correction \(code.draft.errorCorrection.rawValue)")
                }
                .font(.footnote)
                .foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
