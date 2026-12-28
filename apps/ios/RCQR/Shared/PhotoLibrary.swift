import Photos

/// The photos of the user, to which this app can only add.
nonisolated enum PhotoLibrary {
    enum Failure: Error {
        case notAllowed
    }

    @concurrent
    static func add(_ code: ExportedCode) async throws {
        let status = await PHPhotoLibrary.requestAuthorization(for: .addOnly)
        guard status == .authorized || status == .limited else { throw Failure.notAllowed }
        let data = try code.data
        try await PHPhotoLibrary.shared().performChanges {
            PHAssetCreationRequest.forAsset().addResource(with: .photo, data: data, options: nil)
        }
    }
}
