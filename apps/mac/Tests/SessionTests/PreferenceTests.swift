import Foundation
import XCTest
import FormolaProcess

final class PreferenceTests: XCTestCase {
    private func temporary() throws -> URL {
        let directory = FileManager.default.temporaryDirectory.resolvingSymlinksInPath()
            .appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false,
                                                 attributes: [.posixPermissions: 0o700])
        addTeardownBlock { try FileManager.default.removeItem(at: directory) }
        return directory
    }

    func testPhysicalProfileAndFoundationSpellingShareOneRecord() throws {
        let dir = try temporary()
        let resolved = try XCTUnwrap(realpath(dir.path, nil))
        defer { free(resolved) }
        let physical = URL(fileURLWithPath: String(cString: resolved), isDirectory: true)
        let prefs = DevicePreferences.appearance(in: physical)
        var settings = Appearance()
        settings.density = .compact
        let saved = try prefs.save(settings, replacing: prefs.load())
        let original = try DevicePreferences.appearance(in: dir).load()
        XCTAssertEqual(saved.generation, original.generation)
        XCTAssertEqual(original.values, settings)

        let alias = physical.appendingPathComponent("alias")
        try FileManager.default.createSymbolicLink(at: alias, withDestinationURL: physical)
        XCTAssertThrowsError(try DevicePreferences.appearance(in: alias).load())
        let child = physical.appendingPathComponent("child", isDirectory: true)
        try FileManager.default.createDirectory(at: child, withIntermediateDirectories: false,
                                                attributes: [.posixPermissions: 0o700])
        XCTAssertThrowsError(try DevicePreferences.appearance(in: alias.appendingPathComponent("child")).load())
        XCTAssertEqual(try prefs.load().generation, saved.generation)
    }

    func testSparseLocalValuesAndStaleWriters() throws {
        let dir = try temporary()
        let writer = DevicePreferences.appearance(in: dir)
        let reader = DevicePreferences.appearance(in: dir)
        let other = DevicePreferences.appearance(in: try temporary())
        let previous = try reader.load()
        XCTAssertEqual(previous.values, Appearance())
        XCTAssertNil(previous.generation)
        var values = previous.values
        values.density = .compact
        let compact = try writer.save(values, replacing: previous)
        let url = dir.appendingPathComponent("appearance.json")
        let json = try JSONDecoder().decode(Value.self, from: Data(contentsOf: url))
        XCTAssertEqual(json["values"], .object(["v": .integer(1), "density": .string("compact")]))
        XCTAssertEqual(try reader.load().values, values)
        XCTAssertEqual(try other.load().values, Appearance())
        XCTAssertThrowsError(try other.save(values, replacing: previous))
        XCTAssertThrowsError(try reader.save(values, replacing: previous))
        let same = try reader.save(values, replacing: reader.load())
        XCTAssertNotEqual(same.generation, compact.generation)
        XCTAssertThrowsError(try writer.reset(replacing: compact))
        let reset = try reader.reset(replacing: same)
        XCTAssertEqual(reset.values, Appearance())
        XCTAssertEqual(try writer.load().generation, reset.generation)
        XCTAssertNotEqual(reset.generation, same.generation)
    }

    func testMalformedAndFutureFallbackPreserveBytes() throws {
        let dir = try temporary()
        let prefs = DevicePreferences.appearance(in: dir)
        _ = try prefs.save(Appearance(), replacing: prefs.load())
        let file = dir.appendingPathComponent("appearance.json")
        func substitute(_ fields: String) throws -> Data {
            let bytes = Data(#"{"generation":"10000000-0000-4000-8000-000000000000","values":{\#(fields)}}"#.utf8)
            try bytes.write(to: file)
            return bytes
        }
        for fields in [
            #""v":1,"face":"unknown""#, #""v":1,"extra":true"#, #""v":1,"density":null"#,
            #""v":1,"motion":"reduce","moti\u006fn":"system""#, #""v":1,"v":1"#,
            #""v":true"#, #""v":1.0"#, #""v":1,"#, #""v":1,"workspace":"unrelated""#
        ] {
            let bytes = try substitute(fields)
            let stored = try prefs.load()
            XCTAssertEqual(stored.values, Appearance())
            XCTAssertEqual(stored.state, .malformed, fields)
            XCTAssertThrowsError(try prefs.save(Appearance(), replacing: stored))
            XCTAssertEqual(try Data(contentsOf: file), bytes)
            XCTAssertEqual(try prefs.reset(replacing: stored).state, .current)
        }
        let corrupt = try substitute(#""v":1,"unknown":true"#)
        let stale = try prefs.load()
        let future = try substitute(#""v":2,"motion":"future""#)
        XCTAssertNotEqual(corrupt, future)
        XCTAssertThrowsError(try prefs.reset(replacing: stale))
        let stored = try prefs.load()
        XCTAssertEqual(stored.state, .incompatible)
        XCTAssertThrowsError(try prefs.reset(replacing: stored))
        XCTAssertThrowsError(try prefs.save(Appearance(), replacing: stored))
        XCTAssertEqual(try Data(contentsOf: file), future)
    }

    func testIsolationAndUnsafePaths() throws {
        let dir = try temporary()
        let general = DevicePreferences.general(in: dir)
        let terminal = DevicePreferences.terminal(in: dir)
        var options = GeneralPreferences()
        options.openIssuesAs = .windows
        options.github = false
        _ = try general.save(options, replacing: general.load())
        var marks = TerminalPreferences()
        marks.marks = .plain
        let saved = try terminal.save(marks, replacing: terminal.load())
        XCTAssertEqual(try terminal.load().values, marks)
        _ = try terminal.reset(replacing: saved)
        XCTAssertEqual(try general.load().values, options)
        let store = DevicePreferences.appearance(in: dir)
        let before = try store.load()
        let url = dir.appendingPathComponent("appearance.json")
        try FileManager.default.createSymbolicLink(at: url, withDestinationURL: dir.appendingPathComponent("general.json"))
        XCTAssertThrowsError(try store.save(Appearance(), replacing: before))
        XCTAssertThrowsError(try store.load())
        XCTAssertEqual(try general.load().values, options)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: dir.path)
        XCTAssertThrowsError(try general.load())
    }
}
