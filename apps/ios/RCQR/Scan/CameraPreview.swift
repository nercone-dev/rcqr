import AVFoundation
import SwiftUI

/// What the camera sees, with an outline around the code that was found.
struct CameraPreview: UIViewRepresentable {
    let camera: Camera
    let outlines: [[CGPoint]]
    let selected: Int?
    /// The picture has no connection to turn before the camera runs.
    let isRunning: Bool

    func makeUIView(context: Context) -> PreviewView {
        PreviewView(camera: camera)
    }

    func updateUIView(_ view: PreviewView, context: Context) {
        if isRunning { view.rotate() }
        if let selected, outlines.indices.contains(selected) {
            view.show([outlines[selected]])
        } else {
            view.show(outlines)
        }
    }

    final class PreviewView: UIView {
        private let camera: Camera
        // A line in the accent color with a white edge, which is seen on every picture.
        private let edge: CAShapeLayer = CAShapeLayer()
        private let outline: CAShapeLayer = CAShapeLayer()
        private var groups: [[CGPoint]] = []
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
            show(groups)
        }

        func rotate() {
            guard let angle = coordinator?.videoRotationAngleForHorizonLevelPreview,
                  let connection = preview?.connection, connection.isVideoRotationAngleSupported(angle)
            else { return }
            connection.videoRotationAngle = angle
        }

        /// Points are normalized as the camera sees them.
        func show(_ groups: [[CGPoint]]) {
            self.groups = groups
            guard let preview else { return }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            defer { CATransaction.commit() }
            let count = groups.count > 1 ? groups.count : 0
            while numbers.count > count { numbers.removeLast().removeFromSuperlayer() }
            while numbers.count < count {
                let label = CATextLayer()
                label.string = String(numbers.count + 1)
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
            for (index, corners) in groups.enumerated() {
                let points = corners.map { preview.layerPointConverted(fromCaptureDevicePoint: $0) }
                path.addLines(between: points)
                path.closeSubpath()
                if count > 0 {
                    let rect = points.reduce(CGRect.null) { $0.union(CGRect(origin: $1, size: .zero)) }
                    numbers[index].position = CGPoint(x: rect.midX, y: rect.midY)
                }
            }
            edge.path = path
            outline.path = path
        }

        @objc private func pinch(_ gesture: UIPinchGestureRecognizer) {
            camera.zoom(by: gesture.scale)
            gesture.scale = 1
        }

        @objc private func tap(_ gesture: UITapGestureRecognizer) {
            guard let preview else { return }
            camera.focus(at: preview.captureDevicePointConverted(fromLayerPoint: gesture.location(in: self)))
        }
    }
}
