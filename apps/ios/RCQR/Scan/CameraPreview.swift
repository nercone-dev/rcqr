import AVFoundation
import SwiftUI

/// What the camera sees, with an outline around each code that was found.
struct CameraPreview: UIViewRepresentable {
    let camera: Camera
    let outlines: [Outline]
    /// The picture has no connection to turn before the camera runs.
    let isRunning: Bool
    /// Called with the code that was tapped.
    let open: (CodesInSight.Code.ID) -> Void

    struct Outline: Equatable {
        let id: CodesInSight.Code.ID
        /// What it is called in the list; `nil` if it needs no number.
        let number: Int?
        /// From (0, 0) to (1, 1) as the camera sees them.
        let corners: [CGPoint]
    }

    func makeUIView(context: Context) -> PreviewView {
        PreviewView(camera: camera)
    }

    func updateUIView(_ view: PreviewView, context: Context) {
        if isRunning { view.rotate() }
        view.open = open
        view.show(outlines)
    }

    final class PreviewView: UIView {
        private let camera: Camera
        // A line in the accent color with a white edge, which is seen on every picture.
        private let edge: CAShapeLayer = CAShapeLayer()
        private let outline: CAShapeLayer = CAShapeLayer()
        private var outlines: [Outline] = []
        fileprivate var open: (CodesInSight.Code.ID) -> Void = { _ in }
        private var numbers: [CATextLayer] = []
        private var coordinator: AVCaptureDevice.RotationCoordinator?
        private var observation: NSKeyValueObservation?

        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }

        private var preview: AVCaptureVideoPreviewLayer? { layer as? AVCaptureVideoPreviewLayer }

        init(camera: Camera) {
            self.camera = camera
            super.init(frame: .zero)
            backgroundColor = .black
            preview?.session = camera.session
            preview?.videoGravity = .resizeAspectFill
            for (line, color, width) in [(edge, UIColor.white, 7), (outline, UIColor(resource: .prominentButton), 4)] as [(CAShapeLayer, UIColor, CGFloat)] {
                line.fillColor = nil
                line.strokeColor = color.cgColor
                line.lineWidth = width
                line.lineJoin = .round
                layer.addSublayer(line)
            }
            addGestureRecognizer(UIPinchGestureRecognizer(target: self, action: #selector(pinch)))
            addGestureRecognizer(UITapGestureRecognizer(target: self, action: #selector(tap)))
            if let device = camera.device {
                let coordinator = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: preview)
                self.coordinator = coordinator
                observation = coordinator.observe(
                    \.videoRotationAngleForHorizonLevelPreview, options: [.initial, .new]
                ) { [weak self] _, _ in
                    Task { @MainActor in self?.rotate() }
                }
            }
        }

        @available(*, unavailable)
        required init?(coder: NSCoder) { nil }

        override func layoutSubviews() {
            super.layoutSubviews()
            edge.frame = bounds
            outline.frame = bounds
            rotate()
            show(outlines)
        }

        func rotate() {
            guard let angle = coordinator?.videoRotationAngleForHorizonLevelPreview,
                  let connection = preview?.connection, connection.isVideoRotationAngleSupported(angle)
            else { return }
            connection.videoRotationAngle = angle
        }

        func show(_ outlines: [Outline]) {
            self.outlines = outlines
            guard let preview else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            let count = outlines.count { $0.number != nil }
            while numbers.count > count { numbers.removeLast().removeFromSuperlayer() }
            while numbers.count < count {
                let label = CATextLayer()
                label.contentsScale = traitCollection.displayScale
                label.foregroundColor = UIColor.white.cgColor
                label.backgroundColor = UIColor(resource: .prominentButton).cgColor
                label.fontSize = 21
                label.alignmentMode = .center
                label.bounds = CGRect(x: 0, y: 0, width: 32, height: 32)
                label.cornerRadius = 16
                layer.addSublayer(label)
                numbers.append(label)
            }
            let path = CGMutablePath()
            for (index, outline) in outlines.enumerated() {
                let points = points(of: outline, in: preview)
                path.addLines(between: points)
                path.closeSubpath()
                if let number = outline.number, numbers.indices.contains(index) {
                    let rect = points.reduce(CGRect.null) { $0.union(CGRect(origin: $1, size: .zero)) }
                    numbers[index].string = String(number)
                    numbers[index].position = CGPoint(x: rect.midX, y: rect.midY)
                }
            }
            edge.path = path
            outline.path = path
        }

        private func points(of outline: Outline, in preview: AVCaptureVideoPreviewLayer) -> [CGPoint] {
            outline.corners.map { preview.layerPointConverted(fromCaptureDevicePoint: $0) }
        }

        @objc private func pinch(_ gesture: UIPinchGestureRecognizer) {
            camera.zoom(by: gesture.scale)
            gesture.scale = 1
        }

        @objc private func tap(_ gesture: UITapGestureRecognizer) {
            guard let preview else { return }
            let place = gesture.location(in: self)
            let tapped = outlines.first { outline in
                let path = CGMutablePath()
                path.addLines(between: points(of: outline, in: preview))
                return path.contains(place)
            }
            if let tapped { return open(tapped.id) }
            camera.focus(at: preview.captureDevicePointConverted(fromLayerPoint: place))
        }
    }
}
