import SwiftUI

/// Draws the code for a draft, computed away from the main thread.
struct CodePreview: View {
    let draft: Draft
    /// Called with each new result: the draft, and its symbol or why there is none.
    var update: (Draft, Result<CodeSymbol, RCQRError>) -> Void = { _, _ in }
    @State private var image: CGImage?

    var body: some View {
        ZStack {
            draft.colors.background.color
            if let image {
                Image(decorative: image, scale: 1)
                    .interpolation(.none)
                    .resizable()
            }
        }
        .aspectRatio(1, contentMode: .fit)
        .task(id: draft) {
            let result = await Self.result(for: draft)
            guard !Task.isCancelled else { return }
            image = try? result.get().image
            update(draft, result.map(\.symbol))
        }
        .accessibilityElement()
        .accessibilityLabel("Code for: \(VisibleText.of(draft.text))")
        .accessibilityHidden(image == nil)
        .accessibilityAddTraits(.isImage)
    }

    private struct Drawing: Sendable {
        let symbol: CodeSymbol
        let image: CGImage
    }

    @concurrent
    private static func result(for draft: Draft) async -> Result<Drawing, RCQRError> {
        do throws(RCQRError) {
            let symbol = try CodeSymbol(
                text: draft.text, colors: draft.colors, errorCorrection: draft.errorCorrection
            )
            return .success(Drawing(symbol: symbol, image: try symbol.image()))
        } catch {
            return .failure(error)
        }
    }
}
