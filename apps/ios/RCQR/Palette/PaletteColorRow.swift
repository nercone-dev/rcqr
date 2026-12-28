import SwiftUI

/// Edits one color with the color picker of the system.
struct PaletteColorRow: View {
    let name: LocalizedStringKey
    @Binding var color: RGB
    @Environment(\.self) private var environment

    init(_ name: LocalizedStringKey, color: Binding<RGB>) {
        self.name = name
        _color = color
    }

    var body: some View {
        ColorPicker(
            selection: Binding { color.color } set: { color = RGB($0.resolve(in: environment)) },
            supportsOpacity: false
        ) {
            VStack(alignment: .leading) {
                Text(name)
                Text(verbatim: color.hex)
                    .font(.footnote.monospaced())
                    .foregroundStyle(.secondary)
            }
        }
    }
}
