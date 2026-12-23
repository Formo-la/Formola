import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// People with more than one Mac, and someone in front of each. The helper, the private
/// worker and the server are real. Workspaces, people and keys are made up.
@MainActor
class Journeys: XCTestCase {
    private var desks: [Desk] = []

    /// The server these people use.
    var server: SyncServer { fatalError("Every suite names its server") }
    /// Where their copies of Formola find Formola's own service, if they know one.
    var service: SyncServer? { nil }
    /// Nil on Formola's service, which admits accounts and hands out no codes.
    func operatorCode(_ mode: String, _ handle: String) throws -> String? { nil }

    override func tearDown() async throws {
        for desk in desks { await desk.close() }
        desks = []
    }

    func mac(_ name: String, helper: String? = nil) async throws -> (Mac, AppModel) {
        let desk = try await Desk(name, service: service, helper: helper)
        desks.append(desk)
        return (desk.mac, desk.app)
    }

    /// Quits Formola and opens it again.
    func relaunch(_ app: AppModel) async throws -> AppModel {
        let desk = try XCTUnwrap(desks.first { $0.app === app })
        await desk.relaunch()
        return desk.app
    }

    @nonobjc func until(_ what: String, seconds: Double = 20, _ done: () throws -> Bool,
                        file: StaticString = #filePath, line: UInt = #line) async throws {
        let end = Date(timeIntervalSinceNow: seconds)
        while try !done() {
            guard Date() < end else { return XCTFail("Waited too long: \(what)", file: file, line: line) }
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    /// Plays the person in front of a run until it is over. No answer declines.
    @discardableResult
    @nonobjc func follow(_ run: SyncRun?, file: StaticString = #filePath, line: UInt = #line,
                         _ answer: (SyncRun, SyncRun.Question) throws -> SyncRun.Answer?) async throws -> SyncFailure? {
        let run = try XCTUnwrap(run, "Nothing was started", file: file, line: line)
        let end = Date(timeIntervalSinceNow: 45)
        while run.outcome == nil {
            guard Date() < end else {
                run.stop()
                XCTFail("The run didn't end: \(run.step), \(String(describing: run.question))", file: file, line: line)
                break
            }
            if run.isAsking, let question = run.question {
                if let answer = try answer(run, question) { run.answer(answer) } else { run.decline() }
            }
            try await Task.sleep(for: .milliseconds(5))
        }
        if case .failed(let failure)? = run.outcome { return failure }
        return nil
    }

    /// Every answer a careful person gives while turning sync on.
    @nonobjc func careful(_ key: URL, _ sync: SyncModel) -> (SyncRun, SyncRun.Question) throws -> SyncRun.Answer? {
        { [unowned self] _, question in
            switch question {
            case .saveKey(nil): .file(key)
            case .saveKey: .yes
            case .ticket: try operatorCode("ticket", try XCTUnwrap(sync.status?.handle)).map(SyncRun.Answer.text)
            default: nil
            }
        }
    }

    /// Creates a workspace, which nobody needs an account or a server for.
    func create(_ app: AppModel, name: String = "Core") async throws -> SyncModel {
        await app.create(name: name)
        let sync = try XCTUnwrap(app.workspace?.sync)
        try await until("sync is off") { sync.state == .off }
        return sync
    }

    /// Turns sync on for the open workspace. Returns the file its recovery key is in.
    func turnOn(_ app: AppModel, _ mac: Mac, file: StaticString = #filePath, line: UInt = #line) async throws -> URL {
        let sync = try XCTUnwrap(app.workspace?.sync)
        let key = mac.drawer.appendingPathComponent("\(newID()).key")
        let failure = try await follow(sync.turnOn(server, label: app.deviceName), file: file, line: line, careful(key, sync))
        XCTAssertNil(failure, file: file, line: line)
        XCTAssertTrue(sync.isShared, file: file, line: line)
        return key
    }

    func share(_ app: AppModel, _ mac: Mac, name: String = "Core",
               file: StaticString = #filePath, line: UInt = #line) async throws -> (SyncModel, URL) {
        let sync = try await create(app, name: name)
        return (sync, try await turnOn(app, mac, file: file, line: line))
    }

    func issue(_ app: AppModel, _ title: String) async throws -> String {
        let workspace = try XCTUnwrap(app.workspace)
        let id = newID(), op = newID()
        let params = workspace.engine.write(["issue": .string(id), "fields": .object(["title": .string(title)])], op: op)
        let receipt: Receipt = try await workspace.engine.call("issue.create", params)
        XCTAssertEqual(receipt.op, op)
        await workspace.catchUp()
        return id
    }

    func edit(_ app: AppModel, _ method: String, _ fields: [String: Value]) async throws {
        let workspace = try XCTUnwrap(app.workspace)
        let _: Receipt = try await workspace.engine.call(method, workspace.engine.write(fields, op: newID()))
        await workspace.catchUp()
    }

    /// What two people read to each other from their screens.
    @MainActor private final class Table { var owner: [String] = [], guest: [String] = [] }

    /// One Mac lets another in. `person` is nil for someone new. `account` is the code they
    /// read out where accounts are admitted.
    func pair(_ owner: AppModel, _ guest: AppModel, person: String?, name: String, account: String? = nil,
              file: StaticString = #filePath, line: UInt = #line) async throws {
        let table = Table()
        let sync = try XCTUnwrap(owner.workspace?.sync)
        let adding = sync.add(person: person, name: name, account: account)
        let mine = person == owner.workspace?.me?.person
        XCTAssertEqual(adding?.purpose, person == nil ? .person(name) : .device(for: mine ? nil : name), file: file, line: line)
        let added = Task {
            try await follow(adding, file: file, line: line) { _, question in
                guard case .words(let shown) = question, shown.name == name else { return nil }
                table.owner = shown.words
                return .yes
            }
        }
        let text = try await invitation(adding, file: file, line: line)
        let facts = try await guest.read(invitation: text).get()
        XCTAssertEqual(facts.origin, server.origin)
        let joined = try await follow(guest.join(text, at: server), file: file, line: line) { _, question in
            guard case .words(let shown) = question else { return nil }
            table.guest = shown.words
            return .yes
        }
        let done = try await added.value
        XCTAssertNil(done, file: file, line: line)
        XCTAssertNil(joined, file: file, line: line)
        XCTAssertEqual(table.owner, table.guest, file: file, line: line)
        XCTAssertEqual(table.owner.count, 6, file: file, line: line)
    }

    /// No processes overlap between sharing the request, granting access and collection.
    func delayedJoin(_ owner: AppModel, _ other: AppModel, asMe: Bool) async throws {
        let me = try XCTUnwrap(owner.workspace?.me)
        let name = asMe ? me.name : "Guest"
        let sync = try XCTUnwrap(owner.workspace?.sync)
        let request = try await other.requestDevice(hosted: service != nil).get()
        let receiving = try await relaunch(other)
        let resumed = try await receiving.requestDevice(hosted: service != nil).get()
        XCTAssertEqual(request, resumed)
        let adding = sync.add(person: asMe ? me.person : nil, name: name, request: resumed.link)
        let failure = try await follow(adding) { _, question in
            guard case .admission(let grant) = question, grant.name == name,
                  grant.label == request.label else { return nil }
            return .yes
        }
        XCTAssertNil(failure)
        let link = try XCTUnwrap(sync.status?.privateInvitation)
        let reopened = try await relaunch(owner)
        try await until("invitation after reopening") { reopened.workspace?.sync.status?.privateInvitation == link }
        let details = try await receiving.read(invitation: link).get()
        XCTAssertEqual(details.title, "Core")
        XCTAssertEqual(details.name, name)
        let result = try await follow(receiving.join(link, at: server)) { _, question in
            guard case .admission(let grant) = question, grant.title == "Core", grant.label == nil else { return nil }
            return .yes
        }
        XCTAssertNil(result)
        let copy = try XCTUnwrap(receiving.workspace)
        XCTAssertEqual(copy.me?.name, name)
        XCTAssertEqual(copy.me?.person == me.person, asMe)
        XCTAssertEqual(copy.rows.map(\.title), ["Local first"])
        let used = await receiving.read(invitation: link)
        if case .failure(let failure) = used { XCTAssertEqual(failure.reason, .expired) }
        else { XCTFail("A collected invitation reopened") }
    }

    /// Only one link crosses hands. Each device quits between stages.
    func joinByLink(_ owner: AppModel, _ guest: AppModel, personal: Bool) async throws {
        let me = try XCTUnwrap(owner.workspace?.me)
        let name = personal ? me.name : "Bea"
        let source = try XCTUnwrap(owner.workspace?.sync)
        let failure = await source.offer(person: personal ? me.person : nil, name: name)
        XCTAssertNil(failure)
        let offer = try XCTUnwrap(source.status?.offer)
        let original = try XCTUnwrap(offer.link)
        XCTAssertTrue(original.hasPrefix("formola://invite/v1#"))
        let handle = try XCTUnwrap(source.status?.handle)
        let link: String
        if personal, let service {
            let vault = SharedVault()
            let sender = try XCTUnwrap(KeychainHandoff(service: service, vault: vault, now: { Int(Date().timeIntervalSince1970) }))
            let saved = await sender.offer(link: original, expires: offer.expires, account: try XCTUnwrap(source.status?.account),
                                           origin: server.origin, handle: handle)
            XCTAssertTrue(saved)
            await owner.finish()
            let reader = try XCTUnwrap(KeychainHandoff(service: service, vault: vault, now: { Int(Date().timeIntervalSince1970) }))
            let workspace = try XCTUnwrap(guest.account.facts?.workspaces?.first)
            let received = await reader.receive(account: try XCTUnwrap(guest.account.signedIn?.id), origin: server.origin, handle: workspace.handle)
            link = try XCTUnwrap(received)
        } else {
            link = original
            await owner.finish()
        }
        let facts = try await guest.read(invitation: link).get()
        XCTAssertEqual(facts.origin, server.origin)
        XCTAssertEqual(facts.hosted, service != nil)
        XCTAssertEqual(facts.handle, handle)
        let waiting = try await guest.apply(invitation: link, server: server).get()
        XCTAssertFalse(waiting.ready)
        XCTAssertNil(guest.workspace)
        await guest.finish()

        let reopened = try await relaunch(owner)
        try await until("the invitation to survive reopening") {
            reopened.workspace?.sync.status?.offer != nil && reopened.workspace?.sync.isConnected == true
        }
        let sync = try XCTUnwrap(reopened.workspace?.sync)
        let checked = await sync.refreshOffer()
        XCTAssertNil(checked)
        XCTAssertEqual(sync.status?.offer?.state, .review)
        XCTAssertEqual(sync.status?.offer?.label, "Laptop")
        XCTAssertEqual(sync.status?.members.count, 1)
        let granted = try await follow(sync.reviewOffer()) { _, question in
            guard case .admission(let grant) = question, grant.name == name, grant.label == "Laptop" else { return nil }
            return .yes
        }
        XCTAssertNil(granted)
        XCTAssertEqual(sync.status?.offer?.state, .sent)
        XCTAssertEqual(sync.status?.members.count, 2)
        await reopened.finish()

        let back = try await relaunch(guest)
        await back.account.load()
        let restored = try await back.pendingInvite().get()
        let pending = try XCTUnwrap(restored)
        XCTAssertEqual(pending.handle, handle)
        let invitation = try await back.apply(invitation: pending.invitation, server: server).get()
        XCTAssertTrue(invitation.ready)
        let joined = try await follow(back.join(invitation.invitation, at: server, route: .invitation)) { _, question in
            guard case .admission(let grant) = question, grant.name == name, grant.title == "Core" else { return nil }
            return .yes
        }
        XCTAssertNil(joined)
        XCTAssertEqual(back.workspace?.me?.person == me.person, personal)
        XCTAssertEqual(back.workspace?.me?.name, name)
        XCTAssertEqual(back.workspace?.rows.map(\.title), ["Shared by link"])
        let consumed = try await back.pendingInvite().get()
        XCTAssertNil(consumed)
        let opened = try await relaunch(back)
        XCTAssertEqual(opened.workspace?.rows.map(\.title), ["Shared by link"])
    }

    /// The text on the owner's screen, once there is one.
    func invitation(_ run: SyncRun?, file: StaticString = #filePath, line: UInt = #line) async throws -> String {
        var found: String?
        try await until("the invitation is ready", {
            if case .invited(let text, _, _)? = run?.step { found = text }
            return found != nil || run?.isOver == true
        }, file: file, line: line)
        return try XCTUnwrap(found, file: file, line: line)
    }

    /// Sends and reads everything there is, in a run that starts now.
    func settled(_ app: AppModel, file: StaticString = #filePath, line: UInt = #line) async throws {
        let sync = try XCTUnwrap(app.workspace?.sync)
        try await until("an earlier run is over", { sync.background == nil }, file: file, line: line)
        let before = sync.checked
        sync.syncNow()
        try await until("a run starts and ends", { sync.background == nil && sync.waiting == 0 && sync.checked != before },
                        file: file, line: line)
    }
}

/// People with a server of their own.
@MainActor
class OwnServer: Journeys {
    private(set) var relay: Relay!
    /// Gone after the test.
    private(set) var folder: URL!

    override var server: SyncServer { relay.server }
    override func operatorCode(_ mode: String, _ handle: String) throws -> String? { try relay.code(mode, handle) }

    override func setUp() async throws {
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        folder = try privateFolder()
        relay = try Relay(path: tools.relay, in: folder)
    }

    override func tearDown() async throws {
        try await super.tearDown()
        relay?.stop()
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }
}

/// The same behind a connection that a test can spoil.
@MainActor
class SpoiledWay: OwnServer {
    private(set) var way: Way!

    override var server: SyncServer { way.server }

    override func setUp() async throws {
        try await super.setUp()
        way = try Way(to: relay.port)
    }

    func ending(_ run: SyncRun?) -> SyncWords.Ending? { run.flatMap { SyncWords.ending(of: $0, in: "Core") } }

    /// Says yes to the six words, and to nothing else.
    func agree(_ run: SyncRun, _ question: SyncRun.Question) -> SyncRun.Answer? {
        if case .words = question { return .yes }
        return nil
    }
}
