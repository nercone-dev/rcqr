import SwiftUI

struct RootView: View {
    private enum Section: String {
        case create, scan, saved
    }

    @SceneStorage("section") private var section: Section = .create
    // Not stored: only what the user saves is.
    @State private var draft: Draft = Draft()
    /// The option that was chosen last among the palettes, as several can have the same colors.
    @State private var chosenPalette: String?
    @State private var isExporting: Bool = false
    @Environment(Library.self) private var library
    @Environment(\.scenePhase) private var phase

    var body: some View {
        TabView(selection: $section) {
            Tab("Create", systemImage: "qrcode", value: .create) {
                CreateView(draft: $draft, chosenPalette: $chosenPalette)
            }
            Tab("Scan", systemImage: "qrcode.viewfinder", value: .scan) {
                ScanView(isVisible: section == .scan, colors: draft.colors, use: edit)
            }
            Tab("Saved", systemImage: "bookmark", value: .saved) {
                SavedView(open: edit)
            }
        }
        .tabViewStyle(.sidebarAdaptable)
        .onChange(of: phase) { if phase == .active { library.retry() } }
        .alert(
            "What you saved is damaged",
            // It is offered until the user says that it was seen, also after exporting.
            isPresented: Binding { library.damaged != nil && !isExporting } set: { _ in }
        ) {
            Button("Export") { isExporting = true }
            Button("OK", role: .cancel) { library.damaged = nil }
        } message: {
            Text("The damaged file was put aside, and a new one begins. You can export it.")
        }
        .fileExporter(
            isPresented: $isExporting, document: library.damaged.flatMap(DamagedFile.init), contentType: .json,
            defaultFilename: library.damaged?.lastPathComponent
        ) { _ in }
    }

    private func edit(_ draft: Draft) {
        self.draft = draft
        chosenPalette = nil
        section = .create
    }

    /// The same for a text, which keeps the colors chosen last.
    private func edit(_ text: String) {
        draft.text = text
        section = .create
    }
}
