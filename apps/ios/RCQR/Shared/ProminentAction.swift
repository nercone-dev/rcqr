import SwiftUI

extension View {
    /// The look of the main button of a screen. The accent color of the dark appearance would be too
    /// light behind its white text.
    func prominentAction() -> some View {
        buttonStyle(.borderedProminent).tint(Color(.prominentButton))
    }
}
