import LockedCameraCapture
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
    /// Whether the palette editor is open. What is changed there is not given up for a scan.
    @State private var isEditing: Bool = false
    /// What the capture extension read, until it is shown.
    @State private var handoff: CodeHandoff?
    /// Counts how often the camera was asked for from outside.
    @State private var requests: Int = 0
    @Environment(Library.self) private var library
    @Environment(\.scenePhase) private var phase

    var body: some View {
        TabView(selection: $section) {
            Tab("Create", systemImage: "qrcode", value: .create) {
                CreateView(draft: $draft, chosenPalette: $chosenPalette, isEditing: $isEditing)
            }
            Tab("Scan", systemImage: "qrcode.viewfinder", value: .scan) {
                ScanView(isVisible: section == .scan && !isEditing, colors: draft.colors, use: edit, requests: requests, handoff: $handoff)
            }
            Tab("Saved", systemImage: "bookmark", value: .saved) {
                SavedView(open: edit)
            }
        }
        .tabViewStyle(.sidebarAdaptable)
        .onChange(of: ScanRequest.shared.isWaiting, initial: true) { scan() }
        .onChange(of: isEditing) { scan() }
        .onContinueUserActivity(NSUserActivityTypeLockedCameraCapture) { activity in
            CodeHandoff.waiting = CodeHandoff(activity)
            ScanRequest.shared.isWaiting = true
        }
        .onChange(of: phase) {
            guard phase == .active else { return }
            library.retry()
            scan()
        }
        .alert(
            "What you saved is damaged",
            // It is offered until the user says that it was seen, also after exporting.
            isPresented: Binding { library.damaged != nil && !isExporting } set: { _ in }
        ) {
            Button("Export") { isExporting = true }
            Button("OK", role: .cancel) { library.forgetDamage() }
        } message: {
            Text("The damaged file was put aside, and a new one begins. You can export it.")
        }
        .fileExporter(
            isPresented: $isExporting, document: library.damaged.flatMap(DamagedFile.init), contentType: .json,
            defaultFilename: library.damaged?.lastPathComponent
        ) { _ in }
    }

    /// Goes to the camera if it was asked for from outside, once nothing would be lost by that. Of
    /// several windows, only the one that is used does.
    private func scan() {
        guard ScanRequest.shared.isWaiting, !isEditing, phase == .active else { return }
        ScanRequest.shared.isWaiting = false
        section = .scan
        requests += 1
        handoff = CodeHandoff.waiting
        CodeHandoff.waiting = nil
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
