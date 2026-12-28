import SwiftUI

/// The licenses of the libraries in the app, which `apps/acknowledgements.py` collects.
struct LicensesView: View {
    @State private var parts: [String] = []

    var body: some View {
        ScrollView {
            // In parts, as one text of this length takes long to lay out.
            LazyVStack(alignment: .leading, spacing: 32) {
                ForEach(Array(parts.enumerated()), id: \.offset) { _, part in
                    Text(verbatim: part)
                        .font(.footnote)
                        .textSelection(.enabled)
                }
            }
            .padding()
        }
        .navigationTitle("Licenses")
        .navigationBarTitleDisplayMode(.inline)
        .task { parts = Self.load() }
    }

    private static func load() -> [String] {
        guard let file = Bundle.main.url(forResource: "Acknowledgements", withExtension: "txt"),
              let text = try? String(contentsOf: file, encoding: .utf8)
        else { return [] }
        let separator = "\n\n" + String(repeating: "-", count: 40) + "\n\n"
        return text.components(separatedBy: separator).map { part in
            part.components(separatedBy: "\n\n").map(reflow).joined(separator: "\n\n")
        }
    }

    /// A paragraph without the line breaks that suit a terminal. Lines that end early stay lines.
    private static func reflow(_ paragraph: String) -> String {
        let lines = paragraph.components(separatedBy: "\n").map { $0.trimmingCharacters(in: .whitespaces) }
        var out = ""
        for (line, next) in zip(lines, lines.dropFirst() + [""]) {
            out += line
            if !next.isEmpty { out += line.count >= 60 && !next.hasPrefix("Copyright") ? " " : "\n" }
        }
        return out
    }
}
