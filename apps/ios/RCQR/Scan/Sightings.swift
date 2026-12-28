import Foundation

/// Remembers which codes the camera sees, so that each is news only once: again after it was out of
/// sight. Several can take turns, as one is read per frame.
struct Sightings {
    private struct Sighting {
        let content: Data
        /// `nil` while the camera is stopped.
        var until: ContinuousClock.Instant?
    }

    /// A code that was not read for so long is gone. A few frames without it can just be blurred.
    static let outOfSight: Duration = .milliseconds(600)
    /// Enough for the camera to start and find its focus.
    static let pause: Duration = .seconds(3)

    private var known: [Sighting] = []

    /// Whether the content of a code that is seen now is news.
    mutating func see(_ content: Data, at now: ContinuousClock.Instant) -> Bool {
        forgetOld(now)
        guard let place = known.firstIndex(where: { $0.content == content }) else {
            known.append(Sighting(content: content, until: now + Self.outOfSight))
            return true
        }
        if let until = known[place].until { known[place].until = max(until, now + Self.outOfSight) }
        return false
    }

    /// The camera stops. What it sees now stays known until it has seen something again.
    mutating func pause(at now: ContinuousClock.Instant) {
        forgetOld(now)
        for place in known.indices { known[place].until = nil }
    }

    /// The camera starts, and gets some seconds to see what it saw before.
    mutating func resume(at now: ContinuousClock.Instant) {
        for place in known.indices { known[place].until = now + Self.pause }
    }

    /// Everything is news again.
    mutating func forget() {
        known = []
    }

    private mutating func forgetOld(_ now: ContinuousClock.Instant) {
        known.removeAll { sighting in sighting.until.map { $0 < now } ?? false }
    }
}
