#if os(macOS)
import Foundation
import Security
import XCTest
@testable import FormolaProcess
@testable import SyncFixtures

/// How a preview build keeps its keys, against this login's real keychain. Every test
/// uses an item of its own and takes it away again.
final class DevelopmentCustodyTests: XCTestCase {
    private var service = ""

    override func setUp() { service = "la.formo.formola.test." + UUID().uuidString }

    override func tearDown() {
        SecItemDelete([kSecClass: kSecClassGenericPassword, kSecAttrService: service] as CFDictionary)
    }

    private func refused(_ expected: CustodyFailure, _ body: () throws -> Void, line: UInt = #line) {
        XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual($0 as? CustodyFailure, expected, line: line) }
    }

    func testEntriesStayApartAndNeverGoBack() throws {
        let vault = DevelopmentVault(service: service)
        let slot = UUID(), other = UUID()
        let entry = try vault.anchor(slot)
        XCTAssertNil(try entry.read())
        let first = Anchor(revision: UUID(), bytes: Data([1])), second = Anchor(revision: UUID(), bytes: Data([2]))
        try entry.replace(expected: nil, next: first)
        refused(.continuity) { try entry.replace(expected: nil, next: second) }
        try entry.replace(expected: first.revision, next: second)
        refused(.continuity) { try entry.replace(expected: first.revision, next: first) }

        // Another copy of the build reads the same item, and changes a different entry.
        let copy = DevelopmentVault(service: service)
        XCTAssertEqual(try copy.anchor(slot).read()?.bytes, second.bytes)
        XCTAssertNil(try copy.anchor(other).read())
        try copy.anchor(other).replace(expected: nil, next: first)
        let third = Anchor(revision: UUID(), bytes: Data([3]))
        try entry.replace(expected: second.revision, next: third)
        XCTAssertEqual(try DevelopmentVault(service: service).anchor(other).read()?.bytes, first.bytes)

        // A retired entry keeps its place. Nothing opens or refills it.
        try entry.revoke(expected: third.revision)
        for vault in [vault, DevelopmentVault(service: service)] {
            refused(.revoked) { _ = try vault.anchor(slot).read() }
            refused(.revoked) { try vault.anchor(slot).replace(expected: nil, next: first) }
        }
        XCTAssertEqual(try vault.anchor(other).read()?.bytes, first.bytes)
    }

    func testOnlyTheCheckedWorkerRuns() throws {
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        let folder = try privateFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let worker = folder.appendingPathComponent("formola-sync")
        try FileManager.default.copyItem(atPath: tools.worker, toPath: worker.path)
        let mac = try Mac(helper: tools.helper, worker: tools.worker)
        let invitation = String(repeating: "A", count: 52)
        let checked = SyncWorker(development: mac.installation, worker: worker, digest: try digest(worker), service: service)
        XCTAssertNil(try checked.read(invitation: invitation, with: mac.person).origin)

        // One more byte, or a link in its place, is another program.
        let handle = try FileHandle(forWritingTo: worker)
        try handle.seekToEnd()
        try handle.write(contentsOf: Data([10]))
        try handle.close()
        XCTAssertThrowsError(try checked.read(invitation: invitation, with: mac.person)) {
            XCTAssertEqual(($0 as? SyncFailure)?.reason, .unavailable)
        }
        let link = folder.appendingPathComponent("link")
        try FileManager.default.createSymbolicLink(at: link, withDestinationURL: URL(fileURLWithPath: tools.worker))
        XCTAssertThrowsError(try SyncWorker(development: mac.installation, worker: link, digest: nil, service: service)
            .read(invitation: invitation, with: mac.person))
    }

    /// A whole set-up as a preview build does it: its real check of the worker, the keychain
    /// of this login, and an independent server.
    func testAPreviewBuildSyncs() throws {
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        let mac = try Mac(helper: tools.helper, worker: tools.worker)
        let relay = try Relay(path: tools.relay, in: mac.drawer)
        defer { relay.stop() }
        let worker = URL(fileURLWithPath: tools.worker)
        func preview() throws -> SyncWorker {
            SyncWorker(development: mac.installation, worker: worker, digest: try digest(worker), service: service)
        }
        let workspace = try mac.installation.create(name: "Core").workspace
        _ = try mac.issue(workspace, "Kept by this login")
        let place = try mac.identity(workspace)
        let key = mac.drawer.appendingPathComponent("Core.key")
        mac.person.onSave = { (try? $0.save(to: key)) != nil }
        let first = try preview()
        XCTAssertFalse(try first.isEnrolled(place))
        let prepared = try first.perform(.enroll(label: "Desk"), in: place, server: relay.server, with: mac.person)
        mac.person.onTicket = { try? relay.code("ticket", prepared.handle) }
        _ = try first.perform(.activate, in: place, with: mac.person)

        // The app quit, and the same build opens again.
        let again = try preview()
        XCTAssertTrue(try again.isEnrolled(place))
        _ = try mac.issue(workspace, "And one more")
        let status = try again.perform(.sync(once: false), in: place, with: mac.person)
        XCTAssertEqual(status.pending, 0)
        XCTAssertEqual(status.progress?.state, .current)
    }

    private func digest(_ file: URL) throws -> String { DevelopmentHelper.digest(of: try Data(contentsOf: file)) }
}
#endif
