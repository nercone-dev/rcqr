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

        /// With new IDs for what has that of something before it. Deleting one would delete both.
        func withUniqueIDs() -> Contents {
            var contents = self
            var known: Set<UUID> = []
            for index in contents.codes.indices where !known.insert(contents.codes[index].id).inserted {
                contents.codes[index].id = UUID()
            }
            for index in contents.palettes.indices where !known.insert(contents.palettes[index].id).inserted {
                contents.palettes[index].id = UUID()
            }
            return contents
        }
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
    /// Where a damaged file was put, until the user was told, also if the application ends before.
    private(set) var damaged: URL?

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

    /// The user knows about the damaged file. If there is another one, it is next.
    func forgetDamage() {
        guard let damaged else { return }
        // If that fails, it is told again the next time.
        self.damaged = (try? Data().write(to: Self.mark(damaged))) == nil ? nil : untold()
    }

    /// The latest damaged file that the user was not told about.
    private func untold() -> URL? {
        let folder = file.deletingLastPathComponent()
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        return files.filter { $0.lastPathComponent.hasPrefix("library-") && $0.pathExtension == "json" }
            .filter { !FileManager.default.fileExists(atPath: Self.mark($0).path) }
            .max { $0.lastPathComponent < $1.lastPathComponent }
    }

    /// The file beside a damaged one that says that the user was told about it.
    private static func mark(_ damaged: URL) -> URL { damaged.appendingPathExtension("told") }

    private func load() {
        read()
        damaged = untold()
    }

    private func read() {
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
            contents = try JSONDecoder().decode(Contents.self, from: data).withUniqueIDs()
        } catch {
            // What is damaged may still be worth something to the user.
            let name = "library-\(Int(Date.now.timeIntervalSince1970)).json"
            let kept = file.deletingLastPathComponent().appending(path: name)
            do {
                try FileManager.default.moveItem(at: file, to: kept)
            } catch {
                failure = .unreadable
            }
        }
    }

    /// Puts a code in front. The same code is not kept twice.
    func save(_ draft: Draft) throws {
        try change { contents in
            contents.codes.removeAll { $0.draft == draft }
            contents.codes.insert(SavedCode(draft: draft), at: 0)
        }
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
