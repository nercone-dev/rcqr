import SwiftUI

/// What a code says, and what can be done with it. Nothing happens by itself.
struct ReadingView: View {
    let reading: CodeReading
    /// The palette that a code gets when it is saved.
    let colors: PaletteColors
    /// Called with the text if a code is to be made of it.
    let use: (String) -> Void
    @Environment(Library.self) private var library
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var typeSize
    @Environment(\.openURL) private var openURL
    @State private var notice: Notice?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    kind
                    if let text = reading.text {
                        if text.isEmpty {
                            Text("This code is empty.")
                        } else {
                            content(text)
                        }
                    } else {
                        bytes
                    }
                }
                .padding(.horizontal, 24)
                .padding(.bottom, 24)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .scrollBounceBehavior(.basedOnSize)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .notice($notice)
        }
        .presentationDetents([.medium, .large])
        // Text would be hard to read with the camera's picture behind it.
        .presentationBackground(Color(.systemBackground))
    }

    private var kind: some View {
        // Below each other where both do not fit in a line.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) { kindParts }
            VStack(alignment: .leading, spacing: 8) { kindParts }
        }
    }

    @ViewBuilder
    private var kindParts: some View {
        Text(reading.isLayered ? "RCQR" : "QR code")
            .font(.title2.bold())
            .accessibilityAddTraits(.isHeader)
        Text(reading.restored == 0 ? "Undamaged" : "\(reading.restored) modules restored")
            .font(.subheadline.weight(.medium))
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color(.secondarySystemBackground), in: .capsule)
    }

    @ViewBuilder
    private var bytes: some View {
        let hex = VisibleText.hex(reading.data)
        Text("The text cannot be read, as its character set is not supported. These are its bytes:")
        LimitedText(text: hex, isMonospaced: true)
        Button("Copy", systemImage: "doc.on.doc") { copy(hex) }
            .buttonStyle(.bordered)
    }

    @ViewBuilder
    private func content(_ text: String) -> some View {
        LimitedText(text: VisibleText.of(text), isMonospaced: false)
        if let link = WebLink(text) {
            VStack(alignment: .leading, spacing: 8) {
                Button {
                    openURL(link.url) { isOpened in
                        if !isOpened { notice = .failure("No app can open this link.") }
                    }
                } label: {
                    Label("Open link", systemImage: "arrow.up.right.square").frame(maxWidth: .infinity)
                }
                .prominentAction()
                .controlSize(.large)
                Text("Opens a page of \(link.host) in your browser")
                    .font(.footnote)
            }
        }
        let draft = Draft(text: text, colors: colors, errorCorrection: reading.errorCorrection)
        // Two beside each other, unless their texts are too large for that.
        let columns = Array(repeating: GridItem(.flexible(), spacing: 12), count: typeSize.isAccessibilitySize ? 1 : 2)
        LazyVGrid(columns: columns, spacing: 12) {
            Group {
                Button("Copy", systemImage: "doc.on.doc") { copy(text) }
                ShareLink("Share", item: text)
                SaveButton(isSaved: library.contains(draft)) {
                    notice = library.attempt({ try $0.save(draft) }, success: "Added to Saved")
                }
                Button("Use in Create", systemImage: "qrcode") { use(text) }
            }
            .buttonStyle(WideButtonStyle())
        }
    }

    private func copy(_ text: String) {
        UIPasteboard.general.string = text
        notice = .success("Copied")
    }
}

/// A button of the system's bordered look that is as wide as its column.
private struct WideButtonStyle: PrimitiveButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button(role: configuration.role, action: configuration.trigger) {
            configuration.label.frame(maxWidth: .infinity, minHeight: 28)
        }
        .buttonStyle(.bordered)
        .controlSize(.large)
    }
}

/// A text that is scrolled by itself if it is long, so that what is below stays in sight.
private struct LimitedText: View {
    let text: String
    let isMonospaced: Bool
    @ScaledMetric private var limit: CGFloat = 160

    var body: some View {
        let content = Text(verbatim: text)
            .font(isMonospaced ? .body.monospaced() : .body)
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
        ViewThatFits(in: .vertical) {
            content
            ScrollView { content }
        }
        .frame(maxHeight: limit)
        .fixedSize(horizontal: false, vertical: true)
    }
}
