import Foundation
import Observation

/// Reads codes with the camera and from images, and holds what was found.
@Observable
final class Scanner {
    /// A reading that is shown.
    struct Find: Identifiable {
        let id: UUID = UUID()
        let readings: [CodeReading]
        /// The image that it is from, if that is not the camera.
        var image: ReadImage?
    }

    enum State: Equatable {
        case stopped, starting, running
        case trouble(Camera.Trouble)
    }

    let camera: Camera = Camera()
    private(set) var state: State = .stopped
    /// What the camera sees now, or saw last if a result is shown.
    private(set) var codes: CodesInSight = CodesInSight()
    /// Counts the times that a new code came in sight.
    private(set) var news: Int = 0
    var selected: Int?
    private(set) var isTorchOn: Bool = false
    private(set) var isReading: Bool = false
    var found: Find? { didSet { selected = nil } }
    var problem: RCQRError?

    private let clock: ContinuousClock = ContinuousClock()
    /// Each start has a number, so that what comes from an earlier one is left out.
    @ObservationIgnored private var run: Int = 0
    @ObservationIgnored private var wantsTorch: Bool = false
    @ObservationIgnored private var reading: Task<Void, Never>?

    func start() {
        let run = begin()
        camera.start { [weak self] event in
            Task { @MainActor in self?.handle(event, of: run) }
        }
        if wantsTorch { camera.setTorch(true) }
    }

    func stop() {
        run += 1
        if case .trouble = state {} else { state = .stopped }
        isTorchOn = false
        camera.stop()
    }

    /// The light does not come back by itself when the application does.
    func forgetTorch() {
        wantsTorch = false
    }

    /// Forgets what belongs to one visit: the light, an image that is being read, and what was seen.
    func leave() {
        forgetTorch()
        cancelReading()
        codes.forget()
        if case .trouble = state { state = .stopped }
    }

    func setTorch(_ isOn: Bool) {
        wantsTorch = isOn
        camera.setTorch(isOn)
    }

    /// The codes in sight and the one of them that was chosen, if any was. `nil` if that one is
    /// gone, or there is none: another one must not open in its place.
    func handoff(_ chosen: CodesInSight.Code.ID?) -> CodeHandoff? {
        let place = codes.codes.firstIndex { $0.id == chosen }
        guard !codes.codes.isEmpty, chosen == nil || place != nil else { return nil }
        return CodeHandoff(readings: codes.codes.map(\.reading), selected: place)
    }

    /// Shows the result for the codes in sight: for the one that was chosen, or, if there are
    /// several, all of them to choose from.
    func open(_ chosen: CodesInSight.Code.ID? = nil) {
        if let handoff = handoff(chosen) { show(handoff) }
    }

    /// The same for codes that were read elsewhere.
    func show(_ handoff: CodeHandoff) {
        guard !handoff.readings.isEmpty else { return }
        found = Find(readings: handoff.readings)
        if handoff.readings.count > 1 { selected = handoff.selected }
    }

    /// Begins to wait for events, and gives the number that they need.
    func begin() -> Int {
        run += 1
        state = .starting
        codes.resume(at: clock.now)
        return run
    }

    func handle(_ event: Camera.Event, of run: Int) {
        guard run == self.run else { return }
        switch event {
        case .running:
            state = .running
        case .trouble(let trouble):
            state = .trouble(trouble)
            codes.forget()
        case .torch(let isOn):
            isTorchOn = isOn
            wantsTorch = isOn
        case .sight(let frame):
            // What is behind a result stays as it is.
            guard found == nil, !frame.isEmpty || !codes.codes.isEmpty else { return }
            if codes.see(frame, at: clock.now) { news += 1 }
        }
    }

    func cancelReading() {
        reading?.cancel()
        reading = nil
        isReading = false
    }

    /// Reads the code in an image.
    func read(_ load: @escaping @Sendable () async throws -> Data) {
        reading?.cancel()
        isReading = true
        reading = Task {
            let result: Result<ReadImage, any Error>
            do {
                result = .success(try await ImageSource.read(try await load()))
            } catch {
                result = .failure(error)
            }
            // It was cancelled, and what is shown now is about something else.
            guard !Task.isCancelled else { return }
            isReading = false
            switch result {
            case .success(let image): found = Find(readings: image.readings, image: image)
            case .failure(let error): problem = error as? RCQRError ?? .image
            }
        }
    }
}
