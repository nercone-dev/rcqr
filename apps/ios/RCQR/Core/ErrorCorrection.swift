import CRCQR

/// How much damage a code survives.
nonisolated enum ErrorCorrection: String, CaseIterable, Codable, Identifiable, Sendable {
    case low = "L"
    case medium = "M"
    case quartile = "Q"
    case high = "H"

    var id: Self { self }

    var level: rcqr_level {
        switch self {
        case .low: RCQR_LEVEL_L
        case .medium: RCQR_LEVEL_M
        case .quartile: RCQR_LEVEL_Q
        case .high: RCQR_LEVEL_H
        }
    }
}
