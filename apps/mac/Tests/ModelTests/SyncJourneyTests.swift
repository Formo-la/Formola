import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Journeys through the app's own model with an independent server.
@MainActor
final class SyncJourneyTests: OwnServer {
    func testSelfHostedInvitationLinkAcrossRestarts() async throws {
        let (mac, desk) = try await self.mac("Desk")
        let (_, other) = try await self.mac("Laptop")
        _ = try await create(desk)
        await desk.setMyName("Ada")
        _ = try await issue(desk, "Shared by link")
        _ = try await turnOn(desk, mac)
        try await joinByLink(desk, other, personal: false)
    }

    func testJoinFromAPrivateReplyAfterQuitting() async throws {
        let (mac, desk) = try await self.mac("Desk")
        let (_, other) = try await self.mac("Laptop")
        _ = try await create(desk)
        await desk.setMyName("Ada")
        _ = try await issue(desk, "Local first")
        _ = try await turnOn(desk, mac)
        try await delayedJoin(desk, other, asMe: service != nil)
    }

    func testSyncRunsBesideTheOpenWorkspace() async throws {
        let (desk, app) = try await mac("Desk")
        let sync = try await create(app)
        let workspace = try XCTUnwrap(app.workspace)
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
        document.typing[.body]?.at -= 3_000
        await document.commit(.body, .pause)
        XCTAssertEqual(document.conflicts.count, 1)
        // What they write while that is being saved goes on from it.
        let saving = Task { await document.commit(.body, .blur) }
        try await inTheMiddle(of: document)
        document.body = "From both, and more"
        document.edit(.body)
        await saving.value
        XCTAssertEqual(document.detail?.body, "From both")
        XCTAssertEqual(document.body, "From both, and more")
        XCTAssertTrue(document.conflicts.isEmpty)
        try await until("the rest is saved after a pause") { document.saveState == .saved }
        XCTAssertEqual(document.detail?.body, "From both, and more")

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
        XCTAssertEqual(after.body, "From both, and more")

        // The other device's words arrive while someone here is still writing about the same thing.
        for app in [desk, laptop] { await app.workspace?.sync.setPaused(true) }
        let desks = try XCTUnwrap(desk.workspace).open(written)
        await desks.load()
        let first = try XCTUnwrap(desks.comments.first)
        desks.change(first)
        desks.type("Later on the desk", in: first)
        await desks.save(first)
        try await edit(desk, "issue.update", [
            "issue": .string(written), "expected": .string(try XCTUnwrap(desks.detail).revision),
            "patch": .object(["title": .string("The desk's title"), "body": .string("Later on the desk")])])
        document.title = "The laptop's title"
        document.edit(.title)
        await document.commit(.title, .blur)
        document.body = "Later on the laptop"
        document.edit(.body)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        let again = try XCTUnwrap(document.comments.first)
        document.change(again)
        document.type("Later on the laptop", in: again)
        await document.save(again)
        document.body = "Later on the laptop, still writing"
        document.edit(.body)
        // Keep the draft actively edited while both devices exchange changes.
        // A slow relay must not turn this case into an autosave before arrival.
        document.pausing[.body]?.cancel()
        await document.store()
        document.change(try XCTUnwrap(document.comments.first))
        document.type("Later on the laptop, still writing", in: again)
        for app in [desk, laptop] {
            await app.workspace?.sync.setPaused(false)
            try await settled(app)
        }
        try await until("they are asked what to do with their text") { document.saveState == .stale }
        XCTAssertEqual(document.body, "Later on the laptop, still writing")
        XCTAssertEqual(document.staleFields, [.body])
        let both = try XCTUnwrap(document.conflicts.first { $0.field == "body" })
        XCTAssertEqual(Set(both.versions.map(\.words)), ["Later on the desk", "Later on the laptop"])

        // They pick one of the titles after all. That replaces the one they had begun, and nothing else.
        document.title = "A third title"
        document.edit(.title)
        await document.commit(.title, .pause)
        let titles = try XCTUnwrap(document.conflicts.first { $0.field == "title" })
        let picked = await document.settle(titles, with: .string("The desk's title"))
        XCTAssertTrue(picked)
        XCTAssertEqual(document.title, "The desk's title")
        XCTAssertEqual(document.staleFields, [.body])
        XCTAssertEqual(document.body, "Later on the laptop, still writing")
        await document.keepDraft()
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.body, "Later on the laptop, still writing")
        XCTAssertTrue(document.conflicts.isEmpty)
        try await until("the engine has nothing left of either") { document.kept?.draft?.unsaved.isEmpty != false }

        // The same in their comment. Nobody settles it before they saw what the desk says.
        let disputed = try XCTUnwrap(document.comments.first)
        XCTAssertNotNil(document.latest(disputed))
        await document.save(disputed)
        XCTAssertNotNil(document.commentConflicts[comment])
        await document.keepMine(disputed)
        XCTAssertTrue(document.commentConflicts.isEmpty)
        XCTAssertEqual(document.comments.first?.body, "Later on the laptop, still writing")

        // Both move the issue. The status that shows is one of two, so picking it isn't
        // picking what is set already. The engine says that someone has to look first.
        try await apart(desk, laptop) { app in
            await app.workspace?.setStatus(app === desk ? .progress : .review, for: [written])
        }
        let moved = try XCTUnwrap(theirs.rows.first { $0.issue == written })
        XCTAssertEqual(moved.conflicts, [.string("status")])
        theirs.dismissToast()
        let saved = await theirs.setStatus(try XCTUnwrap(moved.state), for: [written])
        XCTAssertEqual(saved, 0)
        XCTAssertEqual(theirs.toast?.message, Words.needsReview)
    }

    /// Returns while the document waits for the engine to save something.
    private func inTheMiddle(of document: IssueDocument) async throws {
        let end = Date(timeIntervalSinceNow: 10)
        while document.saveState != .saving, Date() < end { await Task.yield() }
        XCTAssertEqual(document.saveState, .saving)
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

    func testAPersonLeavesWithEveryDevice() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, first) = try await mac("Bo's Mac")
        let (_, second) = try await mac("Bo's laptop")
        let (sync, old) = try await share(desk, owner)
        try await pair(desk, first, person: nil, name: "Bo")
        let bo = try XCTUnwrap(first.workspace?.me?.person)
        try await until("the desk sees Bo") { desk.workspace?.people.contains { $0.person == bo } == true }
        try await pair(desk, second, person: bo, name: "Bo")
        XCTAssertEqual(second.workspace?.me?.person, bo)
        let devices = try XCTUnwrap(sync.status?.members.filter { $0.person == bo }.map(\.device))
        XCTAssertEqual(devices.count, 2)

        // Both leave in one change, which asks for one new key.
        let key = owner.drawer.appendingPathComponent("Without Bo.key")
        var asked = 0
        let careful = careful(key, sync)
        let failure = try await follow(sync.remove(devices, newKey: true)) { run, question in
            if question == .saveKey(nil) { asked += 1 }
            return try careful(run, question)
        }
        XCTAssertNil(failure)
        XCTAssertEqual(asked, 1)
        XCTAssertEqual(sync.status?.members.map(\.label), ["Desk"])
        for app in [first, second] {
            app.workspace?.sync.syncNow()
            try await until("this Mac hears about it") { app.workspace?.sync.problem?.reason == .revoked }
        }
        // Who left stays in the list, and the key they may have opens nothing new.
        XCTAssertEqual(desk.workspace?.people.first { $0.person == bo }?.active, false)
        let stale = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(old) : nil }
        XCTAssertNotNil(stale)
        let right = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertNil(right)
    }

    func testQuittingDuringAnInvitationSharesNothing() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Guest's Mac")
        let (_, _) = try await share(desk, owner)
        _ = try await issue(desk, "Still here")
        let run = try XCTUnwrap(desk.workspace?.sync.add(person: nil, name: "Bo"))
        let text = try await invitation(run)
        let again = try await relaunch(desk)
        XCTAssertTrue(run.isOver)

        // The invitation went with the window it was in, and the next one works.
        let late = try await follow(guest.join(text, at: server)) { _, _ in .yes }
        XCTAssertNotNil(late)
        XCTAssertEqual(guest.phase, .firstRun)
        let sync = try XCTUnwrap(again.workspace?.sync)
        try await until("sync goes on") { sync.isShared && sync.background == nil && sync.waiting == 0 }
        XCTAssertEqual(sync.status?.members.count, 1)
        try await pair(again, guest, person: nil, name: "Bo")
        XCTAssertEqual(guest.workspace?.rows.map(\.title), ["Still here"])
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
        var sync = try await create(desk)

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
    func testApprovalBelongsOnlyToThePendingRun() {
        var schedule = SyncSchedule()
        schedule.observe(paused: true, unlinked: false, at: 0)
        schedule.hold(until: 10)
        XCTAssertTrue(schedule.once(at: 1))
        schedule.observe(paused: true, unlinked: false, at: 2)
        XCTAssertNil(schedule.begin(at: 9))
        XCTAssertEqual(schedule.begin(at: 10), .once)
        schedule.finish(at: 11)
        XCTAssertTrue(schedule.once(at: 12))
        schedule.observe(paused: true, unlinked: true, at: 13)
        XCTAssertNil(schedule.begin(at: 14))
        schedule.observe(paused: false, unlinked: false, at: 15)
        XCTAssertEqual(schedule.begin(at: 15), .automatic)
        schedule.finish(at: 16)
        schedule.signal(.commit, at: UInt64.max - 1)
        XCTAssertEqual(schedule.due, UInt64.max)
    }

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
                    XCTAssertEqual(schedule.begin(at: now) != nil, expected, "\(step)")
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
