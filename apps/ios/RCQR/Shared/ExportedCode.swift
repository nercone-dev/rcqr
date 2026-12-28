import CoreTransferable
import UniformTypeIdentifiers

/// A code as an image file, made when it is needed.
nonisolated struct ExportedCode: Transferable, Sendable {
    enum Format: Sendable {
        case png, svg

        var type: UTType {
            switch self {
            case .png: .png
            case .svg: .svg
            }
        }
    }

    /// The least width of a PNG image, in pixels: sharp when it is printed at 8 cm.
    static let side: Int = 1024

    let symbol: CodeSymbol
    let format: Format

    /// With the time, so that several can be in one place.
    private var name: String {
        let time = Date.now.formatted(
            .verbatim(
                "\(year: .defaultDigits)\(month: .twoDigits)\(day: .twoDigits)-\(hour: .twoDigits(clock: .twentyFourHour, hourCycle: .zeroBased))\(minute: .twoDigits)\(second: .twoDigits)",
                locale: Locale(identifier: "en_US_POSIX"), timeZone: .current, calendar: Calendar(identifier: .gregorian)
            )
        )
        return "RCQR-\(time)"
    }

    var data: Data {
        get throws {
            switch format {
            case .png: try symbol.png(side: Self.side)
            case .svg: try symbol.svg()
            }
        }
    }

    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(exportedContentType: .png) { try $0.data }
            .exportingCondition { $0.format == .png }
            .suggestedFileName { "\($0.name).png" }
        DataRepresentation(exportedContentType: .svg) { try $0.data }
            .exportingCondition { $0.format == .svg }
            .suggestedFileName { "\($0.name).svg" }
    }
}
