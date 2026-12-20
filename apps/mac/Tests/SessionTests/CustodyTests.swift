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
    func testAdoptionReviewNamesRecipientsAndUnsentWork() throws {
        let body = try JSONSerialization.data(withJSONObject: [
            "handle": "test", "generation": 3, "previous": 2, "seconds": 41,
            "localHead": 112, "unsent": 66, "acknowledged": 32,
            "members": [["device": "one", "person": "test", "owner": true],
                        ["device": "two", "person": "guest", "owner": false]]
        ])
        var seen = 0
        let inspect: (AdoptionReview) -> Bool = { view in
            XCTAssertEqual(view.unsent, 66)
            XCTAssertEqual(view.acknowledged, 32)
            XCTAssertEqual(view.localHead, 112)
            XCTAssertEqual(view.members.map(\.device), ["one", "two"])
            seen += 1
            return seen == 2
        }
        let action = ReplicaAction.adopt(generation: 3, approve: inspect)
        XCTAssertThrowsError(try ReplicaAction.adopt(generation: 4, approve: inspect).exchange(3, body))
        XCTAssertThrowsError(try action.exchange(2, body))
        XCTAssertThrowsError(try action.exchange(3, Data()))
        XCTAssertEqual(try action.exchange(3, body), Data())
        XCTAssertEqual(try action.exchange(3, body), Data([1]))
        XCTAssertEqual(seen, 2)
    }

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
    var started: ((Int32) -> Void)? = nil

    func verifiedFile() throws -> URL {
        guard fileOK else { throw CustodyFailure.revoked }
        return executable
    }

    func verifyRunning(_ pid: Int32) throws {
        guard pid > 0, processOK else { throw CustodyFailure.revoked }
        started?(pid)
    }
}

extension CustodyTests {
    private func privateDirectory() throws -> URL {
        guard let resolved = realpath(FileManager.default.temporaryDirectory.path, nil)
        else { throw CustodyFailure.unavailable }
        defer { free(resolved) }
        let home = URL(fileURLWithPath: String(cString: resolved), isDirectory: true)
            .appendingPathComponent(UUID().uuidString)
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

private final class LocalRelay {
    let process = Process()
    let port: UInt16
    let executable: URL
    let db: URL

    private static func loopback(_ port: UInt16, reserve: Bool) throws -> UInt16 {
        #if os(macOS)
        let kind = SOCK_STREAM
        #else
        let kind = Int32(SOCK_STREAM.rawValue)
        #endif
        let fd = socket(AF_INET, kind, 0)
        guard fd >= 0 else { throw CustodyFailure.unavailable }
        defer { _ = close(fd) }
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let ok = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                if reserve { return bind(fd, $0, size) == 0 && getsockname(fd, $0, &size) == 0 }
                return connect(fd, $0, size) == 0
            }
        }
        guard ok else { throw CustodyFailure.unavailable }
        return UInt16(bigEndian: address.sin_port)
    }

    init(path: String, home: URL) throws {
        executable = URL(fileURLWithPath: path)
        db = home.appendingPathComponent("synthetic-relay.db")
        port = try Self.loopback(0, reserve: true)
        process.executableURL = executable
        process.arguments = ["serve", db.path, "127.0.0.1:\(port)"]
        process.environment = [:]
        try process.run()
        for _ in 0..<300 {
            guard process.isRunning else { break }
            if (try? Self.loopback(port, reserve: false)) == port { return }
            Thread.sleep(forTimeInterval: 0.02)
        }
        stop()
        throw CustodyFailure.unavailable
    }

    func ticket(_ mode: String, _ handle: String) throws -> Data {
        let pipe = Pipe()
        let child = Process()
        child.executableURL = executable
        child.arguments = [mode, db.path, handle]
        child.standardOutput = pipe
        child.environment = [:]
        try child.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        child.waitUntilExit()
        guard child.terminationStatus == 0, data.count < 8192 else { throw CustodyFailure.unavailable }
        return Data(data.prefix { $0 != 10 && $0 != 13 })
    }

    func stop() {
        if process.isRunning { process.terminate() }
        process.waitUntilExit()
    }
}

extension CustodyTests {
    func testRealWorkerOwnsTheDeviceThroughRestartAndRecovery() throws {
        let env = ProcessInfo.processInfo.environment
        guard env["TEST_SYNC_WORKER"] != nil || env["TEST_SYNC_RELAY"] != nil else {
            throw XCTSkip("Set TEST_SYNC_WORKER and TEST_SYNC_RELAY for the private worker boundary.")
        }
        let helper = try XCTUnwrap(env["TEST_HELPER"])
        let executable = URL(fileURLWithPath: try XCTUnwrap(env["TEST_SYNC_WORKER"]))
        let home = try privateDirectory()
        defer { try? FileManager.default.removeItem(at: home) }
        let installation = Installation(executable: URL(fileURLWithPath: helper), home: home)
        let registration = try installation.create(name: "Private synthetic")
        let session = try installation.connect(workspace: registration.workspace)
        defer { session.close() }
        let portSource = try LocalRelay(path: XCTUnwrap(env["TEST_SYNC_RELAY"]), home: home)
        defer { portSource.stop() }
        let port = portSource.port
        let binding = try ReplicaWorker.binding(session)
        let index = Slot()
        let store = Slot()
        var pid: Int32 = -1
        let identity = FixtureIdentity(executable: executable, fileOK: true, processOK: true, started: { pid = $0 })
        let worker = ReplicaWorker(identity: identity, index: {
            XCTAssertEqual($0, binding)
            return CustodyIndex(entry: index)
        }, anchor: { _ in store })
        @discardableResult func act(_ action: ReplicaAction) throws -> ReplicaStatus {
            try worker.perform(session, port: port, action: action)
        }
        let components = String(decoding: binding.material, as: UTF8.self).split(separator: "/").dropLast()
        let stale = components.joined(separator: "/") + "/" + UUID().uuidString.lowercased()
        var reads = 0
        store.afterRead = { reads += 1 }
        let request = try JSONSerialization.data(withJSONObject: [
            "home": home.path, "binding": stale, "port": port, "action": ["method": "status"]
        ])
        let probe = WorkerControl(request: request) { _, _ in XCTFail("unexpected request"); return Data() }
        try CustodyWorker.invoke(identity: identity, store: store, control: probe)
        let failure = try JSONDecoder().decode(ReplicaFailure.self, from: XCTUnwrap(probe.response))
        XCTAssertEqual(failure.error, "continuity")
        let unapproved = try JSONSerialization.data(withJSONObject: [
            "home": home.path, "binding": String(decoding: binding.material, as: UTF8.self),
            "port": port, "action": ["method": "acceptPeer"]
        ])
        let denied = WorkerControl(request: unapproved) { _, _ in XCTFail("unapproved peer"); return Data() }
        XCTAssertThrowsError(try CustodyWorker.invoke(identity: identity, store: store, control: denied))
        XCTAssertEqual(reads, 0)
        store.afterRead = nil
        XCTAssertThrowsError(try act(.status))
        XCTAssertThrowsError(try act(.enroll { _ in Data() })) {
            XCTAssertEqual(($0 as? ReplicaFailure)?.error, "cancelled")
        }
        XCTAssertThrowsError(try act(.enroll { _ in Data([1]) })) {
            XCTAssertEqual(($0 as? ReplicaFailure)?.error, "review")
        }
        // Terminate the actual child while it is blocked on save. Losing
        // the result is uncertain. No initial anchor can have been approved.
        XCTAssertThrowsError(try act(.enroll { data in
            guard pid > 0 else { throw CustodyFailure.unavailable }
            XCTAssertEqual(kill(pid, SIGKILL), 0)
            return data
        })) {
            guard case ProcessFailure.unknown(operation: nil) = $0 else {
                return XCTFail("lost worker must preserve an uncertain result")
            }
        }
        XCTAssertEqual(index.writes + store.writes, 0)

        let vault = try privateDirectory()
        defer { try? FileManager.default.removeItem(at: vault) }
        func media(_ name: String) throws -> KitCopy {
            try KitCopy(installation: installation, selectedFile: vault.appendingPathComponent(name))
        }
        let initial = try media("initial")
        let replacement = try media("new")
        let current = try media("published")
        let first = try act(.enroll(save: initial.save { true }))
        XCTAssertFalse(try initial.read().isEmpty)
        XCTAssertTrue(first.owner && first.checkpointPending)
        XCTAssertEqual(first.publishedGeneration, 0)
        XCTAssertEqual(first.deviceLimit, 8)
        XCTAssertNil(first.tailFrames)
        XCTAssertEqual(index.writes, 1)
        XCTAssertEqual(store.writes, 1)
        XCTAssertThrowsError(try act(.enroll { _ in XCTFail("second enrollment"); return Data() }))
        let initialAnchor = store.anchor
        store.error = .locked
        XCTAssertThrowsError(try act(.status)) { XCTAssertEqual($0 as? CustodyFailure, .locked) }
        store.error = nil
        XCTAssertTrue(try act(.pause(true)).paused)
        let live = store.anchor
        store.anchor = initialAnchor
        XCTAssertThrowsError(try act(.status)) { XCTAssertEqual(($0 as? ReplicaFailure)?.error, "continuity") }
        store.anchor = nil
        XCTAssertThrowsError(try act(.status)) { XCTAssertEqual($0 as? CustodyFailure, .continuity) }
        store.anchor = live
        XCTAssertFalse(try act(.pause(false)).paused)
        let published = try act(.publish(activationTicket: {
            try portSource.ticket("ticket", first.handle)
        }, rotatedKit: nil))
        XCTAssertEqual(published.publishedGeneration, 1)
        XCTAssertFalse(published.checkpointPending)
        let checked = try act(.checkKit(read: initial.read))
        XCTAssertEqual(checked.verifiedKitFloor, 1)
        XCTAssertEqual(checked.tailFrames, 0)
        XCTAssertTrue(try act(.pause(true)).paused)
        let one = try act(.sync(once: true))
        XCTAssertTrue(one.paused)
        XCTAssertEqual(one.progress?.state, .current)
        XCTAssertTrue(try act(.status).paused)
        XCTAssertFalse(try act(.pause(false)).paused)
        XCTAssertEqual(try act(.sync(once: false)).progress?.state, .current)
        XCTAssertTrue(try act(.signOut).unlinked)
        XCTAssertFalse(try act(.relink).unlinked)

        XCTAssertThrowsError(try act(.prepare(removing: nil, rotate: { _ in Data() }))) {
            XCTAssertEqual(($0 as? ReplicaFailure)?.error, "cancelled")
        }
        XCTAssertFalse(try act(.status).checkpointPending)
        try act(.prepare(removing: nil, rotate: replacement.save { true }))
        XCTAssertTrue(try act(.status).checkpointPending)
        XCTAssertThrowsError(try act(.publish(activationTicket: nil, rotatedKit: initial.read)))
        XCTAssertEqual(try act(.publish(activationTicket: nil, rotatedKit: replacement.read)).publishedGeneration, 2)
        XCTAssertThrowsError(try act(.checkKit(read: initial.read)))
        XCTAssertEqual(try act(.checkKit(read: replacement.read)).publishedGeneration, 2)
        try act(.updateKit(read: replacement.read, save: current.save { true }))

        func recover(accept: Bool) throws -> Registration {
            try worker.recover(installation, port: port, generation: 2, kit: current.read,
                ticket: { try portSource.ticket("recovery", first.handle) }, approve: { view in
                    XCTAssertEqual(view.handle, first.handle)
                    XCTAssertEqual(view.name, registration.name)
                    XCTAssertFalse(view.includesTail)
                    XCTAssertFalse(view.gap)
                    return accept
                })
        }
        XCTAssertThrowsError(try recover(accept: false)) {
            XCTAssertEqual(($0 as? ReplicaFailure)?.error, "cancelled")
        }
        XCTAssertEqual(try installation.list().items.count, 1)
        let fresh = try recover(accept: true)
        XCTAssertNotEqual(fresh.workspace, registration.workspace)
        XCTAssertNotEqual(fresh.incarnation, registration.incarnation)
        XCTAssertEqual(try installation.list().items.count, 2)
        try installation.verifyStore(workspace: fresh.workspace)
        XCTAssertFalse(try FileManager.default.contentsOfDirectory(atPath: home.path)
            .contains(where: { $0.hasPrefix(".recovery-") }))
        XCTAssertTrue(try act(.retireGroup).retired)
        try worker.retireLocal(session)
        XCTAssertThrowsError(try act(.status)) { XCTAssertEqual($0 as? CustodyFailure, .revoked) }
        XCTAssertThrowsError(try act(.enroll { _ in Data() }))
        XCTAssertEqual(index.writes, 1)
        session.close()
        XCTAssertThrowsError(try act(.status))
    }
}

extension CustodyTests {
    func testKitMediumRequiresNewPrivateIndependentCopy() throws {
        let files = FileManager.default
        let home = try privateDirectory()
        let vault = try privateDirectory()
        defer {
            try? files.removeItem(at: home)
            try? files.removeItem(at: vault)
        }
        let installation = Installation(executable: home.appendingPathComponent("never-used"), home: home)
        XCTAssertThrowsError(try KitCopy(installation: installation, selectedFile: home.appendingPathComponent("inside")))
        let path = vault.appendingPathComponent("offline")
        let medium = try KitCopy(installation: installation, selectedFile: path)
        let synthetic = Data([7, 8, 9])
        XCTAssertThrowsError(try medium.save { true }(Data(count: 8193)))
        XCTAssertTrue(try medium.save { false }(synthetic).isEmpty)
        XCTAssertThrowsError(try medium.save { true }(Data([6])))
        XCTAssertTrue(try medium.read() == synthetic)
        let alias = vault.appendingPathComponent("alias")
        try files.createSymbolicLink(at: alias, withDestinationURL: path)
        let link = try KitCopy(installation: installation, selectedFile: alias)
        XCTAssertThrowsError(try link.read())
        XCTAssertThrowsError(try link.save { true }(synthetic))
        try files.setAttributes([.posixPermissions: 0o644], ofItemAtPath: path.path)
        XCTAssertThrowsError(try medium.read())
        try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: vault.path)
        XCTAssertThrowsError(try KitCopy(installation: installation, selectedFile:
            vault.appendingPathComponent("unsafe")).save { true }(synthetic))
    }
}
