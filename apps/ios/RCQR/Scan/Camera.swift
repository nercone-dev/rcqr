@preconcurrency import AVFoundation
import Synchronization

/// The back camera, whose frames are read one at a time.
nonisolated final class Camera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate,
    AVCaptureSessionControlsDelegate, @unchecked Sendable {
    /// What a frame showed, with its corners from (0, 0) to (1, 1) as the camera sees them.
    struct Sight: Sendable {
        /// The same for the same code in each frame.
        let id: UInt64
        let reading: CodeReading
        let corners: [CGPoint]
    }

    enum Event: Sendable {
        /// The camera runs.
        case running
        /// The camera cannot be used, for now or at all.
        case trouble(Trouble)
        /// Whether the light is on.
        case torch(Bool)
        /// What a frame showed, empty for nothing.
        case sight([Sight])
    }

    /// Why the camera does not work.
    enum Trouble: Sendable {
        /// Another app uses it, or is on the screen beside this one.
        case inUse
        /// A restriction of the device forbids it.
        case disabled
        /// The device is too hot or too busy.
        case overloaded
        case failed

        /// Whether the system gives the camera back as soon as that is over.
        var endsByItself: Bool { self == .inUse || self == .overloaded }
    }

    /// A function held directly in a generic type such as `Mutex` is wrapped once more each time
    /// it is read, until calling it overflows the stack. In a structure of its own it is not.
    private struct Handler: Sendable {
        let run: @Sendable (Event) -> Void
    }

    let session: AVCaptureSession = AVCaptureSession()
    /// `nil` if there is none.
    let device: AVCaptureDevice? = Camera.find()
    // Starting, stopping and settings, which take long, happen here one after another.
    private let control: DispatchQueue = DispatchQueue(label: "dev.nercone.rcqr.camera")
    private let frames: DispatchQueue = DispatchQueue(label: "dev.nercone.rcqr.frames", qos: .userInteractive)
    private let handler: Mutex<Handler?> = Mutex(nil)
    // Only used on `frames`.
    private let tracker: CodeTracker? = try? CodeTracker()
    /// The time of the last frame that was read, if it showed no code.
    private var idle: CMTime?
    /// Codes in sight are followed in every frame. While there are none, more frames in a second
    /// would hardly find one sooner, but use up the battery.
    private static let interval: CMTime = CMTime(value: 60, timescale: 1000)
    /// The finer the picture, the smaller and the farther away a code can be.
    private static let presets: [AVCaptureSession.Preset] = [.hd1920x1080, .hd1280x720]
    /// The longest time in which a frame gathers light.
    private static let exposure: CMTime = CMTime(value: 1, timescale: 30)
    // Only used on `control`.
    private var isConfigured: Bool = false
    private var base: CGFloat = 1
    private var isWanted: Bool = false
    private var torch: NSKeyValueObservation?

    static var permission: AVAuthorizationStatus { AVCaptureDevice.authorizationStatus(for: .video) }

    override init() {
        super.init()
        let center = NotificationCenter.default
        for (name, action) in [
            (AVCaptureSession.wasInterruptedNotification, #selector(interrupted)),
            (AVCaptureSession.interruptionEndedNotification, #selector(resumed)),
            (AVCaptureSession.runtimeErrorNotification, #selector(failed)),
        ] {
            center.addObserver(self, selector: action, name: name, object: session)
        }
    }

    /// Cameras that change to a lens for short distances by themselves come first.
    private static func find() -> AVCaptureDevice? {
        AVCaptureDevice.DiscoverySession(
            deviceTypes: [.builtInTripleCamera, .builtInDualWideCamera, .builtInWideAngleCamera],
            mediaType: .video, position: .back
        ).devices.first
    }

    /// Starts the camera. `handler` gets what happens, on any thread.
    func start(_ handler: @escaping @Sendable (Event) -> Void) {
        self.handler.withLock { $0 = Handler(run: handler) }
        control.async { [self] in
            isWanted = true
            guard configure() else { return send(.trouble(.failed)) }
            adaptToDarkness()
            if !session.isRunning { session.startRunning() }
            // While it is interrupted, the notification for that tells so.
            if session.isRunning { send(.running) }
        }
    }

    func stop() {
        handler.withLock { $0 = nil }
        control.async { [self] in
            isWanted = false
            if session.isRunning { session.stopRunning() }
        }
    }

    /// Turns the light on or off, and tells whether it is on then.
    func setTorch(_ isOn: Bool) {
        control.async { [self] in
            guard let device, device.hasTorch else { return }
            if (try? device.lockForConfiguration()) != nil {
                if device.isTorchModeSupported(isOn ? .on : .off), !isOn || device.isTorchAvailable {
                    device.torchMode = isOn ? .on : .off
                }
                device.unlockForConfiguration()
            }
            send(.torch(device.torchMode == .on))
        }
    }

    /// Makes the picture larger by a factor, from what it was at the start up to eight times.
    func zoom(by factor: CGFloat) {
        control.async { [self] in
            guard let device, isConfigured, (try? device.lockForConfiguration()) != nil else { return }
            let most = min(base * 8, device.maxAvailableVideoZoomFactor)
            device.videoZoomFactor = min(max(device.videoZoomFactor * factor, base), most)
            device.unlockForConfiguration()
        }
    }

    /// Focuses on a place from (0, 0) to (1, 1) as the camera sees it, until the next one.
    func focus(at place: CGPoint) {
        control.async { [self] in
            guard let device, isConfigured, (try? device.lockForConfiguration()) != nil else { return }
            if device.isFocusPointOfInterestSupported, device.isFocusModeSupported(.continuousAutoFocus) {
                device.focusPointOfInterest = place
                device.focusMode = .continuousAutoFocus
            }
            if device.isExposurePointOfInterestSupported, device.isExposureModeSupported(.continuousAutoExposure) {
                device.exposurePointOfInterest = place
                device.exposureMode = .continuousAutoExposure
            }
            device.unlockForConfiguration()
        }
    }

    private func send(_ event: Event) {
        handler.withLock { $0 }?.run(event)
    }

    @objc private func interrupted(_ notification: Notification) {
        let value = notification.userInfo?[AVCaptureSessionInterruptionReasonKey] as? Int
        switch value.flatMap(AVCaptureSession.InterruptionReason.init) {
        case .videoDeviceNotAvailableInBackground:
            // Nobody sees it, and it goes on by itself.
            break
        case .videoDeviceInUseByAnotherClient, .videoDeviceNotAvailableWithMultipleForegroundApps:
            send(.trouble(.inUse))
        case .videoDeviceNotAvailableDueToSystemPressure:
            send(.trouble(.overloaded))
        default:
            send(.trouble(.failed))
        }
    }

    @objc private func resumed() { send(.running) }

    @objc private func failed(_ notification: Notification) {
        let error = notification.userInfo?[AVCaptureSessionErrorKey] as? AVError
        control.async { [self] in
            guard isWanted else { return }
            guard error?.code == .mediaServicesWereReset else { return send(.trouble(.failed)) }
            session.startRunning()
            send(session.isRunning ? .running : .trouble(.failed))
        }
    }

    private func configure() -> Bool {
        if isConfigured { return true }
        guard let device, let input = try? AVCaptureDeviceInput(device: device) else { return false }
        let output = AVCaptureVideoDataOutput()
        output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
        // While a frame is read, the newer ones are left out.
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: frames)
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        guard
            let preset = Self.presets.first(where: { session.canSetSessionPreset($0) && device.supportsSessionPreset($0) })
        else { return false }
        session.sessionPreset = preset
        guard session.canAddInput(input) else { return false }
        session.addInput(input)
        guard session.canAddOutput(output) else {
            session.removeInput(input)
            return false
        }
        session.addOutput(output)
        if (try? device.lockForConfiguration()) != nil {
            // A camera that begins with the ultra wide lens is to show what the wide one does.
            if device.constituentDevices.first?.deviceType == .builtInUltraWideCamera,
               let factor = device.virtualDeviceSwitchOverVideoZoomFactors.first {
                device.videoZoomFactor = CGFloat(truncating: factor)
            }
            device.unlockForConfiguration()
        }
        // Sliding on Camera Control makes the picture larger.
        if session.supportsControls {
            let zoom = AVCaptureSystemZoomSlider(device: device)
            if session.canAddControl(zoom) {
                session.addControl(zoom)
                session.setControlsDelegate(self, queue: control)
            }
        }
        // The system can turn it off, too, as when the device gets hot.
        torch = device.observe(\.isTorchActive, options: .new) { [weak self] device, _ in
            self?.send(.torch(device.isTorchActive))
        }
        // As far as the picture was asked for, and no further than it is of use.
        base = device.videoZoomFactor
        isConfigured = true
        return true
    }

    /// Lets the camera gather more light where there is little, but not by longer exposures: a hand
    /// shakes, and the tracker takes noise away by adding up frames. What the camera can do depends on
    /// the format of its pictures, which is only known once the session is configured.
    private func adaptToDarkness() {
        guard let device, (try? device.lockForConfiguration()) != nil else { return }
        if device.isLowLightBoostSupported { device.automaticallyEnablesLowLightBoostWhenAvailable = true }
        let most = CMTimeMaximum(device.activeFormat.minExposureDuration, CMTimeMinimum(device.activeFormat.maxExposureDuration, Self.exposure))
        device.activeMaxExposureDuration = most
        device.unlockForConfiguration()
    }

    // The system shows controls only if there is a delegate. Nothing else has to change for them.
    func sessionControlsDidBecomeActive(_ session: AVCaptureSession) {}
    func sessionControlsWillEnterFullscreenAppearance(_ session: AVCaptureSession) {}
    func sessionControlsWillExitFullscreenAppearance(_ session: AVCaptureSession) {}
    func sessionControlsDidBecomeInactive(_ session: AVCaptureSession) {}

    func captureOutput(
        _ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from connection: AVCaptureConnection
    ) {
        let now = sample.presentationTimeStamp
        if let idle, now >= idle, now - idle < Self.interval { return }
        guard let frame = sample.imageBuffer else { return }
        idle = process(frame) ? nil : now
    }

    /// Reads a frame if somebody waits for what it shows, and tells whether it shows a code.
    @discardableResult
    func process(_ frame: CVPixelBuffer) -> Bool {
        guard let handler = handler.withLock({ $0 }) else { return false }
        let sights = sights(of: frame)
        handler.run(.sight(sights))
        return !sights.isEmpty
    }

    func sights(of frame: CVPixelBuffer) -> [Sight] {
        guard let seen = try? tracker?.update(frame) else { return [] }
        let width = CGFloat(CVPixelBufferGetWidth(frame))
        let height = CGFloat(CVPixelBufferGetHeight(frame))
        return seen.map { sight in
            let corners = sight.reading.corners.map { CGPoint(x: $0.x / width, y: $0.y / height) }
            return Sight(id: sight.id, reading: sight.reading, corners: corners)
        }
    }
}
