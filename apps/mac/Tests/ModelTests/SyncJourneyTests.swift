import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Journeys of people with more than one Mac, through the app's own model. The helper, the
/// private worker and an independent server are real. Workspaces, people and keys are made up.
@MainActor
final class SyncJourneyTests: XCTestCase {
    private var relay: Relay!
    private var folder: URL!
    private var macs: [(mac: Mac, app: AppModel, profile: URL)] = []

    override func setUp() async throws {
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        folder = try privateFolder()
        relay = try Relay(path: tools.relay, in: folder)
    }

    override func tearDown() async throws {
        for (_, app, profile) in macs {
            await app.finish()
            try? FileManager.default.removeItem(at: profile)
        }
        macs = []
        relay?.stop()
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }

    /// A Mac with its own data, keychain and person, and Formola just opened on it.
    private func mac(_ name: String) async throws -> (Mac, AppModel) {
        let tools = try XCTUnwrap(Mac.tools)
        let mac = try Mac(helper: tools.helper, worker: tools.worker)
        let profile = try privateFolder()
        let app = AppModel(installation: mac.installation, profile: profile, computer: name, sync: mac.worker)
        macs.append((mac, app, profile))
        await app.start()
        return (mac, app)
    }

    /// Formola quit and opened again on the same Mac.
    private func relaunch(_ app: AppModel) async throws -> AppModel {
        let index = try XCTUnwrap(macs.firstIndex { $0.app === app })
        await app.finish()
        let again = AppModel(installation: macs[index].mac.installation, profile: macs[index].profile,
                             computer: app.computer, sync: macs[index].mac.worker)
        macs[index].app = again
        await again.start()
        return again
    }

    private func until(_ what: String, seconds: Double = 20, _ done: () throws -> Bool,
                       file: StaticString = #filePath, line: UInt = #line) async throws {
        let end = Date(timeIntervalSinceNow: seconds)
        while try !done() {
            guard Date() < end else { return XCTFail("Waited too long: \(what)", file: file, line: line) }
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    /// Plays the person in front of a run until it is over. No answer declines.
    @discardableResult
    private func follow(_ run: SyncRun?, file: StaticString = #filePath, line: UInt = #line,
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
    private func careful(_ key: URL, _ sync: SyncModel) -> (SyncRun, SyncRun.Question) throws -> SyncRun.Answer? {
        { [relay] run, question in
            switch question {
            case .saveKey(nil): return .file(key)
            case .saveKey: return .yes
            case .ticket: return .text(try relay!.code("ticket", try XCTUnwrap(sync.status?.handle)))
            default: return nil
            }
        }
    }

    private func share(_ app: AppModel, _ mac: Mac, name: String = "Core",
                       file: StaticString = #filePath, line: UInt = #line) async throws -> (SyncModel, URL) {
        await app.create(name: name)
        let sync = try XCTUnwrap(app.workspace?.sync)
        try await until("sync is off") { sync.state == .off }
        let key = mac.drawer.appendingPathComponent("\(name).key")
        let failure = try await follow(sync.turnOn(relay.server, label: app.deviceName), careful(key, sync))
        XCTAssertNil(failure, file: file, line: line)
        XCTAssertTrue(sync.isShared, file: file, line: line)
        return (sync, key)
    }

    private func issue(_ app: AppModel, _ title: String) async throws -> String {
        let workspace = try XCTUnwrap(app.workspace)
        let id = newID(), op = newID()
        let params = workspace.engine.write(["issue": .string(id), "fields": .object(["title": .string(title)])], op: op)
        let receipt: Receipt = try await workspace.engine.call("issue.create", params)
        XCTAssertEqual(receipt.op, op)
        await workspace.catchUp()
        return id
    }

    func testSyncRunsBesideTheOpenWorkspace() async throws {
        let (desk, app) = try await mac("Desk")
        await app.create(name: "Core")
        let workspace = try XCTUnwrap(app.workspace)
        let sync = workspace.sync
        try await until("sync is off") { sync.state == .off }
        XCTAssertEqual(sync.glance.action, .turnOn)
        XCTAssertNil(sync.glance.server)
        _ = try await issue(app, "Before anything is shared")
        XCTAssertEqual(sync.waiting, 0)

        // The first code is a wrong one. Everything else is what a careful person does.
        let key = desk.drawer.appendingPathComponent("Core.key")
        let careful = careful(key, sync)
        var problems: [SyncFailure.Reason?] = []
        var first = true
        let failure = try await follow(sync.turnOn(relay.server, label: "Desk")) { run, question in
            if question == .ticket {
                problems.append(run.problem?.reason)
                if first { first = false; return .text(String(repeating: "0", count: 64)) }
            }
            return try careful(run, question)
        }
        XCTAssertNil(failure)
        XCTAssertEqual(problems, [nil, .authentication])
        XCTAssertTrue(FileManager.default.fileExists(atPath: key.path))
        try await until("the first check is over") { sync.background == nil && sync.justChecked }
        XCTAssertEqual(sync.glance.text, "Synced · just now")
        XCTAssertEqual(sync.glance.server, "127.0.0.1")
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])

        // An edit goes out by itself a moment later, through the same open session.
        _ = try await issue(app, "After it is shared")
        XCTAssertEqual(sync.waiting, 1)
        XCTAssertEqual(sync.glance.text, "Pending sync · 1")
        try await until("the edit is sent") { sync.waiting == 0 && sync.background == nil }
        XCTAssertNil(sync.problem)
        XCTAssertEqual(workspace.rows.map(\.title).sorted(), ["After it is shared", "Before anything is shared"])
        XCTAssertFalse(workspace.disconnected)
        _ = try await issue(app, "And the session still works")
    }

    /// What two people read to each other from their screens.
    @MainActor private final class Table { var owner: [String] = [], guest: [String] = [] }

    /// One Mac lets another in. `person` is nil for someone new.
    private func pair(_ owner: AppModel, _ guest: AppModel, person: String?, name: String,
                      file: StaticString = #filePath, line: UInt = #line) async throws {
        let table = Table()
        let sync = try XCTUnwrap(owner.workspace?.sync)
        let adding = sync.add(person: person, name: name)
        let added = Task {
            try await follow(adding, file: file, line: line) { _, question in
                guard case .words(let shown) = question, shown.name == name else { return nil }
                table.owner = shown.words
                return .yes
            }
        }
        var invitation: String?
        try await until("the invitation is ready") {
            if case .invited(let text, _, _)? = adding?.step { invitation = text }
            return invitation != nil || adding?.isOver == true
        }
        let text = try XCTUnwrap(invitation, file: file, line: line)
        let facts = try await guest.read(invitation: text).get()
        XCTAssertEqual(facts.origin, relay.origin)
        let joined = try await follow(guest.join(text, at: relay.server), file: file, line: line) { _, question in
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

    private func settled(_ app: AppModel, file: StaticString = #filePath, line: UInt = #line) async throws {
        let sync = try XCTUnwrap(app.workspace?.sync)
        sync.syncNow()
        try await until("a run starts and ends", { sync.background == nil && sync.waiting == 0 && sync.justChecked },
                        file: file, line: line)
    }

    func testASecondMacJoinsAndADisagreementIsSettled() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, laptop) = try await mac("Laptop")
        let (sync, _) = try await share(desk, owner)
        await desk.setMyName("Ada")
        let first = try await issue(desk, "Shared from the start")
        let me = try XCTUnwrap(desk.workspace?.me)
        try await pair(desk, laptop, person: me.person, name: me.name)

        // The same person, on a device of its own, with everything there from the start.
        XCTAssertEqual(laptop.phase, .open)
        let other = try XCTUnwrap(laptop.workspace)
        XCTAssertEqual(other.name, "Core")
        XCTAssertEqual(other.me?.name, "Ada")
        XCTAssertEqual(other.me?.person, me.person)
        XCTAssertEqual(other.rows.map(\.title), ["Shared from the start"])
        try await until("the laptop knows its group") { other.sync.isShared }
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk", "Laptop"])
        XCTAssertEqual(other.sync.status?.members.map(\.label), ["Desk", "Laptop"])

        // Both change one title while they can't hear each other.
        try await until("both are quiet") { sync.background == nil && other.sync.background == nil }
        await sync.setPaused(true)
        await other.sync.setPaused(true)
        for (app, title) in [(desk, "The desk's title"), (laptop, "The laptop's title")] {
            let document = try XCTUnwrap(app.workspace).open(first)
            await document.load()
            document.title = title
            document.edit(.title)
            await document.commit(.title, .enter)
            XCTAssertEqual(document.saveState, .saved)
        }
        XCTAssertEqual(sync.glance.text, "Sync paused · 1 waiting")
        await sync.setPaused(false)
        try await settled(desk)
        await other.sync.setPaused(false)
        try await settled(laptop)
        XCTAssertEqual(other.sync.conflicts?.total, 1)
        XCTAssertEqual(other.sync.glance.text, "Synced · 1 conflict to review")
        XCTAssertEqual(other.sync.glance.action, .open(first))

        let document = try XCTUnwrap(other.documents.first)
        try await until("the open issue shows both titles") { document.conflicts.count == 1 }
        let conflict = try XCTUnwrap(document.conflicts.first)
        XCTAssertEqual(conflict.field, "title")
        XCTAssertEqual(Set(conflict.versions.map(\.words)), ["The desk's title", "The laptop's title"])
        let chosen = try XCTUnwrap(conflict.versions.first { $0.words == "The desk's title" })
        let kept = await document.settle(conflict, with: chosen.value)
        XCTAssertTrue(kept)
        XCTAssertTrue(document.conflicts.isEmpty)
        XCTAssertEqual(document.detail?.title, "The desk's title")
        try await until("nothing is left to choose") { other.sync.conflicts?.total == 0 }
        try await settled(laptop)
        try await settled(desk)
        try await until("the desk shows the choice") { desk.workspace?.rows.map(\.title) == ["The desk's title"] }
        XCTAssertEqual(sync.conflicts?.total, 0)
        XCTAssertEqual(sync.glance.text, "Synced · just now")
    }

    private func edit(_ app: AppModel, _ method: String, _ fields: [String: Value]) async throws {
        let workspace = try XCTUnwrap(app.workspace)
        let _: Receipt = try await workspace.engine.call(method, workspace.engine.write(fields, op: newID()))
        await workspace.catchUp()
    }

    /// Both edit without hearing each other, then both send. The laptop reads both versions.
    private func apart(_ desk: AppModel, _ laptop: AppModel, _ body: (AppModel) async throws -> Void) async throws {
        for app in [desk, laptop] {
            let sync = try XCTUnwrap(app.workspace?.sync)
            try await until("quiet") { sync.isShared && sync.background == nil }
            await sync.setPaused(true)
        }
        for app in [desk, laptop] { try await body(app) }
        for app in [desk, laptop] {
            await app.workspace?.sync.setPaused(false)
            try await settled(app)
        }
    }

    func testEveryKindOfDisagreementCanBeSettled() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, laptop) = try await mac("Laptop")
        let (sync, _) = try await share(desk, owner)
        let me = try XCTUnwrap(desk.workspace?.me)
        let written = try await issue(desk, "Both write the description")
        let gone = try await issue(desk, "One deletes, one edits")
        let comment = newID()
        let start: IssueDetail = try await XCTUnwrap(desk.workspace).engine.call("issue.get", ["issue": .string(written)])
        try await edit(desk, "comment.create", ["issue": .string(written), "expected": .string(start.revision),
                                                "comment": .string(comment), "body": .string("First thoughts")])
        try await pair(desk, laptop, person: me.person, name: "Me")
        let theirs = try XCTUnwrap(laptop.workspace)

        try await apart(desk, laptop) { app in
            let name = app === desk ? "desk" : "laptop"
            let engine = try XCTUnwrap(app.workspace).engine
            let one: IssueDetail = try await engine.call("issue.get", ["issue": .string(written)])
            try await edit(app, "issue.update", ["issue": .string(written), "expected": .string(one.revision),
                                                 "patch": .object(["body": .string("From the \(name)")])])
            let now: IssueDetail = try await engine.call("issue.get", ["issue": .string(written)])
            let replies: Page<Comment> = try await engine.call("comment.list", ["issue": .string(written)])
            try await edit(app, "comment.update", [
                "issue": .string(written), "issueRevision": .string(now.revision), "comment": .string(comment),
                "expected": .string(try XCTUnwrap(replies.items.first).revision), "body": .string("Rewritten on the \(name)")])
            if app === desk {
                let two: IssueDetail = try await engine.call("issue.get", ["issue": .string(gone)])
                let preview: DeletePreview = try await engine.call("issue.deletePreview", [
                    "action": .string("delete"), "issue": .string(gone), "limit": .integer(100)])
                try await edit(app, "issue.delete", [
                    "issue": .string(gone), "expected": .string(two.revision),
                    "scopeDigest": .string(preview.scopeDigest), "viewSequence": .string(preview.viewSequence)])
            } else {
                let two: IssueDetail = try await engine.call("issue.get", ["issue": .string(gone)])
                try await edit(app, "issue.update", ["issue": .string(gone), "expected": .string(two.revision),
                                                     "patch": .object(["title": .string("Edited, not deleted")])])
            }
            await app.setMyName("Ada of the \(name)")
            try await until("all four are counted") { app.workspace?.sync.waiting == 4 }
            let list = try await XCTUnwrap(app.workspace?.sync).waitingChanges()
            XCTAssertEqual(list.map(SyncWords.waiting), [
                "COR-1 · changed the description", "COR-1 · changed a comment",
                app === desk ? "COR-2 · moved to Trash" : "COR-2 · changed the title", "Your profile"])
        }
        try await until("both issues need a look") { theirs.sync.conflicts?.total == 2 }

        // Typing over the description settles it, but not because of a pause while typing.
        let document = theirs.open(written)
        await document.load()
        let body = try XCTUnwrap(document.conflicts.first)
        XCTAssertEqual(body.field, "body")
        XCTAssertEqual(Set(body.versions.map(\.words)), ["From the desk", "From the laptop"])
        document.body = "From both"
        document.edit(.body)
        await document.commit(.body, .pause)
        XCTAssertEqual(document.conflicts.count, 1)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.body, "From both")
        XCTAssertTrue(document.conflicts.isEmpty)

        // Two versions of their own comment.
        let reply = try XCTUnwrap(document.commentConflicts[comment])
        XCTAssertEqual(Set(reply.versions.map(\.words)), ["Rewritten on the desk", "Rewritten on the laptop"])
        let kept = try XCTUnwrap(reply.versions.first { $0.words == "Rewritten on the desk" })
        let mine = try XCTUnwrap(document.discussion.compactMap { if case .comment(let one) = $0 { one } else { nil } }.first)
        let chose = await document.settle(mine, reply, with: kept.value)
        XCTAssertTrue(chose)
        XCTAssertTrue(document.commentConflicts.isEmpty)

        // Deleted on one, edited on the other. Both stay readable until someone decides.
        let second = theirs.open(gone)
        await second.load()
        XCTAssertEqual(second.detail?.title, "Edited, not deleted")
        let life = try XCTUnwrap(second.conflicts.first { $0.field == "life" })
        let live = try XCTUnwrap(life.versions.first { $0.value.string == "live" })
        let stays = await second.settle(life, with: live.value)
        XCTAssertTrue(stays)

        // Their own name, chosen from both.
        let names = await theirs.profileConflicts()
        XCTAssertEqual(names.first.map { Set($0.versions.map(\.words)) }, ["Ada of the desk", "Ada of the laptop"])
        await laptop.setMyName("Ada")
        let left = await theirs.profileConflicts()
        XCTAssertTrue(left.isEmpty)

        try await until("nothing is left to choose") { theirs.sync.conflicts?.total == 0 && theirs.sync.background == nil }
        try await settled(laptop)
        try await settled(desk)
        try await until("the desk shows every choice") {
            desk.workspace?.me?.name == "Ada" && sync.conflicts?.total == 0 &&
                Set(desk.workspace?.rows.map(\.title) ?? []) == ["Both write the description", "Edited, not deleted"]
        }
        let after: IssueDetail = try await XCTUnwrap(desk.workspace).engine.call("issue.get", ["issue": .string(written)])
        XCTAssertEqual(after.body, "From both")
    }

    func testAPersonJoinsIsRemovedAndKeepsTheirCopy() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Guest's Mac")
        let (sync, _) = try await share(desk, owner)
        let shared = try await issue(desk, "Everyone sees this")
        try await pair(desk, guest, person: nil, name: "Bo")
        let theirs = try XCTUnwrap(guest.workspace)
        XCTAssertEqual(theirs.me?.name, "Bo")
        XCTAssertEqual(theirs.people.count, 2)
        try await until("the desk sees Bo") { desk.workspace?.people.count == 2 }

        // Bo's own view, tab and unsent edit are what must survive.
        try await until("the guest's Mac is quiet") { theirs.sync.isShared && theirs.sync.background == nil }
        await theirs.sync.setPaused(true)
        _ = try await issue(guest, "Bo's unsent work")
        await theirs.open(shared).load()
        XCTAssertEqual(theirs.sync.waiting, 1)

        let bo = try XCTUnwrap(sync.status?.members.first { !$0.owner })
        let key = owner.drawer.appendingPathComponent("After Bo.key")
        let failure = try await follow(sync.remove([bo.device], newKey: true), careful(key, sync))
        XCTAssertNil(failure)
        XCTAssertEqual(sync.status?.members.count, 1)
        XCTAssertTrue(FileManager.default.fileExists(atPath: key.path))

        await theirs.sync.setPaused(false)
        try await until("the guest's Mac hears about it") { theirs.sync.problem?.reason == .revoked }
        XCTAssertEqual(theirs.sync.glance.action, .separate)
        let old = theirs.engine.workspace
        let reason = await guest.separate(old)
        XCTAssertNil(reason)
        let own = try XCTUnwrap(guest.workspace)
        XCTAssertNotEqual(own.engine.workspace, old)
        XCTAssertEqual(own.me?.name, "Bo")
        XCTAssertEqual(Set(own.rows.map(\.title)), ["Everyone sees this", "Bo's unsent work"])
        XCTAssertEqual(own.documents.map(\.id), [shared])
        XCTAssertEqual(guest.registrations.map(\.workspace), [own.engine.workspace])
        try await until("the copy is only here") { own.sync.state == .off }

        // Nothing of this keeps Bo from being invited again, next to that copy.
        try await pair(desk, guest, person: nil, name: "Bo")
        XCTAssertEqual(guest.workspace?.engine.workspace, desk.workspace?.engine.workspace)
        XCTAssertEqual(guest.registrations.count, 2)
    }

    func testARecoveryKeyOpensTheEncryptedCopy() async throws {
        let (owner, desk) = try await mac("Desk")
        let (sync, key) = try await share(desk, owner)
        let handle = try XCTUnwrap(sync.status?.handle)

        let (_, fresh) = try await mac("A new Mac")
        var asked = 0
        let failure = try await follow(fresh.recover()) { [relay] run, question in
            switch question {
            case .findKey: return .file(key)
            case .ticket:
                asked += 1
                XCTAssertEqual(run.step, .kit(handle: handle, origin: relay!.origin, generation: 1))
                return .text(try relay!.code("recovery", handle))
            case .recovery(let copy):
                XCTAssertEqual(copy.name, "Core")
                return .yes
            default: return nil
            }
        }
        XCTAssertNil(failure)
        XCTAssertEqual(asked, 1)
        let copy = try XCTUnwrap(fresh.workspace)
        XCTAssertEqual(copy.name, "Core")
        XCTAssertNotEqual(copy.engine.workspace, desk.workspace?.engine.workspace)
        try await until("the copy is only here") { copy.sync.state == .off }
        // The one it came from goes on as before.
        _ = try await issue(desk, "Still syncing")
        try await settled(desk)
        XCTAssertNil(sync.problem)
    }

    func testOfflineEditsWaitAndArriveLater() async throws {
        let (owner, desk) = try await mac("Desk")
        var (sync, _) = try await share(desk, owner)
        try await until("the first check is over") { sync.background == nil && sync.justChecked }

        relay.stop()
        _ = try await issue(desk, "Written without a connection")
        sync.syncNow()
        try await until("the lost connection shows") { sync.problem?.reason == .offline }
        XCTAssertEqual(sync.glance.text, "Connection lost. Edits stay here.")
        XCTAssertEqual(sync.waiting, 1)
        XCTAssertEqual(sync.glance.action, .tryAgain)

        // Quit and open again. The edit still waits, and opening tries once by itself.
        let again = try await relaunch(desk)
        sync = try XCTUnwrap(again.workspace?.sync)
        XCTAssertEqual(again.workspace?.rows.map(\.title), ["Written without a connection"])
        try await until("it tried again") { sync.problem?.reason == .offline }
        XCTAssertNotNil(sync.checked)
        try relay.start()
        sync.reconnected()
        try await until("it arrives") { sync.waiting == 0 && sync.background == nil && sync.problem == nil }

        // While paused only what the person asks for goes out.
        await sync.setPaused(true)
        _ = try await issue(again, "Written while paused")
        sync.focused()
        sync.reconnected()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(sync.background)
        XCTAssertEqual(sync.waiting, 1)
        sync.syncNow()
        try await until("one run while paused") { sync.waiting == 0 && sync.background == nil }
        XCTAssertEqual(sync.status?.paused, true)
        XCTAssertEqual(sync.glance.text, "Sync paused")
    }

    func testAnInterruptedSetUpContinues() async throws {
        let (owner, desk) = try await mac("Desk")
        await desk.create(name: "Core")
        var sync = try XCTUnwrap(desk.workspace?.sync)
        try await until("sync is off") { sync.state == .off }

        // Declining the key keeps and sends nothing.
        let declined = try await follow(sync.turnOn(relay.server, label: "Desk")) { _, _ in nil }
        XCTAssertEqual(declined?.reason, .cancelled)
        XCTAssertEqual(sync.state, .off)

        // Then the key is saved, but the operator isn't there yet.
        let key = owner.drawer.appendingPathComponent("Core.key")
        let careful = careful(key, sync)
        let waiting = try await follow(sync.turnOn(relay.server, label: "Desk")) { run, question in
            question == .ticket ? nil : try careful(run, question)
        }
        XCTAssertNotNil(waiting)
        XCTAssertTrue(sync.isUnfinished)
        let handle = sync.status?.handle

        // Days later only the code is missing.
        let again = try await relaunch(desk)
        sync = try XCTUnwrap(again.workspace?.sync)
        try await until("it knows where it stopped") { sync.isUnfinished }
        XCTAssertEqual(sync.glance.text, "Finish turning on sync")
        var questions = 0
        let failure = try await follow(sync.turnOn(nil, label: "Desk")) { [relay] _, question in
            questions += 1
            guard question == .ticket else { return nil }
            return .text(try relay!.code("ticket", try XCTUnwrap(handle)))
        }
        XCTAssertNil(failure)
        XCTAssertEqual(questions, 1)
        XCTAssertTrue(sync.isShared)
        XCTAssertEqual(sync.status?.handle, handle)

        // Ending it for everyone keeps the issues, and it can start over with a new key.
        let ended = try await follow(sync.end()) { _, _ in nil }
        XCTAssertNil(ended)
        XCTAssertEqual(sync.status?.retired, true)
        XCTAssertEqual(sync.glance.action, .turnOn)
        let next = owner.drawer.appendingPathComponent("Core again.key")
        let restarted = try await follow(sync.turnOn(relay.server, label: "Desk"), self.careful(next, sync))
        XCTAssertNil(restarted)
        XCTAssertTrue(sync.isShared)
        XCTAssertNotEqual(sync.status?.handle, handle)
    }
}

/// The one timing rule both this Mac and the sync crate follow.
final class SyncScheduleTests: XCTestCase {
    func testSharedCases() throws {
        let file = URL(fileURLWithPath: #filePath)
            .appendingPathComponent("../../../../../contracts/sync/triggers.json").standardized
        let shared = try JSONDecoder().decode(Value.self, from: Data(contentsOf: file))
        guard case .array(let cases)? = shared["cases"], !cases.isEmpty else { return XCTFail("No cases") }
        func number(_ value: Value?) -> UInt64? { if case .integer(let n)? = value { UInt64(n) } else { nil } }
        for entry in cases {
            guard case .array(let steps)? = entry["steps"] else { return XCTFail("\(entry)") }
            var schedule = SyncSchedule()
            for step in steps {
                let now = try XCTUnwrap(number(step["at"]))
                if let name = step["signal"]?.string {
                    schedule.signal(try XCTUnwrap(SyncSchedule.Event(rawValue: name), "\(step)"), at: now)
                } else if case .bool(let expected)? = step["begin"] {
                    XCTAssertEqual(schedule.begin(at: now), expected, "\(step)")
                } else if case .bool(let expected)? = step["once"] {
                    XCTAssertEqual(schedule.once(at: now), expected, "\(step)")
                } else if let until = number(step["defer"]) {
                    schedule.hold(until: until)
                } else {
                    XCTAssertEqual(step["finish"], .bool(true), "\(step)")
                    schedule.finish(at: now)
                }
                if let due = step["due"] { XCTAssertEqual(schedule.due, number(due), "\(step)") }
            }
        }
    }
}
