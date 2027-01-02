import AVKit
import SwiftUI

/// The picture of the camera with what is read in it: an outline around each code, and below
/// them what they say. Nothing opens by itself, so that all codes can be seen before one is chosen.
struct LiveView: View {
    let scanner: Scanner
    /// Whether it has to be said that the camera takes long to start.
    let isLate: Bool
    /// Called with a code, or `nil` for all that are in sight.
    let open: (CodesInSight.Code.ID?) -> Void
    /// Counts how often a button was pressed without a code in sight.
    @State private var misses: Int = 0
    @Environment(\.dynamicTypeSize) private var typeSize

    private var codes: [CodesInSight.Code] { scanner.codes.codes }

    var body: some View {
        CameraPreview(camera: scanner.camera, outlines: outlines, isRunning: scanner.state == .running) { open($0) }
            .ignoresSafeArea()
            .accessibilityElement()
            .accessibilityLabel("Camera")
            // The button of the camera, or one for the volume.
            // The system ends a capture extension that does not listen to it, also while the camera starts or fails.
            .onCameraCaptureEvent(isEnabled: scanner.state != .stopped) { event in
                guard event.phase == .ended else { return }
                // Without a code there is still an answer, as the button does nothing else.
                if codes.isEmpty { misses += 1 } else { open(nil) }
            }
            .overlay(alignment: .bottom) {
                if scanner.found == nil, !scanner.isReading {
                    Group {
                        if !codes.isEmpty {
                            list
                        } else if scanner.state == .running || isLate {
                            Text(scanner.state == .running ? "Point the camera at a code" : "Starting the camera")
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 20)
                                .padding(.vertical, 12)
                                .foregroundStyle(.white)
                                .background(.black.opacity(0.6), in: .capsule)
                        }
                    }
                    .padding(16)
                }
            }
            .sensoryFeedback(.warning, trigger: misses)
            .sensoryFeedback(.success, trigger: scanner.news) { _, _ in scanner.found == nil }
            .onChange(of: scanner.news) {
                if let code = codes.last { AccessibilityNotification.Announcement(code.preview).post() }
            }
    }

    private var outlines: [CameraPreview.Outline] {
        codes.enumerated().compactMap { place, code in
            guard let corners = code.corners, scanner.found == nil || scanner.selected.map({ $0 == place }) ?? true else { return nil }
            // One that was chosen stands alone.
            let isNumbered = codes.count > 1 && (scanner.found == nil || scanner.selected == nil)
            return CameraPreview.Outline(id: code.id, number: isNumbered ? place + 1 : nil, corners: corners)
        }
    }

    private var list: some View {
        ViewThatFits(in: .vertical) {
            rows
            ScrollView { rows }.defaultScrollAnchor(.bottom)
        }
        .frame(maxWidth: 560, maxHeight: typeSize.isAccessibilitySize ? 360 : 260)
        .fixedSize(horizontal: false, vertical: true)
        .background(.regularMaterial, in: .rect(cornerRadius: 24))
        .clipShape(.rect(cornerRadius: 24))
    }

    /// The first one is at the bottom, where it stays when others come: nothing moves under the
    /// finger of somebody who is about to choose.
    private var rows: some View {
        VStack(spacing: 0) {
            ForEach(Array(codes.enumerated()).reversed(), id: \.element.id) { place, code in
                Button { open(code.id) } label: {
                    CodeRow(number: codes.count > 1 ? place + 1 : nil, reading: code.reading, preview: code.preview)
                        .padding(.horizontal, 16)
                        .padding(.vertical, 12)
                }
                .buttonStyle(.plain)
                if place > 0 { Divider().padding(.leading, 16) }
            }
        }
    }
}
