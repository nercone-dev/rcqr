import CRCQR
import Foundation

/// Why the library could not do something.
nonisolated enum RCQRError: Error, Equatable {
    /// The text does not fit in a code of this error correction level.
    case capacity
    /// The colors cannot be told apart.
    case palette
    /// The image shows no code that can be read.
    case notFound
    /// What was chosen is no image that can be opened.
    case image
    /// The text is in a character set that is not supported.
    case text
    case tooLarge
    case outOfMemory
    case failure

    /// Throws unless a function of the library succeeded.
    static func check(_ status: rcqr_status) throws(RCQRError) {
        switch status {
        case RCQR_OK: return
        case RCQR_CAPACITY: throw .capacity
        case RCQR_PALETTE: throw .palette
        case RCQR_NOT_FOUND: throw .notFound
        case RCQR_TEXT: throw .text
        case RCQR_TOO_LARGE: throw .tooLarge
        case RCQR_OUT_OF_MEMORY: throw .outOfMemory
        default: throw .failure
        }
    }

    /// The bytes that a function of the library gives.
    static func bytes(_ body: (UnsafeMutablePointer<rcqr_bytes>) -> rcqr_status) throws(RCQRError) -> Data {
        var bytes = rcqr_bytes()
        try check(body(&bytes))
        defer { rcqr_bytes_free(bytes) }
        return Data(bytes: bytes.data, count: bytes.length)
    }
}

extension RCQRError: LocalizedError {
    var errorDescription: String? {
        switch self {
        case .capacity: String(localized: "This text is too long for a code. Please shorten it.")
        case .palette: String(localized: "Cannot be used: the colors are too similar")
        case .notFound: String(localized: "No code was found in this image.")
        case .image, .tooLarge: String(localized: "This image cannot be opened.")
        case .text, .outOfMemory, .failure: String(localized: "That did not work. Please try again.")
        }
    }
}
