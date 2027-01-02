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
    @Environment(\.scenePhase) private var phase

    var body: some View {
        LiveView(scanner: scanner, isLate: false, open: open)
            .overlay {
                if case .trouble(let trouble) = scanner.state {
                    ContentUnavailableView {
                        Label("The camera cannot be used", systemImage: "camera")
                    } description: {
                        Text(trouble.text)
                    } actions: {
                        // It comes back by itself when the other app is closed.
                        if trouble != .inUse { Button("Try again") { scanner.start() }.buttonStyle(.borderedProminent) }
                    }
                    .background(.background)
                }
            }
            .onChange(of: phase, initial: true) { phase == .active ? scanner.start() : scanner.stop() }
    }

    private func open(_ chosen: CodesInSight.Code.ID?) {
        // The system asks only once.
        guard !isOpening else { return }
        isOpening = true
        let handoff = scanner.handoff(chosen)
        Task {
            defer { isOpening = false }
            guard let activity = try? handoff.activity() else { return }
            // Where nobody unlocks the device, scanning goes on.
            try? await session.openApplication(for: activity)
        }
    }
}
