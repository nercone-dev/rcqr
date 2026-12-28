import Foundation
import Testing
@testable import RCQR

nonisolated struct TextTests {
    @Test func hiddenCharactersAreWrittenOut() {
        #expect(VisibleText.of("a\u{202E}b\u{200B}c\u{7}") == "a\\u{202E}b\\u{200B}c\\u{7}")
        for hidden: Unicode.Scalar in [
            "\u{AD}", "\u{34F}", "\u{61C}", "\u{115F}", "\u{180E}", "\u{2028}", "\u{2066}", "\u{2800}", "\u{3164}", "\u{FEFF}",
            "\u{FFA0}", "\u{E0041}",
        ] {
            let code = String(hidden.value, radix: 16, uppercase: true)
            #expect(VisibleText.of(String(Character(hidden))) == "\\u{\(code)}")
        }
        let plain = "日本語\n\tمرحبا 👨‍👩‍👧 ❤️ 葛\u{E0100}"
        #expect(VisibleText.of(plain) == plain)
        #expect(VisibleText.hex(Data([0, 171])) == "00 AB")
    }

    /// The same table as in the tests of the Android application.
    @Test(arguments: [
        ("https://nercone.dev/a?b=c", "nercone.dev", nil),
        ("HTTP://EXAMPLE.com", "example.com", nil),
        // The server is what counts, not the beginning.
        ("https://apple.com@evil.example/", "evil.example", nil),
        // A Cyrillic letter in front.
        ("https://аpple.com/", "xn--pple-43d.com", nil),
        ("https://faß.de/", "xn--fa-hia.de", nil),
        ("https://example.com/a|b", "example.com", "https://example.com/a%7Cb"),
        ("https://example.com/a\\b", "example.com", "https://example.com/a%5Cb"),
        ("https://example.com/100%?a=%20%zz", "example.com", "https://example.com/100%25?a=%20%25zz"),
    ] as [(String, String, String?)])
    func linksToPages(text: String, host: String, address: String?) {
        let link = WebLink(text)
        #expect(link?.host == host)
        if let address { #expect(link?.url.absoluteString == address) }
    }

    @Test(arguments: [
        "", "nercone.dev", "javascript:alert(1)", "tel:110", "https://", "https:///a", "ftp://example.com/",
        "https://example.com/\u{202E}gpj", "https://exam\u{200D}ple.com", "https://exam\u{FE0F}ple.com",
        "see https://example.com", "https://%65vil.example/", "https://example.com\\@evil.example",
        "https://exam_ple.com/", "https://example.com/\nsecond line", "https://a..example/", "https://-a.example/",
        "https://a.example:99999/", "http://a,b.example/",
    ])
    func whatIsNoLinkToAPage(text: String) {
        #expect(WebLink(text) == nil)
    }
}
