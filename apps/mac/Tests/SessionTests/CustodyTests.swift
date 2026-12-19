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
