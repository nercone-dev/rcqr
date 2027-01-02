import ExtensionKit
import LockedCameraCapture
import SwiftUI

/// Scans while the device is locked. What is done with a code happens in the application, for
/// which the system asks to unlock the device first.
@main
nonisolated struct CaptureExtension: LockedCameraCaptureExtension {
    var body: some LockedCameraCaptureExtensionScene {
        LockedCameraCaptureUIScene { session in
            CaptureView(session: session)
        }
    }
}

struct CaptureView: View {
    let session: LockedCameraCaptureSession
    @State private var scanner: Scanner = Scanner()
    @State private var isOpening: Bool = false

    var body: some View {
        LiveView(scanner: scanner, isLate: false, open: open)
            .overlay {
                if case .trouble(let trouble) = scanner.state {
                    ContentUnavailableView {
                        Label("The camera cannot be used", systemImage: "camera")
                    } description: {
                        Text(trouble.text)
                    } actions: {
                        if !trouble.endsByItself { Button("Try again") { scanner.start() }.buttonStyle(.borderedProminent) }
                    }
                    .background(.background)
                }
            }
            // `scenePhase` is always `background` in a capture extension. It is active as long as it is shown.
            .onAppear { scanner.start() }
            .onDisappear { scanner.stop() }
    }

    private func open(_ chosen: CodesInSight.Code.ID?) {
        // The system asks only once.
        guard !isOpening, let handoff = scanner.handoff(chosen) else { return }
        isOpening = true
        Task {
            defer { isOpening = false }
            guard let activity = try? handoff.activity() else { return }
            // Where nobody unlocks the device, scanning goes on.
            try? await session.openApplication(for: activity)
        }
    }
}
