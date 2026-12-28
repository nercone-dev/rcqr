import Foundation

extension Library {
    /// Changes something, and tells how it went.
    func attempt(_ body: (Library) throws -> Void, success: LocalizedStringResource) -> Notice {
        do {
            try body(self)
            return .success(success)
        } catch let failure as Failure {
            return .failure(failure.text)
        } catch {
            return .failure("Could not be saved. There may be too little space.")
        }
    }
}

extension Library.Failure {
    var text: LocalizedStringResource {
        switch self {
        case .unreadable:
            "The file with your saved codes and palettes cannot be read right now. It was not changed. Nothing new can be saved until it can be read again."
        case .newerVersion:
            "Your codes and palettes were saved by a newer version of RCQR. Update the app to use them. Nothing can be saved until then."
        }
    }
}
