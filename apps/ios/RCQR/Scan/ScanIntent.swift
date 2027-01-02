import AppIntents
import Observation

/// Opens the camera to scan: from a control, the Action button or Camera Control. While the
/// device is locked, the system opens the capture extension in the place of the application.
nonisolated struct ScanIntent: CameraCaptureIntent {
    static let title: LocalizedStringResource = "Scan"
    static let description: IntentDescription = IntentDescription("Scan with the camera")

    @MainActor
    func perform() async throws -> some IntentResult {
        ScanRequest.shared.isWaiting = true
        return .result()
    }
}

/// Whether somebody asked for the camera, until the application shows it.
@Observable
final class ScanRequest {
    static let shared: ScanRequest = ScanRequest()

    var isWaiting: Bool = false
}
