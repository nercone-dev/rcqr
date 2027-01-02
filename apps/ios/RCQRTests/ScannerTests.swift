import CoreGraphics
import Foundation
import Testing
@testable import RCQR

@MainActor
struct ScannerTests {
    private func sight(_ text: String, id: UInt64 = 0) async throws -> Camera.Sight {
        let symbol = try CodeSymbol(text: text, colors: .dark, errorCorrection: .medium)
        let reading = try await ImageSource.read(try symbol.png(side: 200)).readings[0]
        return Camera.Sight(id: id, reading: reading, corners: [.zero])
    }

    @Test func nothingOpensBeforeACodeIsChosen() async throws {
        let scanner = Scanner()
        let (first, second) = (try await sight("first"), try await sight("second", id: 1))
        let run = scanner.begin()
        scanner.handle(.sight([first]), of: run)
        #expect(scanner.found == nil && scanner.news == 1)
        // One that comes later stands beside the first, which keeps its place.
        scanner.handle(.sight([second, first]), of: run)
        #expect(scanner.found == nil && scanner.news == 2)
        #expect(scanner.codes.codes.map(\.reading.text) == ["first", "second"])
        scanner.handle(.sight([first, second]), of: run)
        #expect(scanner.news == 2)
        scanner.open(scanner.codes.codes[1].id)
        #expect(scanner.found?.readings.map(\.text) == ["first", "second"] && scanner.selected == 1)
        // What was read stays marked behind the result, whatever still comes from the camera.
        scanner.stop()
        scanner.handle(.sight([]), of: run)
        #expect(scanner.codes.codes.allSatisfy { $0.corners != nil })
        scanner.found = nil
        #expect(scanner.selected == nil)
        scanner.open()
        #expect(scanner.found?.readings.count == 2 && scanner.selected == nil)
    }

    @Test func oneCodeIsShownWithoutAChoice() async throws {
        let scanner = Scanner()
        scanner.open()
        #expect(scanner.found == nil)
        scanner.handle(.sight([try await sight("only")]), of: scanner.begin())
        scanner.open(scanner.codes.codes[0].id)
        #expect(scanner.found?.readings.map(\.text) == ["only"] && scanner.selected == nil)
    }

    @Test func aCodeThatIsGoneOpensNoOther() async throws {
        let scanner = Scanner()
        scanner.handle(.sight([try await sight("here")]), of: scanner.begin())
        scanner.open(UUID())
        #expect(scanner.found == nil && scanner.handoff(UUID()) == nil)
    }

    /// A few kilobytes can stand for an image that takes gigabytes of memory.
    @Test func hugeImagesAreRefused() async throws {
        // A black PNG image with one bit per pixel.
        func png(side: UInt32) throws -> Data {
            func chunk(_ type: String, _ body: [UInt8]) -> [UInt8] {
                let content = Array(type.utf8) + body
                var crc: UInt32 = ~0
                for byte in content {
                    crc ^= UInt32(byte)
                    for _ in 0 ..< 8 { crc = crc & 1 == 1 ? crc >> 1 ^ 0xEDB8_8320 : crc >> 1 }
                }
                return bytes(UInt32(body.count)) + content + bytes(~crc)
            }
            func bytes(_ value: UInt32) -> [UInt8] { withUnsafeBytes(of: value.bigEndian, Array.init) }
            // Each row begins with the number of its filter.
            let pixels = Data(count: Int(side) * (1 + Int(side + 7) / 8))
            // The checksum of zeros.
            let sum = UInt32(pixels.count % 65_521) << 16 | 1
            let packed = [0x78, 0x9C] + Array(try (pixels as NSData).compressed(using: .zlib) as Data) + bytes(sum)
            return Data([0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] + chunk("IHDR", bytes(side) + bytes(side) + [1, 0, 0, 0, 0])
                + chunk("IDAT", packed) + chunk("IEND", []))
        }
        // It is taken for what it is, and only its size is refused.
        await #expect(throws: RCQRError.notFound) { try await ImageSource.read(png(side: 1_000)) }
        let huge = try png(side: 15_000)
        #expect(huge.count < 1 << 17)
        await #expect(throws: RCQRError.tooLarge) { try await ImageSource.read(huge) }
        await #expect(throws: RCQRError.tooLarge) { try await ImageSource.read(Data(count: ImageSource.maxBytes + 1)) }
    }

    @Test func codesStayInTheListForAMomentButTheirOutlinesDoNot() async throws {
        var sights = CodesInSight()
        var isNew: Bool
        let (a, b) = (try await sight("a"), try await sight("b", id: 1))
        let start = ContinuousClock.now
        isNew = sights.see([a, b], at: start)
        #expect(isNew)
        let blurred = start + CodesInSight.outline / 2
        isNew = sights.see([b], at: blurred)
        #expect(!isNew && sights.codes.allSatisfy { $0.corners != nil })
        _ = sights.see([b], at: start + CodesInSight.outline + .milliseconds(1))
        #expect(sights.codes.map { $0.corners == nil } == [true, false])
        // The tracker has given it another number meanwhile.
        let again = Camera.Sight(id: 7, reading: a.reading, corners: a.corners)
        isNew = sights.see([again, b], at: start + CodesInSight.memory)
        #expect(!isNew && sights.codes.map(\.reading.text) == ["a", "b"] && sights.codes[0].corners != nil)
        // A copy beside it is another code.
        isNew = sights.see([again, b, Camera.Sight(id: 8, reading: a.reading, corners: [])], at: start + CodesInSight.memory)
        #expect(isNew && sights.codes.count == 3)
        isNew = sights.see([], at: start + CodesInSight.memory * 2 + .milliseconds(1))
        #expect(!isNew && sights.codes.isEmpty)
    }

    @Test func codesGetTimeToBeSeenAgainAfterAPause() async throws {
        var sights = CodesInSight()
        let (a, start) = (try await sight("a"), ContinuousClock.now)
        _ = sights.see([a], at: start)
        let later = start + .seconds(100)
        sights.resume(at: later)
        var isNew = sights.see([], at: later + CodesInSight.start)
        #expect(!isNew && sights.codes.count == 1 && sights.codes[0].corners == nil)
        isNew = sights.see([a], at: later + CodesInSight.start)
        #expect(!isNew && sights.codes[0].corners != nil)
        sights.forget()
        isNew = sights.see([a], at: later)
        #expect(isNew)
    }

    @Test func codesReachTheApplicationFromTheCaptureExtension() async throws {
        let readings = [try await sight("a").reading, try await sight("b").reading]
        let handoff = CodeHandoff(readings: readings, selected: 1)
        let activity = try handoff.activity()
        #expect(CodeHandoff(activity) == handoff)
        let scanner = Scanner()
        scanner.show(handoff)
        #expect(scanner.found?.readings == readings && scanner.selected == 1)
        // What comes from elsewhere can be anything.
        #expect(CodeHandoff(try CodeHandoff(readings: readings, selected: 2).activity()) == nil)
        #expect(CodeHandoff(try CodeHandoff(readings: [], selected: nil).activity()) == nil)
        activity.userInfo = ["codes": Data([1])]
        #expect(CodeHandoff(activity) == nil)
        activity.userInfo = nil
        #expect(CodeHandoff(activity) == nil)
    }

    @Test func framesOfAStoppedCameraDoNotCount() async throws {
        let scanner = Scanner()
        let code = try await sight("late")
        let run = scanner.begin()
        scanner.stop()
        scanner.handle(.sight([code]), of: run)
        #expect(scanner.found == nil && scanner.codes.codes.isEmpty)
    }

    @Test func troubleWithTheCameraIsTold() {
        let scanner = Scanner()
        let run = scanner.begin()
        scanner.handle(.running, of: run)
        #expect(scanner.state == .running)
        scanner.handle(.trouble(.inUse), of: run)
        #expect(scanner.state == .trouble(.inUse))
        scanner.handle(.running, of: run)
        #expect(scanner.state == .running)
        scanner.handle(.torch(true), of: run)
        #expect(scanner.isTorchOn)
    }

    @Test func aCancelledImageIsNotShown() async throws {
        let scanner = Scanner()
        let png = try CodeSymbol(text: "a", colors: .dark, errorCorrection: .low).png(side: 200)
        scanner.read {
            try? await Task.sleep(for: .milliseconds(100))
            return png
        }
        #expect(scanner.isReading)
        scanner.leave()
        // At once, however long the image takes.
        #expect(!scanner.isReading)
        try await Task.sleep(for: .milliseconds(600))
        #expect(scanner.found == nil && scanner.problem == nil && !scanner.isReading)
        scanner.read { png }
        while scanner.isReading { try await Task.sleep(for: .milliseconds(10)) }
        #expect(scanner.found?.readings.first?.text == "a" && scanner.found?.image?.readings.first?.corners.count == 4)
    }
}
