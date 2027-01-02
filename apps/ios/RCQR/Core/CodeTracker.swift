import CRCQR
import CoreVideo

/// Follows the codes in the frames of a camera. Only one thread at a time may use it.
nonisolated final class CodeTracker {
    /// A code in a frame.
    struct Sight: Sendable {
        /// The same for the same code in each frame.
        let id: UInt64
        let reading: CodeReading
    }

    private let handle: OpaquePointer

    init() throws(RCQRError) {
        var handle: OpaquePointer?
        try RCQRError.check(rcqr_tracker_new(&handle))
        guard let handle else { throw .failure }
        self.handle = handle
    }

    deinit { rcqr_tracker_free(handle) }

    /// The codes in the next frame, those that came first before the others.
    func update(_ frame: CVPixelBuffer) throws(RCQRError) -> [Sight] {
        try CodeReading.all(frame: frame) { pixels, length, width, height, stride, format, readings in
            rcqr_tracker_update(handle, pixels, length, width, height, stride, format, readings)
        }.map { Sight(id: $0, reading: $1) }
    }
}
