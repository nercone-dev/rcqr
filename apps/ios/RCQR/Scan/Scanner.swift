import Foundation
import Observation

/// Reads codes with the camera and from images, and holds what was found.
@Observable
final class Scanner {
    /// A reading that is shown.
    struct Find: Identifiable {
        let id: UUID = UUID()
        let reading: CodeReading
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
    private(set) var sight: Camera.Sight?
    private(set) var isTorchOn: Bool = false
    private(set) var isReading: Bool = false
    var found: Find?
    var problem: RCQRError?

    private let clock: ContinuousClock = ContinuousClock()
    /// Each start has a number, so that what comes from an earlier one is left out.
    @ObservationIgnored private var run: Int = 0
    /// When a code was seen last.
    @ObservationIgnored private var seen: ContinuousClock.Instant = ContinuousClock.now
    @ObservationIgnored private var sightings: Sightings = Sightings()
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
        // The last picture stays behind a result, and so does the outline in it.
        if found == nil { sight = nil }
        isTorchOn = false
        sightings.pause(at: clock.now)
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
        sightings.forget()
        if case .trouble = state { state = .stopped }
    }

    func setTorch(_ isOn: Bool) {
        wantsTorch = isOn
        camera.setTorch(isOn)
    }

    /// Shows the result for the code in sight once more.
    func showAgain() {
        if let sight { found = Find(reading: sight.reading) }
    }

    /// Begins to wait for events, and gives the number that they need.
    func begin() -> Int {
        run += 1
        state = .starting
        sight = nil
        sightings.resume(at: clock.now)
        return run
    }

    func handle(_ event: Camera.Event, of run: Int) {
        guard run == self.run else { return }
        switch event {
        case .running:
            state = .running
        case .trouble(let trouble):
            state = .trouble(trouble)
            sight = nil
        case .torch(let isOn):
            isTorchOn = isOn
            wantsTorch = isOn
        case .sight(let sight):
            if sight != nil {
                self.sight = sight
                seen = clock.now
            } else if clock.now - seen > Sightings.outOfSight {
                // A few frames without a code can just be blurred.
                self.sight = nil
            }
            if let sight, sightings.see(sight.reading.data, at: clock.now), found == nil {
                found = Find(reading: sight.reading)
            }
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
            case .success(let image): found = Find(reading: image.reading, image: image)
            case .failure(let error): problem = error as? RCQRError ?? .image
            }
        }
    }
}
