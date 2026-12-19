import Foundation
import XCTest
@testable import FormolaProcess
#if os(macOS)
import Darwin
#else
import Glibc
#endif

private final class Slot: AnchorStore {
    var anchor: Anchor?
    var error: CustodyFailure?
    var writes = 0
    var race = false
    var afterRead: (() -> Void)?

    func read() throws -> Anchor? {
        if let error { throw error }
        defer { afterRead?() }
        return anchor
    }

    private func check(_ expected: UUID?) throws {
        if let error { throw error }
        if race { anchor = Anchor(revision: UUID(), bytes: Data([4])) }
        guard expected == anchor?.revision else { throw CustodyFailure.continuity }
    }

    func replace(expected: UUID?, next: Anchor) throws {
        try check(expected)
        anchor = next
        writes += 1
    }

    func revoke(expected: UUID) throws {
        try check(expected)
        anchor = nil
        error = .revoked
    }
}

final class CustodyTests: XCTestCase {
    private let read: [UInt8] = [1, 1, 0, 0]
    private let write: [UInt8] = [1, 2, 0, 1, 9]
    private let missing: [UInt8] = [1, 1, 0, 0]
    private let present: [UInt8] = [1, 0, 0, 1, 9]
    private let ack: [UInt8] = [1, 0, 0, 0]

    private func exchange(_ store: Slot, _ requests: [UInt8],
                          throws expected: CustodyFailure? = nil) throws -> [UInt8] {
        var client: FileHandle?
        do {
            try CustodyChannel.run(store: store) { endpoint in
                let n = endpoint.fileDescriptor
                XCTAssertNotEqual(fcntl(n, F_GETFD) & FD_CLOEXEC, 0)
                let peer = FileHandle(fileDescriptor: dup(n), closeOnDealloc: true)
                client = peer
                try peer.write(contentsOf: Data(requests))
                XCTAssertEqual(shutdown(peer.fileDescriptor, Int32(SHUT_WR)), 0)
            }
            XCTAssertNil(expected)
        } catch let error as CustodyFailure {
            XCTAssertEqual(error, expected)
        }
        let peer = try XCTUnwrap(client)
        defer { try? peer.close() }
        return Array(try peer.readToEnd() ?? Data())
    }

    func testRotationRestartAndRetirement() throws {
        let store = Slot()
        let first = try exchange(store, read + write + read)
        XCTAssertEqual(first, missing + ack + present)
        let initial = try XCTUnwrap(store.anchor?.revision)
        let next = try exchange(store, read + write + read)
        XCTAssertEqual(next, present + ack + present)
        XCTAssertNotEqual(store.anchor?.revision, initial)
        XCTAssertThrowsError(try store.revoke(expected: initial))
        try CustodyChannel.retire(store: store)
        XCTAssertNil(store.anchor)
        XCTAssertEqual(try exchange(store, read, throws: .revoked), [1, 3, 0, 0])
        XCTAssertEqual(store.writes, 2)
    }

    func testLockedUnavailableAndStaleRefuseOverwrite() throws {
        for reason in [CustodyFailure.locked, .revoked, .unavailable] {
            let store = Slot()
            store.error = reason
            XCTAssertEqual(try exchange(store, read, throws: reason), [1, reason.rawValue, 0, 0])
            store.error = nil
            store.afterRead = { [weak store] in store?.error = reason }
            XCTAssertEqual(try exchange(store, read + write, throws: reason),
                           missing + [1, reason.rawValue, 0, 0])
            XCTAssertEqual(store.writes, 0)
        }
        let store = Slot()
        store.race = true
        XCTAssertEqual(try exchange(store, read + write, throws: .continuity), missing + [1, 4, 0, 0])
        XCTAssertEqual(store.anchor?.bytes, Data([4]))
        XCTAssertThrowsError(try CustodyChannel.retire(store: store))
        store.afterRead = { [weak store] in store?.anchor = nil }
        XCTAssertEqual(try exchange(store, read + read, throws: .continuity), [1, 0, 0, 1, 4, 1, 4, 0, 0])
        XCTAssertEqual(store.writes, 0)
    }

    func testRejectMalformedFramesAndWriteBeforeRead() throws {
        let store = Slot()
        for request: [UInt8] in [[1, 1, 0, 1], [1, 3, 0, 0], [1, 2, 0, 0], [1, 2, 4, 1]] {
            XCTAssertEqual(try exchange(store, request, throws: .unavailable), [1, 5, 0, 0])
        }
        XCTAssertEqual(try exchange(store, [1, 2, 0, 1], throws: .continuity), [1, 4, 0, 0])
        XCTAssertEqual(try exchange(store, read + [1, 2, 0, 2, 9], throws: .unavailable), missing)
        XCTAssertEqual(store.writes, 0)
    }
}

private struct FixtureIdentity: CustodyIdentity {
    let executable: URL
    let fileOK: Bool
    let processOK: Bool

    func verifiedFile() throws -> URL {
        guard fileOK else { throw CustodyFailure.revoked }
        return executable
    }

    func verifyRunning(_ pid: Int32) throws {
        guard pid > 0, processOK else { throw CustodyFailure.revoked }
    }
}

extension CustodyTests {
    private func privateDirectory() throws -> URL {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: home, withIntermediateDirectories: false,
                                               attributes: [.posixPermissions: 0o700])
        return home
    }

    func testPrivateHomeAndSessionBinding() throws {
        let home = try privateDirectory()
        let other = try privateDirectory()
        let files = FileManager.default
        defer {
            try? files.removeItem(at: home)
            try? files.removeItem(at: other)
        }
        let ids = (0..<4).map { _ in UUID().uuidString.lowercased() }
        func binding(_ url: URL, _ keys: [String]) throws -> CustodyBinding {
            try CustodyBinding(home: url, workspace: keys[0], incarnation: keys[1],
                               person: keys[2], device: keys[3])
        }
        let first = try binding(home, ids)
        XCTAssertEqual(first, try binding(home, ids))
        XCTAssertNotEqual(first, try binding(other, ids))
        for n in ids.indices {
            var changed = ids
            changed[n] = UUID().uuidString.lowercased()
            XCTAssertNotEqual(first, try binding(home, changed))
            changed[n] = "../invalid"
            XCTAssertThrowsError(try binding(home, changed))
        }
        let link = home.appendingPathComponent("copy")
        try files.createSymbolicLink(at: link, withDestinationURL: other)
        XCTAssertThrowsError(try binding(link, ids))
        try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: home.path)
        XCTAssertThrowsError(try binding(home, ids))
    }

    func testIndexNeverReassignsOrRepairs() throws {
        let row = Slot()
        let index = CustodyIndex(entry: row)
        XCTAssertThrowsError(try index.existing())
        XCTAssertEqual(row.writes, 0)
        let slot = try index.reserve()
        XCTAssertEqual(try CustodyIndex(entry: row).existing(), slot)
        XCTAssertThrowsError(try index.reserve())
        row.error = .locked
        XCTAssertThrowsError(try index.existing())
        row.error = nil
        row.anchor?.bytes = Data("00000000-0000-0000-0000-000000000000".utf8)
        XCTAssertThrowsError(try index.existing())
        XCTAssertEqual(row.writes, 1)
        let raced = Slot()
        raced.race = true
        XCTAssertThrowsError(try CustodyIndex(entry: raced).reserve())
        XCTAssertEqual(raced.writes, 0)
    }

    func testWorkerRequiresStaticAndRunningIdentityBeforeRelease() throws {
        let home = try privateDirectory()
        defer { try? FileManager.default.removeItem(at: home) }
        let executable = home.appendingPathComponent("fixture")
        let script = #"""
        #!/bin/sh
        test "$#" -eq 0 || exit 7
        test -z "$HOME" || exit 8
        printf '\001\001\000\000' >&0
        set -- $(/usr/bin/od -An -tu1 -N5 <&0)
        test "$*" = "1 0 0 1 9"
        """#
        try Data(script.utf8).write(to: executable)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: executable.path)
        let row = Slot()
        var reads = 0
        row.afterRead = { reads += 1 }
        row.anchor = Anchor(revision: UUID(), bytes: Data([9]))
        for (file, process) in [(false, true), (true, false)] {
            let denied = FixtureIdentity(executable: executable, fileOK: file, processOK: process)
            XCTAssertThrowsError(try CustodyWorker.run(identity: denied, store: row)) {
                XCTAssertEqual($0 as? CustodyFailure, .revoked)
            }
            XCTAssertEqual(reads, 0)
        }
        let valid = FixtureIdentity(executable: executable, fileOK: true, processOK: true)
        try CustodyWorker.run(identity: valid, store: row)
        XCTAssertEqual(reads, 1)
        row.anchor = nil
        XCTAssertThrowsError(try CustodyWorker.run(identity: valid, store: row)) {
            XCTAssertEqual($0 as? CustodyFailure, .continuity)
        }
        XCTAssertEqual(row.writes, 0)
    }
}
