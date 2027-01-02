import CoreGraphics
import Foundation

/// The codes that the camera sees, in the order in which they came.
///
/// One that is not read for a moment, as in a blurred frame, stays for a while: a list of them
/// would otherwise move under the finger of somebody who is about to choose.
struct CodesInSight {
    struct Code: Identifiable {
        let id: UUID = UUID()
        /// The number that the tracker gave it last.
        fileprivate(set) var track: UInt64
        fileprivate(set) var reading: CodeReading {
            didSet { if reading.text != oldValue.text { preview = reading.preview } }
        }
        /// `CodeReading.preview`, which takes too long for each frame if the text is long.
        fileprivate(set) var preview: String
        /// From (0, 0) to (1, 1) as the camera sees them; `nil` while it is not seen.
        fileprivate(set) var corners: [CGPoint]?
        fileprivate var seen: ContinuousClock.Instant
        fileprivate var until: ContinuousClock.Instant
    }

    /// An outline that stays longer than this lags behind its code.
    static let outline: Duration = .milliseconds(150)
    static let memory: Duration = .seconds(2)
    /// Enough for the camera to start and find its focus.
    static let start: Duration = .seconds(3)

    private(set) var codes: [Code] = []

    /// Takes what a frame shows, and tells whether any of it is news.
    mutating func see(_ sights: [Camera.Sight], at now: ContinuousClock.Instant) -> Bool {
        codes.removeAll { $0.until < now }
        var isNew = false
        for sight in sights {
            let place = codes.firstIndex { $0.track == sight.id }
                // The tracker forgets a code sooner. Copies in sight are others.
                ?? codes.firstIndex { code in
                    code.reading.data == sight.reading.data && !sights.contains { $0.id == code.track }
                }
            let until = now + Self.memory
            guard let place else {
                codes.append(Code(track: sight.id, reading: sight.reading, preview: sight.reading.preview, corners: sight.corners, seen: now, until: until))
                isNew = true
                continue
            }
            codes[place].track = sight.id
            codes[place].reading = sight.reading
            codes[place].corners = sight.corners
            codes[place].seen = now
            codes[place].until = max(codes[place].until, until)
        }
        for place in codes.indices where now - codes[place].seen > Self.outline { codes[place].corners = nil }
        return isNew
    }

    /// The camera starts again, and gets some seconds to see what it saw before.
    mutating func resume(at now: ContinuousClock.Instant) {
        for place in codes.indices {
            codes[place].corners = nil
            codes[place].until = now + Self.start
        }
    }

    mutating func forget() {
        codes = []
    }
}
