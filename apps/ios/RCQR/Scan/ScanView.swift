import AVFoundation
import PhotosUI
import SwiftUI

/// Reads codes with the camera, and from existing images.
struct ScanView: View {
    let isVisible: Bool
    /// The palette that a code gets when it is saved.
    let colors: PaletteColors
    /// Called with a text that is to be made a code of.
    let use: (String) -> Void
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL
    @State private var scanner: Scanner = Scanner()
    @State private var permission: AVAuthorizationStatus = Camera.permission
    @State private var isChoosingPhoto: Bool = false
    @State private var isChoosingFile: Bool = false
    @State private var photo: PhotosPickerItem?
    /// Whether the camera takes so long to start that it has to be said.
    @State private var isLate: Bool = false

    private var isShown: Bool { isVisible && phase == .active }

    private var isRunning: Bool {
        isShown && permission == .authorized && scanner.camera.device != nil && scanner.found == nil && scanner.problem == nil
            && !scanner.isReading && !isChoosingPhoto && !isChoosingFile
    }

    var body: some View {
        NavigationStack {
            content
                .overlay {
                    if let image = scanner.found?.image { StillView(image: image, selected: scanner.selected) }
                }
                .navigationTitle("Scan")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { toolbar }
        }
        .onChange(of: isRunning, initial: true) { isRunning ? scanner.start() : scanner.stop() }
        .onChange(of: isVisible) { if !isVisible { scanner.leave() } }
        .onChange(of: phase) {
            permission = Camera.permission
            if phase == .background { scanner.forgetTorch() }
        }
        .task(id: scanner.state) {
            isLate = false
            guard scanner.state == .starting else { return }
            isLate = (try? await Task.sleep(for: .milliseconds(700))) != nil
        }
        .photosPicker(isPresented: $isChoosingPhoto, selection: $photo, matching: .images)
        .onChange(of: photo) {
            guard let photo else { return }
            self.photo = nil
            scanner.read {
                guard let data = try await photo.loadTransferable(type: Data.self) else { throw RCQRError.image }
                return data
            }
        }
        .fileImporter(isPresented: $isChoosingFile, allowedContentTypes: [.image]) { result in
            scanner.read { try await ImageSource.load(result.get()) }
        }
        .sensoryFeedback(.success, trigger: scanner.found?.id) { _, id in id != nil }
        .sheet(item: $scanner.found) { found in
            ReadingSheet(readings: found.readings, selected: $scanner.selected, colors: colors) { text in
                scanner.found = nil
                use(text)
            }
        }
        .alert(
            isPresented: Binding { scanner.problem != nil } set: { if !$0 { scanner.problem = nil } },
            error: scanner.problem
        ) {}
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        // Without the picture, the same choices are in the middle of the screen.
        if isLive, let device = scanner.camera.device {
            if device.hasTorch {
                ToolbarItem(placement: .topBarLeading) {
                    Button(
                        scanner.isTorchOn ? "Turn the light off" : "Turn the light on",
                        systemImage: scanner.isTorchOn ? "flashlight.on.fill" : "flashlight.off.fill"
                    ) {
                        scanner.setTorch(!scanner.isTorchOn)
                    }
                    .disabled(scanner.state != .running)
                }
            }
            ToolbarItem(placement: .primaryAction) { imageMenu }
        }
    }

    /// Whether the picture of the camera is on the screen.
    private var isLive: Bool {
        if case .trouble = scanner.state { return false }
        return permission == .authorized && scanner.camera.device != nil
    }

    @ViewBuilder
    private var content: some View {
        if scanner.camera.device == nil {
            explanation("The camera cannot be used", "This device has no camera that can be used. You can choose an image instead.")
        } else if case .trouble(let trouble) = scanner.state, permission == .authorized {
            explanation("The camera cannot be used", trouble.text) {
                // It comes back by itself when the other app is closed.
                if trouble != .inUse {
                    Button("Try again") { scanner.start() }.prominentAction()
                }
            }
        } else {
            switch permission {
            case .authorized:
                live
            case .denied:
                explanation(
                    "Scan with the camera",
                    "RCQR is not allowed to use the camera. You can allow it in the settings, or choose an image."
                ) {
                    Button("Open settings", action: openSettings).prominentAction()
                }
            case .restricted:
                explanation("The camera cannot be used", Camera.Trouble.disabled.text)
            default:
                explanation(
                    "Scan with the camera",
                    "The camera is only used while this screen is open. Pictures are read on this device, and neither kept nor sent."
                ) {
                    Button("Use the camera", action: requestAccess).prominentAction()
                }
            }
        }
    }

    private var live: some View {
        CameraPreview(camera: scanner.camera, outlines: scanner.sights.map(\.corners),
                      selected: scanner.found?.image == nil ? scanner.selected : nil, isRunning: scanner.state == .running)
            .ignoresSafeArea()
            .accessibilityElement()
            .accessibilityLabel("Camera")
            .overlay(alignment: .bottom) {
                if scanner.found == nil, !scanner.isReading {
                    Group {
                        if !scanner.sights.isEmpty {
                            Button("Show result") { scanner.showAgain() }
                                .prominentAction()
                                .controlSize(.large)
                        } else if scanner.state == .running || isLate {
                            Text(scanner.state == .running ? "Point the camera at a code" : "Starting the camera")
                                .multilineTextAlignment(.center)
                                .padding(.horizontal, 20)
                                .padding(.vertical, 12)
                                .foregroundStyle(.white)
                                .background(.black.opacity(0.6), in: .capsule)
                        }
                    }
                    .padding(24)
                }
            }
            .overlay { if scanner.isReading { progress } }
    }

    private var progress: some View {
        VStack(spacing: 20) {
            ProgressView()
                .controlSize(.large)
                .accessibilityLabel("Reading the image")
            // An image from the cloud can take long.
            Button("Cancel") { scanner.cancelReading() }.controlSize(.large).buttonStyle(.bordered)
        }
        .padding(24)
        .background(.regularMaterial, in: .rect(cornerRadius: 24))
    }

    /// Why there is no picture of the camera, and what can be done instead.
    private func explanation(
        _ title: LocalizedStringKey, _ text: LocalizedStringKey, @ViewBuilder action: () -> some View = { EmptyView() }
    ) -> some View {
        ContentUnavailableView {
            Label(title, systemImage: "camera")
        } description: {
            Text(text)
        } actions: {
            Group {
                action()
                Button("Choose a photo", systemImage: "photo") { isChoosingPhoto = true }.buttonStyle(.bordered)
                Button("Choose a file", systemImage: "folder") { isChoosingFile = true }.buttonStyle(.bordered)
            }
            .controlSize(.large)
        }
        .disabled(scanner.isReading)
        .overlay { if scanner.isReading { progress } }
    }

    private var imageMenu: some View {
        Menu("Choose an image", systemImage: "photo.on.rectangle") {
            Button("Choose a photo", systemImage: "photo") { isChoosingPhoto = true }
            Button("Choose a file", systemImage: "folder") { isChoosingFile = true }
        }
        .disabled(scanner.isReading)
    }

    private func requestAccess() {
        Task {
            _ = await AVCaptureDevice.requestAccess(for: .video)
            permission = Camera.permission
        }
    }

    private func openSettings() {
        if let settings = URL(string: UIApplication.openSettingsURLString) { openURL(settings) }
    }
}

private extension Camera.Trouble {
    var text: LocalizedStringKey {
        switch self {
        case .inUse: "Another app is using the camera. It comes back when that app is closed."
        case .disabled: "The camera is turned off on this device, by a setting or by whoever manages it."
        case .failed: "The camera reports a failure. Try again, or restart the device if that does not help."
        }
    }
}
