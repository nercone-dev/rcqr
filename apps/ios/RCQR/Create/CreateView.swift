import SwiftUI

/// Makes a code from a text.
struct CreateView: View {
    @Binding var draft: Draft
    @Binding var chosenPalette: String?
    /// Whether the palette editor is open, until it is out of sight.
    @Binding var isEditing: Bool
    @Environment(Library.self) private var library
    @Environment(\.openURL) private var openURL
    @Environment(\.horizontalSizeClass) private var widthClass
    @Environment(\.verticalSizeClass) private var heightClass
    @State private var result: Result<CodeSymbol, RCQRError>?
    /// What the result is for. It can be a moment behind what is typed.
    @State private var made: Draft = Draft()
    @State private var edited: CustomPalette?
    @State private var notice: Notice?
    @State private var isPhotoAccessMissing: Bool = false
    @FocusState private var isTyping: Bool

    private var symbol: CodeSymbol? {
        draft.text.isEmpty ? nil : try? result?.get()
    }

    /// Whether the preview is beside the settings rather than above them.
    private var isWide: Bool { widthClass == .regular || heightClass == .compact }

    var body: some View {
        NavigationStack {
            Group {
                if isWide {
                    HStack(alignment: .top, spacing: 0) {
                        preview.frame(maxWidth: 520).padding().frame(maxWidth: .infinity)
                        ScrollView {
                            VStack(spacing: 24) {
                                input
                                settings
                            }
                            .padding()
                        }
                        .frame(maxWidth: .infinity)
                    }
                } else {
                    ScrollView {
                        VStack(spacing: 24) {
                            input
                            preview.frame(maxWidth: 300)
                            settings
                        }
                        .padding()
                    }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .background { Color(.systemGroupedBackground).ignoresSafeArea() }
            .navigationTitle("Create")
            .navigationBarTitleDisplayMode(isWide ? .inline : .automatic)
            .toolbar { toolbar }
            .onChange(of: edited?.id) { if edited != nil { isEditing = true } }
            .sheet(item: $edited, onDismiss: { isEditing = false }) { palette in
                PaletteEditor(palette: palette, sample: draft.text) {
                    draft.colors = $0.colors
                    chosenPalette = $0.id.uuidString
                } deleted: {
                    notice = $0
                }
            }
            .notice($notice)
            .alert("Save image", isPresented: $isPhotoAccessMissing) {
                Button("Open settings") {
                    if let settings = URL(string: UIApplication.openSettingsURLString) { openURL(settings) }
                }
                Button("Cancel", role: .cancel) {}
            } message: {
                Text("RCQR is not allowed to add photos. You can allow it in the settings, or share the image instead.")
            }
        }
    }

    private var input: some View {
        HStack(alignment: .firstTextBaseline) {
            TextField("Text or link", text: $draft.text, axis: .vertical)
                .lineLimit(1 ... 5)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .focused($isTyping)
            if !draft.text.isEmpty {
                Button("Clear text", systemImage: "xmark.circle.fill") { draft.text = "" }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.plain)
                    .foregroundStyle(.secondary)
                    .contentShape(.rect.inset(by: -12))
            }
        }
        .padding()
        .background(Color(.secondarySystemGroupedBackground), in: .rect(cornerRadius: 16))
    }

    private var preview: some View {
        ZStack {
            // Without a code this is only the least height: large letters need more.
            CodePreview(draft: draft, update: show)
                .opacity(symbol == nil ? 0 : 1)
                .accessibilityHidden(symbol == nil)
            if draft.text.isEmpty {
                message("Enter a text or link to see its code here.", symbol: "qrcode")
            } else if let problem {
                message(problem, symbol: "exclamationmark.triangle")
            }
        }
        .background(Color(.secondarySystemGroupedBackground))
        .clipShape(.rect(cornerRadius: 24))
    }

    private func message(_ text: LocalizedStringResource, symbol: String) -> some View {
        VStack(spacing: 12) {
            Image(systemName: symbol).font(.largeTitle).foregroundStyle(.secondary).accessibilityHidden(true)
            Text(text).multilineTextAlignment(.center).fixedSize(horizontal: false, vertical: true)
        }
        .padding(24)
    }

    private func show(_ draft: Draft, _ result: Result<CodeSymbol, RCQRError>) {
        let before = problem.map { String(localized: $0) }
        made = draft
        self.result = result
        // Why there is no code any more is said once, and not for each letter.
        if let problem, String(localized: problem) != before {
            AccessibilityNotification.Announcement(String(localized: problem)).post()
        }
    }

    /// Why the text gives no code.
    private var problem: LocalizedStringResource? {
        guard !draft.text.isEmpty, case .failure(let error) = result else { return nil }
        return explanation(of: error)
    }

    private func explanation(of error: RCQRError) -> LocalizedStringResource {
        guard error == .capacity else { return "That did not work. Please try again." }
        if draft.errorCorrection == .low { return "This text is too long for a code. Please shorten it." }
        let level = draft.errorCorrection.rawValue
        return "This text is too long for error correction \(level). Shorten it, or choose a lower level."
    }

    private var settings: some View {
        VStack(alignment: .leading, spacing: 24) {
            PalettePicker(colors: $draft.colors, chosen: $chosenPalette) { edited = $0 }
            if draft.colors.readability != .everyone {
                ReadabilityLabel(readability: draft.colors.readability)
            }
            VStack(alignment: .leading, spacing: 8) {
                Text("Error correction").font(.headline).accessibilityAddTraits(.isHeader)
                Picker("Error correction", selection: $draft.errorCorrection) {
                    ForEach(ErrorCorrection.allCases) { level in
                        Text(level.rawValue).accessibilityLabel("Error correction \(level.rawValue)").tag(level)
                    }
                }
                .pickerStyle(.segmented)
                Text(draft.errorCorrection.explanation)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .primaryAction) {
            SaveButton(isSaved: library.contains(made)) {
                notice = library.attempt({ try $0.save(made) }, success: "Added to Saved")
            }
            .disabled(symbol == nil)
        }
        ToolbarItem(placement: .primaryAction) {
            Menu("Share", systemImage: "square.and.arrow.up") {
                if let symbol {
                    share(symbol, as: .png, label: "Share as image (PNG)")
                    share(symbol, as: .svg, label: "Share as vector image (SVG)")
                    Button("Save image", systemImage: "square.and.arrow.down") { saveImage(of: symbol) }
                }
            }
            .disabled(symbol == nil)
        }
        ToolbarItemGroup(placement: .keyboard) {
            Spacer()
            Button("Done") { isTyping = false }
        }
    }

    private func share(_ symbol: CodeSymbol, as format: ExportedCode.Format, label: LocalizedStringKey) -> some View {
        ShareLink(
            item: ExportedCode(symbol: symbol, format: format),
            preview: SharePreview(VisibleText.of(made.text))
        ) {
            Label(label, systemImage: format == .png ? "photo" : "square.on.circle")
        }
    }

    private func saveImage(of symbol: CodeSymbol) {
        Task {
            do {
                try await PhotoLibrary.add(ExportedCode(symbol: symbol, format: .png))
                notice = .success("Saved to your photos")
            } catch PhotoLibrary.Failure.notAllowed {
                isPhotoAccessMissing = true
            } catch {
                notice = .failure("Could not be saved. There may be too little space.")
            }
        }
    }
}
