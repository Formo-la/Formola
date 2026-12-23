import Foundation
import XCTest
@testable import FormolaProcess
@testable import SyncFixtures
#if os(macOS)
import Darwin
#else
import Glibc
#endif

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

extension CustodyTests {
    func testPrivateHomeAndSessionBinding() throws {
        let home = try privateFolder()
        let other = try privateFolder()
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
        let home = try privateFolder()
        defer { try? FileManager.default.removeItem(at: home) }
        let executable = home.appendingPathComponent("fixture")
        let script = #"""
        #!/bin/sh
        test "$#" -eq 0 || exit 7
        test -z "$HOME" || exit 8
        take() { set -- $(/usr/bin/od -An -tu1 -N5 <&0); echo "$*"; }
        test "$(take)" = "2 0 0 1 7" || exit 9
        printf '\001\001\000\000' >&0
        test "$(take)" = "1 0 0 1 9" || exit 10
        printf '\002\001\000\001\011' >&0
        """#
        try Data(script.utf8).write(to: executable)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: executable.path)
        let row = Slot()
        var reads = 0
        row.afterRead = { reads += 1 }
        row.anchor = Anchor(revision: UUID(), bytes: Data([9]))
        func control() -> WorkerControl {
            WorkerControl(request: Data([7]), limit: 20) { _, _ in
                XCTFail("nothing was asked")
                return Data()
            }
        }
        for (file, process) in [(false, true), (true, false)] {
            let denied = FixtureIdentity(executable: executable, fileOK: file, processOK: process)
            let run = control()
            XCTAssertThrowsError(try CustodyWorker.invoke(identity: denied, store: row, control: run)) {
                XCTAssertEqual($0 as? CustodyFailure, .revoked)
            }
            XCTAssertFalse(run.dispatched)
            XCTAssertEqual(reads, 0)
        }
        let valid = FixtureIdentity(executable: executable, fileOK: true, processOK: true)
        let run = control()
        try CustodyWorker.invoke(identity: valid, store: row, control: run)
        XCTAssertEqual(run.response, Data([9]))
        XCTAssertEqual(reads, 1)
        XCTAssertEqual(row.writes, 0)
        // A worker that ends badly did not do what it said.
        row.anchor = Anchor(revision: UUID(), bytes: Data([8]))
        XCTAssertThrowsError(try CustodyWorker.invoke(identity: valid, store: row, control: control()))
    }
}

extension CustodyTests {
    /// The account record is separate from every workspace slot, and only a run that
    /// was given one can reach it.
    func testAccountRecordIsSeparateAndForgettable() throws {
        let slot = Slot()
        let account = Slot()
        func talk(_ frames: [UInt8], account: Slot?) throws -> [UInt8] {
            let control = WorkerControl(request: Data([7]), account: account) { _, _ in
                XCTFail("nothing was asked")
                return Data()
            }
            var peer: FileHandle?
            // The peer answers last, as a worker does, and then hangs up.
            try CustodyChannel.run(store: slot, control: control) { endpoint in
                let mine = FileHandle(fileDescriptor: dup(endpoint.fileDescriptor), closeOnDealloc: true)
                peer = mine
                try mine.write(contentsOf: Data(frames + [2, 1, 0, 1, 9]))
                XCTAssertEqual(shutdown(mine.fileDescriptor, Int32(SHUT_WR)), 0)
            }
            XCTAssertEqual(control.response, Data([9]))
            return Array(try XCTUnwrap(peer).readToEnd() ?? Data())
        }
        let request: [UInt8] = [2, 0, 0, 1, 7]
        let ask: [UInt8] = [3, 1, 0, 0], keep: [UInt8] = [3, 2, 0, 2, 5, 6], clear: [UInt8] = [3, 3, 0, 0]
        XCTAssertEqual(try talk(ask + keep + ask, account: account),
                       request + [3, 1, 0, 0] + [3, 0, 0, 0] + [3, 0, 0, 2, 5, 6])
        // Signing out leaves the record in place, holding nothing.
        XCTAssertEqual(try talk(clear + ask + clear, account: account),
                       request + [3, 0, 0, 0] + [3, 1, 0, 0] + [3, 0, 0, 0])
        XCTAssertEqual(account.anchor?.bytes, Data([0]))
        XCTAssertEqual(try talk(keep + ask, account: account), request + [3, 0, 0, 0] + [3, 0, 0, 2, 5, 6])
        // A locked record is an answer here. The run goes on without an account.
        account.error = .locked
        XCTAssertEqual(try talk(ask, account: account), request + [3, 2, 0, 0])
        XCTAssertThrowsError(try talk(ask, account: nil))
        XCTAssertEqual(slot.writes, 0)
    }

    func testVocabularyOfThePrivateWorker() throws {
        let decoder = JSONDecoder()
        func decode<T: Decodable>(_ type: T.Type, _ json: String) throws -> T {
            try decoder.decode(type, from: Data(json.utf8))
        }
        func text(_ action: SyncAction, again: Bool = false) throws -> String {
            let encoder = JSONEncoder()
            encoder.outputFormatting = .sortedKeys
            return String(decoding: try encoder.encode(action.body(again: again)), as: UTF8.self)
        }
        XCTAssertEqual(try text(.rotateKit), #""rotateKit""#)
        XCTAssertEqual(try text(.enroll(label: "Desk"), again: true),
                       #"{"enroll":{"again":true,"label":"Desk","team":false}}"#)
        XCTAssertEqual(try text(.invite(person: nil, name: "Ada")),
                       #"{"invite":{"name":"Ada","person":null,"recipient":null}}"#)
        XCTAssertEqual(try text(.confirmRecipients(generation: 3, head: 9)),
                       #"{"confirmRecipients":{"generation":3,"head":9}}"#)

        XCTAssertEqual(try decode(SyncStep.self, #"{"step":"invited","invitation":"a","code":"b","seconds":9}"#),
                       .invited(invitation: "a", code: "b", seconds: 9))
        XCTAssertEqual(try decode(SyncStep.self, #"{"step":"something later"}"#), .working)
        XCTAssertThrowsError(try decode(SyncStep.self, #"{"step":"code","url":"a"}"#))

        // A question this build can't show in full is never answered with yes.
        XCTAssertThrowsError(try decode(SyncReview.self, #"{"review":"something later"}"#))
        XCTAssertThrowsError(try decode(SyncReview.self, #"{"review":"words","words":["a"]}"#))
        let recipients = try decode(SyncReview.self, #"""
        {"review":"recipients","handle":"test","generation":3,"previous":2,"seconds":41,"localHead":112,
         "unsent":66,"acknowledged":32,"members":[{"device":"one","person":"test","label":"Desk","owner":true},
         {"device":"two","person":"guest","label":null,"owner":false}]}
        """#)
        guard case .recipients(let view) = recipients else { return XCTFail("expected recipients") }
        XCTAssertEqual([view.unsent, view.acknowledged, view.localHead], [66, 32, 112])
        XCTAssertEqual(view.members.map(\.label), ["Desk", nil])

        XCTAssertEqual(try decode(SyncFailure.self, #"{"error":"throttled","seconds":30}"#),
                       SyncFailure(.throttled, seconds: 30))
        XCTAssertEqual(try decode(SyncFailure.self, #"{"error":"domain","code":"absent"}"#), SyncFailure(.domain))
        XCTAssertEqual(try decode(SyncFailure.self, #"{"error":"something later"}"#), SyncFailure(.incompatible))
    }

    func testRecoveryKeyIsANewPrivateFileElsewhere() throws {
        let files = FileManager.default
        let home = try privateFolder()
        let drawer = try privateFolder()
        defer {
            try? files.removeItem(at: home)
            try? files.removeItem(at: drawer)
        }
        let installation = Installation(executable: home.appendingPathComponent("never-used"), home: home)
        let key = Data([7, 8, 9])
        func place(_ url: URL) throws -> KitCopy { try KitCopy(installation: installation, selectedFile: url) }
        func refused(_ reason: SyncFailure.Reason, _ body: () throws -> Void) {
            XCTAssertThrowsError(try body()) { XCTAssertEqual($0 as? SyncFailure, SyncFailure(reason)) }
        }
        // Not beside the data it has to survive.
        refused(.kitPlace) { _ = try place(home.appendingPathComponent("inside")) }
        let inner = home.appendingPathComponent("folder")
        try files.createDirectory(at: inner, withIntermediateDirectories: false)
        refused(.kitPlace) { _ = try place(inner.appendingPathComponent("inside")) }

        let path = drawer.appendingPathComponent("offline")
        let copy = try place(path)
        refused(.kit) { _ = try copy.save(Data(count: 8193)) }
        refused(.kit) { _ = try copy.save(Data()) }
        XCTAssertEqual(try copy.save(key), key)
        XCTAssertEqual(try files.attributesOfItem(atPath: path.path)[.posixPermissions] as? Int, 0o600)
        refused(.kitExists) { _ = try copy.save(Data([6])) }
        XCTAssertEqual(try copy.read(), key)
        XCTAssertFalse(copy.portable)

        // A link could point anywhere, for saving and for reading.
        let alias = drawer.appendingPathComponent("alias")
        try files.createSymbolicLink(at: alias, withDestinationURL: path)
        let link = try place(alias)
        refused(.kit) { _ = try link.read() }
        refused(.kitExists) { _ = try link.save(key) }
        refused(.kit) { _ = try place(inner.deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent(UUID().uuidString)).read() }

        // Others may look at the folder, as they may at Documents. They may not change it.
        try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: drawer.path)
        XCTAssertEqual(try place(drawer.appendingPathComponent("second")).save(key), key)
        for mode in [0o775, 0o757] {
            try files.setAttributes([.posixPermissions: mode], ofItemAtPath: drawer.path)
            refused(.kitPlace) { _ = try place(drawer.appendingPathComponent("shared")).save(key) }
        }
        XCTAssertFalse(files.fileExists(atPath: drawer.appendingPathComponent("shared").path))
        // A key that came back from somewhere else keeps its own permissions.
        try files.setAttributes([.posixPermissions: 0o644], ofItemAtPath: path.path)
        XCTAssertEqual(try copy.read(), key)
        try Data(count: 8193).write(to: drawer.appendingPathComponent("large"))
        refused(.kit) { _ = try place(drawer.appendingPathComponent("large")).read() }

        // What the worker gets back is what the file holds, once.
        try files.setAttributes([.posixPermissions: 0o700], ofItemAtPath: drawer.path)
        let kit = NewKit(key, installation: installation)
        refused(.kitExists) { _ = try kit.save(to: path) }
        XCTAssertFalse(try kit.save(to: drawer.appendingPathComponent("third")))
        XCTAssertEqual(kit.readBack(), key)
        XCTAssertTrue(kit.readBack().isEmpty)
        XCTAssertTrue(NewKit(key, installation: installation).readBack().isEmpty)
    }
}
