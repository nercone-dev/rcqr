import SwiftUI

@main
struct RCQRApp: App {
    @State private var library: Library = Library(file: Library.defaultFile)

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(library)
        }
    }
}
