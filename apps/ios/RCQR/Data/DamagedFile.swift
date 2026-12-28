import SwiftUI
import UniformTypeIdentifiers

/// A file of the library that was put aside as it is damaged, to be written elsewhere as it is.
nonisolated struct DamagedFile: FileDocument {
    static let readableContentTypes: [UTType] = [.json]

    private let data: Data

    init?(url: URL) {
        guard let data = try? Data(contentsOf: url) else { return nil }
        self.data = data
    }

    init(configuration: ReadConfiguration) throws {
        data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
