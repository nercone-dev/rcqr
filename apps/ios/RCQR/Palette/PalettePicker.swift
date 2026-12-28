import SwiftUI

/// Chooses among the palettes of RCQR and those of the user.
struct PalettePicker: View {
    @Binding var colors: PaletteColors
    /// The option that was chosen last, as several can have the same colors.
    @Binding var chosen: String?
    /// Called with a palette that is to be edited.
    let edit: (CustomPalette) -> Void
    @Environment(Library.self) private var library

    private static let other: String = "other"

    private struct Option: Identifiable {
        let id: String
        let name: String
        let colors: PaletteColors
        var custom: CustomPalette?
    }

    private var options: [Option] {
        let known = [
            Option(id: "dark", name: String(localized: "Dark"), colors: .dark),
            Option(id: "light", name: String(localized: "Light"), colors: .light),
            Option(id: "vivid", name: String(localized: "Vivid"), colors: .vivid),
        ] + library.palettes.map { Option(id: $0.id.uuidString, name: $0.name, colors: $0.colors, custom: $0) }
        if known.contains(where: { $0.colors == colors }) { return known }
        // Those of a saved code whose palette was deleted or changed since.
        return known + [Option(id: Self.other, name: String(localized: "Other"), colors: colors)]
    }

    var body: some View {
        let options = options
        let matching = options.filter { $0.colors == colors }
        let current = matching.first { $0.id == chosen } ?? matching.first
        VStack(alignment: .leading, spacing: 8) {
            Text("Palette").font(.headline).accessibilityAddTraits(.isHeader)
            ScrollViewReader { scroll in
                ScrollView(.horizontal) {
                    HStack(alignment: .top, spacing: 8) {
                        ForEach(options) { option in
                            PaletteTile(name: Text(option.name), isChosen: option.id == current?.id) {
                                colors = option.colors
                                chosen = option.id
                            } picture: {
                                PaletteSwatch(colors: option.colors)
                            }
                        }
                        PaletteTile(name: Text("New"), isChosen: false) {
                            edit(CustomPalette(name: String(localized: "My palette"), colors: colors))
                        } picture: {
                            Image(systemName: "plus")
                                .font(.title2)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                .background(Color(.secondarySystemGroupedBackground))
                        }
                    }
                }
                .scrollIndicators(.hidden)
                .scrollClipDisabled()
                .onChange(of: current?.id) { _, id in withAnimation { scroll.scrollTo(id) } }
            }
            if let current {
                Group {
                    if let custom = current.custom {
                        Button("Edit this palette", systemImage: "pencil") { edit(custom) }
                    } else {
                        Button("Customize a copy", systemImage: "pencil") {
                            let name = current.id == Self.other
                                ? String(localized: "My palette") : String(localized: "\(current.name) copy")
                            edit(CustomPalette(name: name, colors: current.colors))
                        }
                    }
                }
                .buttonStyle(.bordered)
                .buttonBorderShape(.capsule)
                .controlSize(.large)
                .padding(.top, 4)
            }
        }
    }
}
