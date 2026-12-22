import Foundation
import XCTest
@testable import FormolaProcess
@testable import SyncFixtures

/// Whole journeys through the real private worker and a real local server, with
/// protected storage in memory. Synthetic workspaces only.
final class SyncTests: XCTestCase {
    private var relay: Relay!
    private var folder: URL!

    override func setUpWithError() throws {
        guard let tools = Mac.tools else {
            throw XCTSkip("Set TEST_SYNC_WORKER and TEST_SYNC_RELAY for the private worker boundary.")
        }
        folder = try privateFolder()
        relay = try Relay(path: tools.relay, in: folder)
    }

    override func tearDown() {
        relay?.stop()
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }

    private func mac() throws -> Mac {
        let tools = try XCTUnwrap(Mac.tools)
        return try Mac(helper: tools.helper, worker: tools.worker)
    }

    private func refused(_ reason: SyncFailure.Reason, line: UInt = #line, _ body: () throws -> Void) {
        XCTAssertThrowsError(try body(), line: line) { XCTAssertEqual(($0 as? SyncFailure)?.reason, reason, line: line) }
    }

    func testSetUpAlwaysNeedsTheSavedKeyAndThisDevice() throws {
        let desk = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        let place = try desk.identity(ws)
        XCTAssertEqual(try desk.worker.check(server: relay.origin, with: desk.person), ServerCheck(origin: relay.origin, team: true))
        XCTAssertFalse(try desk.worker.isEnrolled(place))
        refused(.continuity) { try desk.act(.status, ws) }

        // Closing the sheet, or losing the worker before the key is saved, leaves nothing.
        refused(.cancelled) { try desk.act(.enroll(label: "Desk"), ws, server: relay.server) }
        desk.person.onSave = { _ in desk.crash(); return true }
        refused(.unknown) { try desk.act(.enroll(label: "Desk"), ws, server: relay.server) }
        // A yes without a saved file is not a saved key.
        desk.person.onSave = { _ in true }
        refused(.cancelled) { try desk.act(.enroll(label: "Desk"), ws, server: relay.server) }
        XCTAssertEqual(desk.vault.writes, 0)

        let key = desk.drawer.appendingPathComponent("first.key")
        desk.person.onSave = { (try? $0.save(to: key)) != nil }
        let prepared = try desk.act(.enroll(label: "Desk"), ws, server: relay.server)
        XCTAssertTrue(prepared.owner && prepared.checkpointPending)
        XCTAssertEqual(prepared.publishedGeneration, 0)
        XCTAssertEqual(prepared.deviceLimit, 8)
        XCTAssertEqual(prepared.members.map(\.label), ["Desk"])
        XCTAssertEqual(try desk.act(.sync(once: false), ws).progress?.state, .unfinished)
        XCTAssertTrue(try desk.worker.isEnrolled(place))
        XCTAssertEqual(desk.vault.writes, 2)

        // Every run proves the same device again.
        let binding = try CustodyBinding(home: desk.home, workspace: place.workspace, incarnation: place.incarnation,
                                         person: place.person, device: place.device)
        let slot = desk.vault.slot(anchor: try CustodyIndex(entry: desk.vault.index(binding)).existing())
        let first = slot.anchor
        slot.error = .locked
        refused(.locked) { try desk.act(.status, ws) }
        slot.error = nil
        XCTAssertTrue(try desk.act(.pause(true), ws).paused)
        let live = slot.anchor
        slot.anchor = first
        refused(.continuity) { try desk.act(.status, ws) }
        slot.anchor = nil
        refused(.continuity) { try desk.act(.status, ws) }
        slot.anchor = live
        let stranger = CustodyBindingFixture.other(place)
        XCTAssertThrowsError(try desk.worker.perform(.status, in: stranger, with: desk.person))
        XCTAssertFalse(try desk.act(.pause(false), ws).paused)

        // The operator admits the workspace once. Then it runs without anyone.
        refused(.cancelled) { try desk.act(.activate, ws) }
        desk.person.onTicket = { [relay] in try? relay?.code("ticket", prepared.handle) }
        let active = try desk.act(.activate, ws)
        XCTAssertEqual(active.publishedGeneration, 1)
        XCTAssertFalse(active.checkpointPending)
        XCTAssertEqual(try desk.act(.sync(once: false), ws).progress?.state, .current)
        // An enrolled workspace has one server. Naming another is refused, not followed.
        refused(.invalid) { try desk.act(.sync(once: false), ws, server: .own("http://127.0.0.1:1")) }
    }

    func testPauseSignOutRotationAndRecovery() throws {
        let desk = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        let kept = try desk.issue(ws, "Before")
        let first = try desk.share(ws, on: relay)
        let handle = try desk.act(.status, ws).handle

        desk.person.onKit = { $0 == nil ? first : nil }
        let checked = try desk.act(.checkKit, ws)
        XCTAssertEqual(checked.verifiedKitFloor, 1)
        XCTAssertTrue(try desk.act(.pause(true), ws).paused)
        _ = try desk.issue(ws, "While paused")
        XCTAssertEqual(try desk.act(.status, ws).pending, 1)
        let once = try desk.act(.sync(once: true), ws)
        XCTAssertTrue(once.paused)
        XCTAssertEqual(once.progress?.state, .current)
        XCTAssertEqual(once.pending, 0)
        refused(.paused) { try desk.act(.sync(once: false), ws) }
        XCTAssertFalse(try desk.act(.pause(false), ws).paused)
        XCTAssertTrue(try desk.act(.signOut, ws).unlinked)
        XCTAssertFalse(try desk.act(.relink, ws).unlinked)

        // A new key, and only then does the old one stop opening newer copies.
        desk.person.onSave = { _ in false }
        refused(.cancelled) { try desk.act(.rotateKit, ws) }
        XCTAssertFalse(try desk.act(.status, ws).checkpointPending)
        let second = desk.drawer.appendingPathComponent("second.key")
        desk.person.onSave = { (try? $0.save(to: second)) != nil }
        XCTAssertEqual(try desk.act(.rotateKit, ws).publishedGeneration, 2)
        XCTAssertThrowsError(try desk.act(.checkKit, ws))
        // A wrong file is asked about again. It isn't the end of the run.
        let empty = desk.drawer.appendingPathComponent("empty")
        try Data().write(to: empty)
        desk.person.onKit = { $0 == nil ? empty : second }
        // The new key was saved before the copy it opens existed. An updated file knows.
        XCTAssertEqual(try desk.act(.checkKit, ws).verifiedKitFloor, 1)
        let third = desk.drawer.appendingPathComponent("third.key")
        desk.person.onSave = { (try? $0.save(to: third)) != nil }
        try desk.act(.updateKit, ws)
        desk.person.onKit = { $0 == nil ? third : nil }
        XCTAssertEqual(try desk.act(.checkKit, ws).verifiedKitFloor, 2)

        // Another Mac, with only the key. The person sees what it holds first.
        let spare = try mac()
        spare.person.onKit = { $0 == nil ? second : nil }
        spare.person.onTicket = { [relay] in try? relay?.code("recovery", handle) }
        var seen: SyncReview.Recovery?
        spare.person.onReview = { if case .recovery(let view) = $0 { seen = view }; return false }
        refused(.cancelled) { _ = try spare.worker.recover(with: spare.person) }
        XCTAssertEqual(seen?.name, "Synthetic")
        XCTAssertEqual(seen?.includesTail, false)
        XCTAssertTrue(try spare.installation.list().items.isEmpty)
        spare.person.onReview = { _ in true }
        let back = try spare.worker.recover(with: spare.person)
        XCTAssertNotEqual(back.workspace, ws)
        XCTAssertEqual(try spare.title(back.workspace, kept), "Before")
        try spare.installation.verifyStore(workspace: back.workspace)
        XCTAssertEqual(try spare.identity(back.workspace).person, try desk.identity(ws).person)
        XCTAssertFalse(try spare.worker.isEnrolled(try spare.identity(back.workspace)))
        XCTAssertTrue(try leftovers(spare).isEmpty)

        // Turning it off keeps the work, and it can be turned on again.
        XCTAssertTrue(try desk.act(.retire, ws).retired)
        XCTAssertEqual(try desk.title(ws, kept), "Before")
        _ = try desk.share(ws, on: relay)
        let again = try desk.act(.status, ws)
        XCTAssertNotEqual(again.handle, handle)
        XCTAssertEqual(again.publishedGeneration, 1)
    }

    /// Between the protected slot and the workspace there is one moment a stop can fall in.
    func testFirstSetUpStoppedHalfwayStartsAgain() throws {
        let desk = try mac()
        let place = try desk.identity(desk.installation.create(name: "Synthetic").workspace)
        let ws = place.workspace
        let binding = try CustodyBinding(home: desk.home, workspace: ws, incarnation: place.incarnation,
                                         person: place.person, device: place.device)
        // The app itself stops between its two entries: nothing refers to the first.
        let index = desk.vault.slot(index: binding)
        index.error = .locked
        desk.person.onSave = { [index] kit in
            index.error = nil
            defer { index.race = false }
            return (try? kit.save(to: desk.drawer.appendingPathComponent("lost.key"))) != nil
        }
        index.error = nil
        index.afterWrite = { [index] in
            index.afterWrite = nil
            // The worker dies before it can store anything about the group.
            desk.crash()
        }
        refused(.unknown) { try desk.act(.enroll(label: "Desk"), ws, server: relay.server) }
        XCTAssertTrue(try desk.worker.isEnrolled(place))
        refused(.waiting) { try desk.act(.status, ws) }
        // The second try takes the same place over, with a new key.
        let slot = try CustodyIndex(entry: index).existing()
        _ = try desk.share(ws, on: relay)
        XCTAssertEqual(try CustodyIndex(entry: index).existing(), slot)
        XCTAssertEqual(try desk.act(.sync(once: false), ws).progress?.state, .current)
    }

    func testOnePersonOnTwoMacsKeepsOneIdentity() throws {
        let desk = try mac(), laptop = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        let me = try desk.identity(ws).person
        let first = try desk.issue(ws, "Before sync")
        _ = try desk.share(ws, on: relay)

        let done = Pairing.run(desk, ws, laptop, on: relay, as: "Me", person: me, typed: true)
        XCTAssertEqual(try done.owner.get().members.map(\.label), ["Desk", "Laptop"])
        let arrived = try done.guest.get()
        XCTAssertEqual(arrived.workspace, ws)
        XCTAssertEqual(try laptop.identity(ws).person, me)
        XCTAssertNotEqual(try laptop.identity(ws).device, try desk.identity(ws).device)
        XCTAssertEqual(try laptop.title(ws, first), "Before sync")
        XCTAssertTrue(try leftovers(laptop).isEmpty)

        // Both change one title while apart. Nothing is lost on either side.
        try desk.rename(ws, first, "From the desk")
        try laptop.rename(ws, first, "From the laptop")
        let made = try laptop.issue(ws, "Only on the laptop")
        for one in [laptop, desk, laptop] { XCTAssertEqual(try one.act(.sync(once: false), ws).progress?.state, .current) }
        let here = try desk.read(ws, "issue.get", ["issue": .string(first)])
        XCTAssertEqual(here["title"], try laptop.read(ws, "issue.get", ["issue": .string(first)])["title"])
        XCTAssertEqual(here["conflicts"], .array([.string("title")]))
        XCTAssertEqual(try desk.title(ws, made), "Only on the laptop")
        XCTAssertEqual(try desk.read(ws, "issue.get", ["issue": .string(made)])["key"],
                       try laptop.read(ws, "issue.get", ["issue": .string(made)])["key"])

        // The Mac that already has the workspace hears that before anyone is admitted.
        let twice = Pairing.run(desk, ws, laptop, on: relay, as: "Me", person: me)
        XCTAssertEqual(twice.guest.failure?.reason, .present)
        XCTAssertEqual(twice.guest.failure?.workspace, ws)
        XCTAssertNotNil(twice.owner.failure)
        XCTAssertEqual(try desk.act(.status, ws).members.count, 2)
    }

    func testARemovedMacKeepsItsWorkAndCanComeBack() throws {
        let desk = try mac(), laptop = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        _ = try desk.share(ws, on: relay)
        let done = Pairing.run(desk, ws, laptop, on: relay, as: "Ada")
        let guest = try laptop.identity(try done.guest.get().workspace)
        XCTAssertNotEqual(guest.person, try desk.identity(ws).person)
        let shared = try laptop.issue(ws, "Sent before the removal")
        XCTAssertEqual(try laptop.act(.sync(once: false), ws).pending, 0)

        XCTAssertEqual(try desk.act(.remove(device: guest.device, rotate: false), ws).members.count, 1)
        let mine = try laptop.issue(ws, "Written after it")
        refused(.revoked) { try laptop.act(.sync(once: false), ws) }

        // An open session holds the copy. Nothing changes until it is closed.
        let open = try laptop.open(ws)
        XCTAssertThrowsError(try laptop.worker.separate(guest)) { XCTAssertEqual(($0 as? Failure)?.code, "busy") }
        open.close()
        XCTAssertTrue(try leftovers(laptop).isEmpty)
        let own = try laptop.worker.separate(guest)
        XCTAssertNotEqual(own.workspace, ws)
        XCTAssertEqual(try laptop.title(own.workspace, shared), "Sent before the removal")
        XCTAssertEqual(try laptop.title(own.workspace, mine), "Written after it")
        XCTAssertEqual(try laptop.identity(own.workspace).person, guest.person)
        XCTAssertFalse(try laptop.worker.isEnrolled(try laptop.identity(own.workspace)))
        // Its old keys are gone for good, and nothing can ask for them.
        let binding = try CustodyBinding(home: laptop.home, workspace: ws, incarnation: guest.incarnation,
                                         person: guest.person, device: guest.device)
        let slot = laptop.vault.slot(anchor: try CustodyIndex(entry: laptop.vault.index(binding)).existing())
        XCTAssertEqual(slot.error, .revoked)
        XCTAssertNil(slot.anchor)
        refused(.continuity) { _ = try laptop.worker.perform(.status, in: guest, with: laptop.person) }

        // The place is free for a new invitation, beside the kept copy.
        let back = Pairing.run(desk, ws, laptop, on: relay, as: "Ada", person: guest.person)
        XCTAssertEqual(try back.guest.get().workspace, ws)
        XCTAssertEqual(try laptop.installation.list().items.count, 2)
        XCTAssertEqual(try laptop.title(ws, shared), "Sent before the removal")
        XCTAssertNil(try? laptop.title(ws, mine))
        XCTAssertEqual(try laptop.act(.sync(once: false), ws).progress?.state, .current)
        // The copy it kept can be shared by itself, as its own group.
        _ = try laptop.share(own.workspace, on: relay, label: "Laptop")
    }

    func testDifferentWordsAdmitNobody() throws {
        let desk = try mac(), laptop = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        _ = try desk.share(ws, on: relay)
        let done = Pairing.run(desk, ws, laptop, on: relay, as: "Ada", agree: false)
        XCTAssertNotNil(done.owner.failure)
        XCTAssertNotNil(done.guest.failure)
        XCTAssertEqual(try desk.act(.status, ws).members.count, 1)
        XCTAssertTrue(try laptop.installation.list().items.isEmpty)
        XCTAssertTrue(try leftovers(laptop).isEmpty)
        XCTAssertEqual(laptop.vault.writes, 0)
    }

    /// The app can stop at any step. The next start finishes what was begun.
    func testInterruptedArrivalAndDepartureFinishLater() throws {
        let tools = try XCTUnwrap(Mac.tools)
        let desk = try mac()
        let ws = try desk.installation.create(name: "Synthetic").workspace
        _ = try desk.share(ws, on: relay)

        // A helper that stops at one command while a file says so.
        let switches = try privateFolder()
        defer { try? FileManager.default.removeItem(at: switches) }
        let stubborn = switches.appendingPathComponent("helper")
        let script = """
        #!/bin/sh
        if [ "$1" = workspace ] && [ -e "\(switches.path)/$2" ]; then exit 1; fi
        exec "\(tools.helper)" "$@"
        """
        try Data(script.utf8).write(to: stubborn)
        try FileManager.default.setAttributes([.posixPermissions: 0o700], ofItemAtPath: stubborn.path)
        func block(_ command: String, _ on: Bool) {
            let file = switches.appendingPathComponent(command)
            if on { _ = FileManager.default.createFile(atPath: file.path, contents: nil) }
            else { try? FileManager.default.removeItem(at: file) }
        }
        let laptop = try Mac(helper: stubborn.path, worker: tools.worker)

        block("register", true)
        let done = Pairing.run(desk, ws, laptop, on: relay, as: "Ada")
        XCTAssertEqual(try done.owner.get().members.count, 2)
        XCTAssertNotNil(done.guest.failure as Any?)
        XCTAssertTrue(try laptop.installation.list().items.isEmpty)
        XCTAssertEqual(try leftovers(laptop).count, 1)
        XCTAssertTrue(try laptop.worker.finishInterrupted().isEmpty)
        block("register", false)
        XCTAssertEqual(try laptop.worker.finishInterrupted().map(\.registration.workspace), [ws])
        XCTAssertTrue(try leftovers(laptop).isEmpty)
        XCTAssertEqual(try laptop.act(.sync(once: false), ws).progress?.state, .current)

        let guest = try laptop.identity(ws)
        let kept = try laptop.issue(ws, "Kept")
        block("separate", true)
        XCTAssertThrowsError(try laptop.worker.separate(guest))
        XCTAssertEqual(try leftovers(laptop).count, 1)
        block("separate", false)
        let own = try XCTUnwrap(laptop.worker.finishInterrupted().first)
        XCTAssertEqual(own.replaced, ws)
        XCTAssertEqual(try laptop.title(own.registration.workspace, kept), "Kept")
        XCTAssertTrue(try leftovers(laptop).isEmpty)
        XCTAssertTrue(try laptop.worker.finishInterrupted().isEmpty)

        // An arrival that never got its workspace takes its keys along.
        let slot = UUID().uuidString.lowercased()
        let note = laptop.home.appendingPathComponent(".join-\(slot)")
        try JSONEncoder().encode(CustodyBindingFixture.other(guest)).write(to: note)
        XCTAssertTrue(try laptop.worker.finishInterrupted().isEmpty)
        XCTAssertTrue(try leftovers(laptop).isEmpty)
        // One cut off while it was written named nothing yet.
        try Data("{".utf8).write(to: note)
        XCTAssertTrue(try laptop.worker.finishInterrupted().isEmpty)
        XCTAssertTrue(try leftovers(laptop).isEmpty)
    }

    func testAnInstallationWithoutAnAccountSaysSo() throws {
        let desk = try mac()
        let facts = try desk.worker.account(.show(ask: false), with: desk.person)
        XCTAssertNil(facts.account)
        XCTAssertNil(facts.workspaces)
        XCTAssertEqual(desk.vault.writes, 0)
        refused(.invalid) { _ = try desk.worker.read(invitation: "not an invitation", with: desk.person) }
        relay.stop()
        refused(.offline) { _ = try desk.worker.check(server: relay.origin, with: desk.person) }
    }

    private func leftovers(_ mac: Mac) throws -> [String] {
        try FileManager.default.contentsOfDirectory(atPath: mac.home.path)
            .filter { $0.hasPrefix(".join-") || $0.hasPrefix(".leave-") }
    }
}

private extension Result where Failure == any Error {
    var failure: SyncFailure? {
        if case .failure(let error) = self { return error as? SyncFailure ?? SyncFailure(.unknown) }
        return nil
    }
}

private enum CustodyBindingFixture {
    /// The same person's workspace as it would look on a device nobody admitted.
    static func other(_ place: WorkspaceIdentity) -> WorkspaceIdentity {
        let fields = ["workspace": place.workspace, "incarnation": UUID().uuidString.lowercased(),
                      "person": place.person, "device": UUID().uuidString.lowercased()]
        let bytes = try! JSONEncoder().encode(fields)
        return try! JSONDecoder().decode(WorkspaceIdentity.self, from: bytes)
    }
}
