import Foundation
import Observation

/// What the user has saved, in one file on this device.
///
/// A change counts only once it is written.
@Observable
final class Library {
    /// Why something could not be saved.
    enum Failure: Error {
        /// The file is there, but cannot be read now, so it must not be replaced.
        case unreadable
        /// A newer version of the app has written the file.
        case newerVersion
    }

    nonisolated private struct Contents: Codable {
        static let currentVersion: Int = 1

        var version: Int = Self.currentVersion
        var codes: [SavedCode] = []
        var palettes: [CustomPalette] = []
    }

    nonisolated private struct Header: Decodable {
        let version: Int
    }

    static var defaultFile: URL {
        URL.applicationSupportDirectory.appending(path: "library.json")
    }

    private var contents: Contents = Contents()
    private let file: URL
    /// Why nothing can be saved, if that is so.
    private(set) var failure: Failure?
    /// Where a damaged file was put, until the user was told.
    var damaged: URL?

    /// The codes, the newest first.
    var codes: [SavedCode] { contents.codes }
    var palettes: [CustomPalette] { contents.palettes }

    init(file: URL) {
        self.file = file
        load()
    }

    /// Reads the file again if that was not possible before, as while the device was locked.
    func retry() {
        if failure == .unreadable { load() }
    }

    private func load() {
        failure = nil
        let data: Data
        do {
            data = try Data(contentsOf: file)
        } catch CocoaError.fileReadNoSuchFile {
            return
        } catch {
            failure = .unreadable
            return
        }
        do {
            let version = try JSONDecoder().decode(Header.self, from: data).version
            guard version <= Contents.currentVersion else {
                failure = .newerVersion
                return
            }
            guard version == Contents.currentVersion else {
                throw DecodingError.dataCorrupted(.init(codingPath: [], debugDescription: "unknown version"))
            }
            contents = try JSONDecoder().decode(Contents.self, from: data)
        } catch {
            // What is damaged may still be worth something to the user.
            let name = "library-\(Int(Date.now.timeIntervalSince1970)).json"
            let kept = file.deletingLastPathComponent().appending(path: name)
            do {
                try FileManager.default.moveItem(at: file, to: kept)
                damaged = kept
            } catch {
                failure = .unreadable
            }
        }
    }

    func save(_ draft: Draft) throws {
        try change { $0.codes.insert(SavedCode(draft: draft), at: 0) }
    }

    func contains(_ draft: Draft) -> Bool {
        contents.codes.contains { $0.draft == draft }
    }

    func remove(_ codes: Set<SavedCode.ID>) throws {
        try change { $0.codes.removeAll { codes.contains($0.id) } }
    }

    /// Adds a palette, or replaces the one that it is a new state of.
    func save(_ palette: CustomPalette) throws {
        try change { contents in
            if let index = contents.palettes.firstIndex(where: { $0.id == palette.id }) {
                contents.palettes[index] = palette
            } else {
                contents.palettes.append(palette)
            }
        }
    }

    func remove(_ palette: CustomPalette) throws {
        try change { $0.palettes.removeAll { $0.id == palette.id } }
    }

    private func change(_ body: (inout Contents) -> Void) throws {
        if let failure { throw failure }
        var changed = contents
        body(&changed)
        let folder = file.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try JSONEncoder().encode(changed).write(to: file, options: [.atomic, .completeFileProtection])
        contents = changed
    }
}
