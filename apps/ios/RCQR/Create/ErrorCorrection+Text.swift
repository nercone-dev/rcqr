import SwiftUI

extension ErrorCorrection {
    var explanation: LocalizedStringKey {
        switch self {
        case .low: "Smallest code. Survives little damage."
        case .medium: "Balanced. Suits most uses."
        case .quartile: "Larger code. Survives more damage."
        case .high: "Largest code. Survives the most damage."
        }
    }
}
