import SwiftUI

/// The colors of a palette as a code shows them: the layers over each other, with the front in the
/// lower right.
struct PaletteSwatch: View {
    let colors: PaletteColors

    var body: some View {
        Canvas { context, size in
            let unit = min(size.width, size.height) / 8
            func square(_ x: CGFloat, _ y: CGFloat, _ side: CGFloat, _ color: Color) {
                let area = CGRect(x: x * unit, y: y * unit, width: side * unit, height: side * unit)
                context.fill(Path(area), with: .color(color))
            }
            square(0, 0, 8, colors.background.color)
            // The corners in which a code shows each layer alone.
            square(1, 3, 4, colors.red.color.opacity(0.5))
            square(1, 1, 4, colors.green.color.opacity(0.5))
            square(3, 1, 4, colors.blue.color.opacity(0.5))
            square(4, 4, 3, colors.front.color)
        }
    }
}
