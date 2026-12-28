import SwiftUI

/// Puts the colors of a palette together.
struct PaletteEditor: View {
    /// The text of the code that shows the colors.
    let sample: String
    /// Called with the palette once it was saved.
    let finish: (CustomPalette) -> Void
    /// Called once the palette was deleted, with a note about it.
    let deleted: (Notice) -> Void
    @State private var palette: CustomPalette
    @State private var notice: Notice?
    @State private var isLeaving: Bool = false
    @State private var isDeleting: Bool = false
    @Environment(Library.self) private var library
    @Environment(\.dismiss) private var dismiss
    @Environment(\.verticalSizeClass) private var heightClass
    private let original: CustomPalette

    private static let nameLength: Int = 40
    /// A long text gives a preview whose colors are hard to see.
    private static let sampleLength: Int = 60

    init(
        palette: CustomPalette, sample: String, finish: @escaping (CustomPalette) -> Void,
        deleted: @escaping (Notice) -> Void
    ) {
        _palette = State(initialValue: palette)
        original = palette
        self.sample = sample.isEmpty ? "RCQR" : String(sample.prefix(Self.sampleLength))
        self.finish = finish
        self.deleted = deleted
    }

    /// Whether the preview is beside the form, as there is no room above it.
    private var isLow: Bool { heightClass == .compact }

    private var isSaved: Bool { library.palettes.contains { $0.id == palette.id } }

    var body: some View {
        let readability = palette.colors.readability
        NavigationStack {
            Form {
                Section { ReadabilityLabel(readability: readability) }
                Section("Name") {
                    TextField("Name", text: $palette.name)
                        .onChange(of: palette.name) {
                            if palette.name.count > Self.nameLength {
                                palette.name = String(palette.name.prefix(Self.nameLength))
                            }
                        }
                }
                Section("Colors") {
                    PaletteColorRow("Code", color: $palette.colors.front)
                    PaletteColorRow("Background", color: $palette.colors.background)
                }
                Section {
                    PaletteColorRow("Red layer", color: $palette.colors.red)
                    PaletteColorRow("Green layer", color: $palette.colors.green)
                    PaletteColorRow("Blue layer", color: $palette.colors.blue)
                } header: {
                    Text("Layers")
                } footer: {
                    Text("The layers lie behind the code at half opacity, and repeat it. Choose colors that clearly differ from each other, and that are nearer to the background than to the code.")
                }
                if isSaved { deletion }
            }
            // It stays while the form is scrolled, and above the color picker.
            .safeAreaInset(edge: .top, spacing: 0) {
                if !isLow {
                    preview(readability)
                        .frame(maxWidth: 130)
                        .padding(.vertical, 12)
                        .frame(maxWidth: .infinity)
                        .background(Color(.systemGroupedBackground))
                }
            }
            .safeAreaInset(edge: .leading, spacing: 0) {
                if isLow {
                    preview(readability)
                        .frame(maxWidth: 220)
                        .padding(.horizontal, 12)
                        .frame(maxHeight: .infinity)
                        .background(Color(.systemGroupedBackground))
                }
            }
            .navigationTitle(isSaved ? "Edit palette" : "New palette")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") {
                        if palette == original { dismiss() } else { isLeaving = true }
                    }
                    .confirmationDialog("Discard your changes?", isPresented: $isLeaving, titleVisibility: .visible) {
                        Button("Discard", role: .destructive) { dismiss() }
                        Button("Keep editing", role: .cancel) {}
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", action: save).disabled(readability == .nobody)
                }
            }
            .notice($notice)
        }
        .interactiveDismissDisabled(palette != original)
        .onDismissalAttempt { isLeaving = true }
    }

    private var deletion: some View {
        Section {
            Button("Delete this palette", role: .destructive) { isDeleting = true }
                .confirmationDialog("Delete this palette", isPresented: $isDeleting) {
                    Button("Delete", role: .destructive, action: delete)
                } message: {
                    Text("Codes that you saved in these colors keep them.")
                }
        }
    }

    private func preview(_ readability: PaletteColors.Readability) -> some View {
        Group {
            if readability == .nobody {
                // There is no code in these colors, but they can be seen.
                PaletteSwatch(colors: palette.colors).aspectRatio(1, contentMode: .fit)
            } else {
                CodePreview(draft: Draft(text: sample, colors: palette.colors))
            }
        }
        .clipShape(.rect(cornerRadius: 20))
    }

    private func save() {
        var palette = palette
        palette.name = palette.name.trimmingCharacters(in: .whitespacesAndNewlines)
        if palette.name.isEmpty { palette.name = String(localized: "My palette") }
        let result = library.attempt({ try $0.save(palette) }, success: "Added to Saved")
        guard result.kind == .success else {
            notice = result
            return
        }
        finish(palette)
        dismiss()
    }

    private func delete() {
        let result = library.attempt({ try $0.remove(palette) }, success: "Deleted “\(original.name)”")
        guard result.kind == .success else {
            notice = result
            return
        }
        deleted(result)
        dismiss()
    }
}
