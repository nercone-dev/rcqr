import AVFoundation
import SwiftUI

/// What the camera sees, with an outline around the code that was found.
struct CameraPreview: UIViewRepresentable {
    let camera: Camera
    let corners: [CGPoint]
    /// The picture has no connection to turn before the camera runs.
    let isRunning: Bool

    func makeUIView(context: Context) -> PreviewView {
        PreviewView(camera: camera)
    }

    func updateUIView(_ view: PreviewView, context: Context) {
        view.show(corners)
        if isRunning { view.rotate() }
    }

    final class PreviewView: UIView {
        private let camera: Camera
        // A line in the accent color with a white edge, which is seen on every picture.
        private let edge: CAShapeLayer = CAShapeLayer()
        private let outline: CAShapeLayer = CAShapeLayer()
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
        }

        func rotate() {
            guard let angle = coordinator?.videoRotationAngleForHorizonLevelPreview,
                  let connection = preview?.connection, connection.isVideoRotationAngleSupported(angle)
            else { return }
            connection.videoRotationAngle = angle
        }

        /// Draws around `corners`, which are from (0, 0) to (1, 1) as the camera sees them.
        func show(_ corners: [CGPoint]) {
            guard let preview, !corners.isEmpty else {
                edge.path = nil
                outline.path = nil
                return
            }
            let path = CGMutablePath()
            path.addLines(between: corners.map { preview.layerPointConverted(fromCaptureDevicePoint: $0) })
            path.closeSubpath()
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
