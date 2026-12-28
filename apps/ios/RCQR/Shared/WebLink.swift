import Foundation

/// A link to a page, as only those may be opened from a code of unknown origin.
nonisolated struct WebLink: Equatable, Sendable {
    let url: URL
    /// The server that is really asked, which the beginning of a link can disguise.
    let host: String

    /// `nil` for whatever is no complete HTTP or HTTPS link.
    init?(_ text: String) {
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        // What is shown would not be what is opened.
        guard VisibleText.of(text) == text, !text.contains(where: \.isNewline),
              !text.unicodeScalars.contains(where: VisibleText.isSelectorOrJoiner),
              let scheme = text.firstRange(of: "://"),
              ["http", "https"].contains(text[..<scheme.lowerBound].lowercased())
        else { return nil }
        let rest = text[scheme.upperBound...]
        let server = rest.prefix { !"/?#".contains($0) }
        // Programs disagree about what this means here.
        guard !server.contains("\\"),
              let url = URL(string: "\(text[..<scheme.upperBound])\(server)\(Self.encoded(rest[server.endIndex...]))"),
              // In ASCII, as some letters of other scripts look like Latin ones.
              let host = URLComponents(url: url, resolvingAgainstBaseURL: false)?.encodedHost?.lowercased(),
              Self.isServer(host), (0 ... 65535).contains(url.port ?? 0)
        else { return nil }
        self.url = url
        self.host = host
    }

    /// What follows the server, with whatever a link cannot contain as an escape. Those that are there stay.
    private static func encoded(_ rest: Substring) -> String {
        var out = ""
        let bytes = Array(rest.utf8)
        let allowed = Set("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~:/?#[]@!$&'()*+,;=".utf8)
        let digits = Set("0123456789ABCDEFabcdef".utf8)
        for (place, byte) in bytes.enumerated() {
            let isEscape = byte == UInt8(ascii: "%") && place + 2 < bytes.count
                && digits.contains(bytes[place + 1]) && digits.contains(bytes[place + 2])
            if isEscape || allowed.contains(byte) {
                out.unicodeScalars.append(Unicode.Scalar(byte))
            } else {
                out += String(format: "%%%02X", byte)
            }
        }
        return out
    }

    /// Whether this can be the name or IPv4 address of a server: letters, digits and hyphens between dots.
    private static func isServer(_ host: String) -> Bool {
        guard host.utf8.count <= 253 else { return false }
        return host.split(separator: ".", omittingEmptySubsequences: false).allSatisfy { label in
            (1 ... 63).contains(label.utf8.count) && !label.hasPrefix("-") && !label.hasSuffix("-")
                && label.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") }
        }
    }
}
