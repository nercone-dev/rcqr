import CoreGraphics
import Foundation
import Testing
@testable import RCQR

@MainActor
struct ScannerTests {
    private func sight(_ text: String) async throws -> Camera.Event {
        let symbol = try CodeSymbol(text: text, colors: .dark, errorCorrection: .medium)
        let reading = try await ImageSource.read(try symbol.png(side: 200)).readings[0]
        return .sight([Camera.Sight(reading: reading, corners: [.zero])])
    }

    @Test func aCodeInSightIsShownOnce() async throws {
        let scanner = Scanner()
        let (first, second) = (try await sight("first"), try await sight("second"))
        var run = scanner.begin()
        scanner.handle(first, of: run)
        #expect(scanner.found?.readings.first?.text == "first")
        scanner.stop()
        // What was read stays marked behind the result.
        #expect(!scanner.sights.isEmpty)
        scanner.found = nil
        run = scanner.begin()
        scanner.handle(first, of: run)
        #expect(scanner.found == nil)
        scanner.showAgain()
        #expect(scanner.found?.readings.first?.text == "first")
        scanner.found = nil
        scanner.handle(second, of: run)
        #expect(scanner.found?.readings.first?.text == "second")
    }

    @Test func aFrameKeepsAllItsCodesAndMarksThemTogether() async throws {
        let scanner = Scanner()
        guard case .sight(let first) = try await sight("one"),
              case .sight(let second) = try await sight("two") else { return }
        let frame = Camera.Event.sight(first + second)
        scanner.handle(frame, of: scanner.begin())
        #expect(scanner.found?.readings.map(\.text) == ["one", "two"])
        scanner.selected = 1
        scanner.stop()
        scanner.found = nil
        #expect(scanner.selected == nil)
        let run = scanner.begin()
        scanner.handle(.sight(second), of: run)
        #expect(scanner.found == nil)
        scanner.handle(frame, of: run)
        scanner.showAgain()
        #expect(scanner.found?.readings.count == 2)
    }

    @Test func codesAreNewsAgainOnceTheyWereOutOfSight() {
        var sightings = Sightings()
        var news: Bool
        let (a, b, start) = (Data([1]), Data([2]), ContinuousClock.now)
        let short = Sightings.outOfSight / 2
        news = sightings.see(a, at: start)
        #expect(news)
        // Two of them take turns, and neither is news again.
        news = sightings.see(b, at: start + short)
        #expect(news)
        news = sightings.see(a, at: start + short)
        #expect(!news)
        news = sightings.see(b, at: start + short * 2)
        #expect(!news)
        news = sightings.see(a, at: start + short + Sightings.outOfSight + .milliseconds(1))
        #expect(news)
        // However long the camera is stopped, it gets some seconds then.
        let later = start + .seconds(1)
        sightings.pause(at: later)
        sightings.resume(at: later + .seconds(100))
        news = sightings.see(a, at: later + .seconds(102))
        #expect(!news)
        sightings.pause(at: later + .seconds(102))
        sightings.resume(at: later + .seconds(200))
        news = sightings.see(a, at: later + .seconds(200) + Sightings.pause + .milliseconds(1))
        #expect(news)
        sightings.forget()
        news = sightings.see(a, at: later + .seconds(204))
        #expect(news)
    }

    @Test func framesOfAStoppedCameraDoNotCount() async throws {
        let scanner = Scanner()
        let code = try await sight("late")
        let run = scanner.begin()
        scanner.stop()
        scanner.handle(code, of: run)
        #expect(scanner.found == nil && scanner.sights.isEmpty)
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
