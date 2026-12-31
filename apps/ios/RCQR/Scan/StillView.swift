import SwiftUI

/// The part of an image around the code that was read in it, with an outline.
struct StillView: View {
    private let picture: CGImage
    /// From (0, 0) to (1, 1) in the picture.
    private let outlines: [[CGPoint]]

    init(image: ReadImage, selected: Int?) {
        let size = CGSize(width: image.image.width, height: image.image.height)
        let groups = image.readings.map(\.corners)
        let shown = selected.flatMap { groups.indices.contains($0) ? [groups[$0]] : nil } ?? groups
        let points = shown.flatMap { $0 }
        let (xs, ys) = (points.map(\.x), points.map(\.y))
        let code = CGRect(
            x: xs.min() ?? 0, y: ys.min() ?? 0,
            width: (xs.max() ?? 0) - (xs.min() ?? 0), height: (ys.max() ?? 0) - (ys.min() ?? 0)
        )
        // Half of the code on each side: a small one in a large image would hardly be seen.
        let margin = max(code.width, code.height) * (shown.count > 1 ? 0.1 : 0.5)
        let area = code.insetBy(dx: -margin, dy: -margin).intersection(CGRect(origin: .zero, size: size)).integral
        if !area.isEmpty, let part = image.image.cropping(to: area) {
            picture = part
            outlines = shown.map { points in
                points.map { CGPoint(x: ($0.x - area.minX) / area.width, y: ($0.y - area.minY) / area.height) }
            }
        } else {
            picture = image.image
            outlines = shown.map { points in points.map { CGPoint(x: $0.x / size.width, y: $0.y / size.height) } }
        }
    }

    var body: some View {
        Image(decorative: picture, scale: 1)
            .resizable()
            .aspectRatio(contentMode: .fit)
            .overlay {
                GeometryReader { area in
                    ForEach(outlines.indices, id: \.self) { index in
                        let points = outlines[index].map { CGPoint(x: $0.x * area.size.width, y: $0.y * area.size.height) }
                        let line = Path { path in
                            path.addLines(points)
                            path.closeSubpath()
                        }
                        line.stroke(.white, style: StrokeStyle(lineWidth: 7, lineJoin: .round))
                        line.stroke(Color(.prominentButton), style: StrokeStyle(lineWidth: 4, lineJoin: .round))
                        if outlines.count > 1 {
                            Text(verbatim: String(index + 1))
                                .font(.headline.monospacedDigit())
                                .foregroundStyle(.white)
                                .frame(minWidth: 32, minHeight: 32)
                                .background(Color(.prominentButton), in: .circle)
                                .position(x: line.boundingRect.midX, y: line.boundingRect.midY)
                        }
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            // The result covers the lower half.
            .containerRelativeFrame(.vertical, alignment: .top) { height, _ in height / 2 }
            .frame(maxHeight: .infinity, alignment: .top)
            .background(.black)
    }
}
