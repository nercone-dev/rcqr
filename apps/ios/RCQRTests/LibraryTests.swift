import Foundation
import Testing
@testable import RCQR

@MainActor
struct LibraryTests {
    private let folder: URL = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    private var file: URL { folder.appending(path: "library.json") }

    private func write(_ text: String) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data(text.utf8).write(to: file)
    }

    private func allow(_ permissions: Int, on url: URL) throws {
        try FileManager.default.setAttributes([.posixPermissions: permissions], ofItemAtPath: url.path)
    }

    @Test func whatIsSavedStays() throws {
        let library = Library(file: file)
        #expect(library.codes.isEmpty && library.failure == nil)
        let draft = Draft(text: "a", colors: .light, errorCorrection: .high)
        try library.save(Draft(text: "older"))
        try library.save(draft)
        var palette = CustomPalette(name: "Mine", colors: .vivid)
        try library.save(palette)
        palette.name = "Renamed"
        try library.save(palette)

        let again = Library(file: file)
        #expect(again.codes.map(\.draft.text) == ["a", "older"])
        #expect(again.contains(draft))
        #expect(again.palettes == [palette])
        try again.remove([again.codes[0].id])
        try again.remove(palette)
        let last = Library(file: file)
        #expect(last.codes.map(\.draft.text) == ["older"] && last.palettes.isEmpty)
    }

    @Test func textsThatOnlyLookTheSameAreDifferent() throws {
        let library = Library(file: file)
        try library.save(Draft(text: "\u{304C}"))
        #expect(!library.contains(Draft(text: "\u{304B}\u{3099}")))
    }

    @Test(arguments: ["broken", #"{"version":0,"codes":[],"palettes":[]}"#])
    func aDamagedFileIsPutAside(text: String) throws {
        try write(text)
        let library = Library(file: file)
        let kept = try #require(library.damaged)
        try library.save(Draft(text: "new"))
        #expect(try Data(contentsOf: kept) == Data(text.utf8))
        #expect(Library(file: file).codes.count == 1)
    }

    /// The application can end before anybody read that something is damaged.
    @Test func damageIsToldUntilItWasRead() throws {
        try write("broken")
        let kept = try #require(Library(file: file).damaged)
        let library = Library(file: file)
        #expect(library.damaged == kept && library.failure == nil)
        library.forgetDamage()
        #expect(library.damaged == nil)
        #expect(Library(file: file).damaged == nil)
        #expect(try Data(contentsOf: kept) == Data("broken".utf8))
    }

    @Test func idsAreUnique() throws {
        try Library(file: file).save(Draft(text: "a"))
        let text = try String(contentsOf: file, encoding: .utf8)
        let code = try #require(text.firstMatch(of: /"codes":\[(.*)\]/.repetitionBehavior(.reluctant))).1
        try write(text.replacing(code, with: "\(code),\(code)"))
        let library = Library(file: file)
        #expect(library.codes.map(\.draft.text) == ["a", "a"] && library.failure == nil)
        try library.remove([library.codes[0].id])
        #expect(library.codes.count == 1)
    }

    @Test func theSameCodeIsKeptOnceAndComesFirst() throws {
        let library = Library(file: file)
        for text in ["a", "b", "a"] { try library.save(Draft(text: text)) }
        #expect(library.codes.map(\.draft.text) == ["a", "b"])
        try library.save(Draft(text: "a", errorCorrection: .high))
        #expect(library.codes.count == 3)
    }

    @Test func aFileThatCannotBeReadNowIsLeftAlone() throws {
        try Library(file: file).save(Draft(text: "a"))
        try allow(0o000, on: file)
        let library = Library(file: file)
        #expect(library.failure == .unreadable && library.damaged == nil)
        #expect(throws: Library.Failure.unreadable) { try library.save(Draft(text: "b")) }
        try allow(0o600, on: file)
        library.retry()
        #expect(library.failure == nil && library.codes.map(\.draft.text) == ["a"])
    }

    @Test func aNewerVersionIsNotOverwritten() throws {
        let newer = #"{"version":2,"codes":"another form"}"#
        try write(newer)
        let library = Library(file: file)
        #expect(throws: Library.Failure.newerVersion) { try library.save(Draft(text: "b")) }
        #expect(try Data(contentsOf: file) == Data(newer.utf8))
    }

    @Test func whatCannotBeWrittenDoesNotCount() throws {
        let library = Library(file: file)
        try library.save(Draft(text: "a"))
        try allow(0o500, on: folder)
        defer { try? allow(0o700, on: folder) }
        #expect(throws: (any Error).self) { try library.save(Draft(text: "b")) }
        #expect(library.codes.map(\.draft.text) == ["a"])
    }
}
