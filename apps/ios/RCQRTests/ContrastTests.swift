import SwiftUI
import Testing
@testable import RCQR

@MainActor
struct ContrastTests {
    /// The contrast ratio of WCAG 2.
    private func contrast(_ a: Color, _ b: Color, _ scheme: ColorScheme) -> Double {
        var environment = EnvironmentValues()
        environment.colorScheme = scheme
        let light = [a, b].map { color in
            let color = color.resolve(in: environment)
            return 0.2126 * Double(color.linearRed) + 0.7152 * Double(color.linearGreen) + 0.0722 * Double(color.linearBlue)
        }
        return (light.max()! + 0.05) / (light.min()! + 0.05)
    }

    /// The traits, as colors of UIKit do not follow the environment of SwiftUI here.
    private func color(_ color: UIColor, _ scheme: ColorScheme) -> Color {
        Color(color.resolvedColor(with: UITraitCollection(userInterfaceStyle: scheme == .dark ? .dark : .light)))
    }

    @Test(arguments: [ColorScheme.light, .dark])
    func textsCanBeRead(scheme: ColorScheme) throws {
        let button = color(UIColor(resource: .prominentButton), scheme)
        #expect(contrast(.white, button, scheme) >= 4.5)
        let accent = color(try #require(UIColor(named: "AccentColor")), scheme)
        for background in [UIColor.systemBackground, .secondarySystemGroupedBackground, .systemGroupedBackground] {
            #expect(contrast(accent, color(background, scheme), scheme) >= 4.5)
        }
    }
}
