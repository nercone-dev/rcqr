import SwiftUI

/// The codes that the user has saved.
struct SavedView: View {
    let open: (Draft) -> Void
    @Environment(Library.self) private var library
    @State private var notice: Notice?

    var body: some View {
        NavigationStack {
            Group {
                if let failure = library.failure {
                    ContentUnavailableView {
                        Label("What you saved cannot be shown", systemImage: "exclamationmark.triangle")
                    } description: {
                        Text(failure.text)
                    } actions: {
                        if failure == .unreadable {
                            Button("Try again") { library.retry() }.prominentAction()
                        }
                    }
                } else if library.codes.isEmpty {
                    ContentUnavailableView(
                        "Nothing saved yet",
                        systemImage: "bookmark",
                        description: Text("Codes appear here when you choose Save. Nothing is saved automatically.")
                    )
                } else {
                    list
                }
            }
            .navigationTitle("Saved")
            .toolbar {
                ToolbarItem(placement: .topBarLeading) {
                    NavigationLink {
                        LicensesView()
                    } label: {
                        Label("Licenses", systemImage: "info.circle")
                    }
                }
                if !library.codes.isEmpty {
                    ToolbarItem(placement: .primaryAction) { EditButton() }
                }
            }
            .notice($notice)
        }
    }

    private var list: some View {
        List {
            ForEach(library.codes) { code in
                SavedItem(code: code) { open(code.draft) }
            }
            .onDelete { places in
                let codes = Set(places.map { library.codes[$0].id })
                notice = library.attempt({ try $0.remove(codes) }, success: "Deleted")
            }
        }
    }
}

private struct SavedItem: View {
    let code: SavedCode
    let open: () -> Void
    @Environment(\.editMode) private var editMode

    var body: some View {
        // Who removes codes does not want to open one.
        if editMode?.wrappedValue.isEditing == true {
            SavedRow(code: code)
        } else {
            Button(action: open) { SavedRow(code: code) }
                .foregroundStyle(.primary)
                .accessibilityHint("Open in Create")
        }
    }
}
