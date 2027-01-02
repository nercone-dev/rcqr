import Foundation
import LockedCameraCapture

/// What the capture extension read while the device was locked, on its way to the application.
nonisolated struct CodeHandoff: Codable, Equatable {
    private static let key: String = "codes"

    /// What has reached the application, for the window that shows it.
    @MainActor static var waiting: CodeHandoff?

    let readings: [CodeReading]
    /// The place of the one that was chosen.
    let selected: Int?

    init(readings: [CodeReading], selected: Int?) {
        self.readings = readings
        self.selected = selected
    }

    /// `nil` if the activity has no codes.
    init?(_ activity: NSUserActivity) {
        guard let data = activity.userInfo?[Self.key] as? Data,
              let handoff = try? JSONDecoder().decode(Self.self, from: data), !handoff.readings.isEmpty,
              handoff.selected.map(handoff.readings.indices.contains) ?? true
        else { return nil }
        self = handoff
    }

    func activity() throws -> sending NSUserActivity {
        let activity = NSUserActivity(activityType: NSUserActivityTypeLockedCameraCapture)
        activity.userInfo = [Self.key: try JSONEncoder().encode(self)]
        return activity
    }
}
