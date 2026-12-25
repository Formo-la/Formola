import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Journeys with a Formola account, against the service as it is built. GitHub and
/// everyone on it are made up.
@MainActor
final class AccountJourneyTests: Journeys {
    private var cloud: Cloud!

    override var server: SyncServer { cloud.server }
    override var service: SyncServer? { cloud.server }

    override func setUp() async throws {
        guard Mac.tools != nil, let here = Cloud.here else { throw XCTSkip("Run by services/relay/journeys.mjs") }
        cloud = here
    }

    private func someone(_ id: Int, _ name: String) -> Cloud.Someone {
        Cloud.Someone(id: id, login: "octo-\(name.lowercased())", name: "\(name) Example")
    }

    /// They enter the code on GitHub, then look at who this Mac says they are.
    @discardableResult
    @nonobjc private func signIn(_ app: AppModel, as person: Cloud.Someone, agree: Bool = true,
                                 file: StaticString = #filePath, line: UInt = #line,
                                 choose: ([AccountSession]) -> AccountSession? = { _ in nil }) async throws -> SyncFailure? {
        let run = try XCTUnwrap(app.account.signIn(), file: file, line: line)
        var code: String?
        try await until("GitHub has a code", {
            if case .code("https://github.com/login/device", let shown, _) = run.step { code = shown }
            return code != nil || run.isOver
        }, file: file, line: line)
        try await cloud.approve(try XCTUnwrap(code, file: file, line: line), as: person)
        return try await follow(run, file: file, line: line) { _, question in
            switch question {
            case .account(let shown):
                XCTAssertEqual(shown.login, person.login, file: file, line: line)
                XCTAssertEqual(shown.account, String(person.id), file: file, line: line)
                return agree ? .yes : nil
            case .sessions(let all): return choose(all).map { .text($0.id) }
            default: return nil
            }
        }
    }

    private func signIn(_ all: [(AppModel, Cloud.Someone)], file: StaticString = #filePath, line: UInt = #line) async throws {
        let each = all.map { app, person in Task { try await signIn(app, as: person, file: file, line: line) } }
        for one in each {
            let failure = try await one.value
            XCTAssertNil(failure, file: file, line: line)
        }
    }

    private func get(_ app: AppModel, _ issue: String) async throws -> IssueDetail {
        try await XCTUnwrap(app.workspace).engine.call("issue.get", ["issue": .string(issue)])
    }

    /// One issue with its discussion and past, everyone here, and this person's own views.
    private func everything(_ app: AppModel, _ issue: String) async throws -> [Value] {
        let engine = try XCTUnwrap(app.workspace).engine
        var all: [Value] = []
        for method in ["issue.get", "comment.list", "issue.history", "people.list", "view.list"] {
            let about: [String: Value] = method.hasPrefix("people") || method.hasPrefix("view") ? [:] : ["issue": .string(issue)]
            all.append(try await engine.call(method, about))
        }
        return all
    }

    private func ending(_ run: SyncRun?) -> String? { run.flatMap { SyncWords.ending(of: $0, in: "Core") }?.detail }

    func testHostedPersonalAndCollaboratorInvitationLinksAcrossRestarts() async throws {
        for personal in [true, false] {
            let (mac, desk) = try await self.mac("Desk")
            let (_, other) = try await self.mac("Laptop")
            _ = try await create(desk)
            await desk.setMyName("Ada")
            _ = try await issue(desk, "Shared by link")
            let ada = someone(personal ? 7983 : 7984, personal ? "Anna" : "Anita")
            try await signIn([(desk, ada), (other, personal ? ada : someone(7985, "Bea"))])
            _ = try await turnOn(desk, mac)
            await other.account.refresh()
            XCTAssertEqual(other.account.facts?.workspaces?.count, personal ? 1 : 0)
            try await joinByLink(desk, other, personal: personal)
        }
    }

    func testJoinFromAPrivateReplyAfterQuitting() async throws {
        let (mac, desk) = try await self.mac("Desk")
        let (_, other) = try await self.mac("Laptop")
        _ = try await create(desk)
        await desk.setMyName("Ada")
        _ = try await issue(desk, "Local first")
        let ada = someone(7981, "Adele")
        try await signIn(desk, as: ada)
        try await signIn(other, as: ada)
        _ = try await turnOn(desk, mac)
        try await delayedJoin(desk, other, asMe: service != nil)
    }

    func testConnectingAnAccountKeepsEveryoneWhoTheyWere() async throws {
        let ada = someone(7101, "Ada")
        let (owner, desk) = try await mac("Desk")
        // Work comes first. Nothing asked for an account.
        let sync = try await create(desk)
        await desk.setMyName("Ada")
        let workspace = try XCTUnwrap(desk.workspace)
        let me = try XCTUnwrap(workspace.me)
        let first = try await issue(desk, "Written before any account")
        try await edit(desk, "issue.update", ["issue": .string(first), "expected": .string(get(desk, first).revision),
                                              "patch": .object(["assignee": .string(me.person)])])
        try await edit(desk, "comment.create", ["issue": .string(first), "expected": .string(get(desk, first).revision),
                                                "comment": .string(newID()), "body": .string("Mine from the start")])
        await workspace.views.edit { $0.grouping = .priority }
        let view = await workspace.views.saveNew(name: "My work", scope: .personal)
        guard case .saved = view else { return XCTFail("\(view)") }
        let before = try await everything(desk, first)

        await desk.account.refresh()
        XCTAssertNil(desk.account.signedIn)
        XCTAssertEqual(desk.account.facts?.available, true)

        // Whoever GitHub named, this person says it isn't them.
        let refused = try await signIn(desk, as: ada, agree: false)
        XCTAssertEqual(refused?.reason, .cancelled)
        XCTAssertNil(desk.account.identity)

        try await signIn([(desk, ada)])
        XCTAssertEqual(desk.account.signedIn?.login, "octo-ada")
        XCTAssertEqual(desk.account.facts?.workspaces, [])
        XCTAssertTrue(desk.account.hasRoom)
        // GitHub's name for them is an offer. The one they chose stays.
        XCTAssertEqual(desk.account.proposedName, "Ada Example")
        XCTAssertEqual(workspace.me, me)
        XCTAssertEqual(sync.state, .off)
        let signedIn = try await everything(desk, first)
        XCTAssertEqual(signedIn, before)

        _ = try await turnOn(desk, owner)
        let handle = try XCTUnwrap(sync.status?.handle)
        XCTAssertEqual(sync.status?.account, desk.account.signedIn?.id)
        XCTAssertEqual(sync.glance.server, "Formola's server")
        XCTAssertEqual(desk.registrations.map(\.workspace), [workspace.engine.workspace])
        XCTAssertEqual(workspace.me, me)
        let shared = try await everything(desk, first)
        XCTAssertEqual(shared, before)
        await desk.account.refresh()
        XCTAssertEqual(desk.account.facts?.workspaces, [.init(handle: handle, owner: true, devices: 1)])
        XCTAssertEqual(desk.shared[handle]?.workspace, workspace.engine.workspace)
        XCTAssertEqual(desk.elsewhere, 0)

        // The next day it is still signed in, and looks for changes by itself.
        let again = try await relaunch(desk)
        XCTAssertEqual(again.account.signedIn?.login, "octo-ada")
        // Nobody asked yet what else this account has. That isn't none.
        XCTAssertNil(again.elsewhere)
        let resumed = try XCTUnwrap(again.workspace?.sync)
        try await until("it checks by itself") { resumed.justChecked && resumed.background == nil }

        // The account finds the workspace on another Mac. Only the owner opens it there.
        let (_, laptop) = try await mac("Laptop")
        try await signIn([(laptop, ada)])
        XCTAssertEqual(laptop.account.facts?.workspaces?.map(\.handle), [handle])
        XCTAssertNil(laptop.shared[handle])
        XCTAssertEqual(laptop.phase, .firstRun)
        XCTAssertEqual(laptop.elsewhere, 1)
        try await pair(again, laptop, person: me.person, name: "Ada")
        let other = try XCTUnwrap(laptop.workspace)
        XCTAssertEqual(other.people.map(\.person), [me.person])
        XCTAssertEqual(other.me?.name, "Ada")
        let there = try await get(laptop, first)
        XCTAssertEqual(there.assignee, me.person)
        await other.open(first).load()
        let replies: Page<Comment> = try await other.engine.call("comment.list", ["issue": .string(first)])
        XCTAssertEqual(replies.items.map(\.body), ["Mine from the start"])
        try await until("the laptop knows whose it is") { laptop.shared[handle]?.workspace == other.engine.workspace }
        XCTAssertEqual(laptop.elsewhere, 0)
    }

    func testSomeoneElseComesInByTheirAccountCode() async throws {
        let (owner, desk) = try await mac("Desk")
        let (_, guest) = try await mac("Grace's Mac")
        let (_, stranger) = try await mac("Eve's Mac")
        try await signIn([(desk, someone(7111, "Ada")), (guest, someone(7112, "Grace")), (stranger, someone(7113, "Eve"))])
        let (sync, key) = try await share(desk, owner)
        let handle = try XCTUnwrap(sync.status?.handle)
        let shared = try await issue(desk, "Everyone sees this")

        let nobody = sync.add(person: nil, name: "Grace", account: String(repeating: "0", count: 32))
        let unknown = try await follow(nobody) { _, _ in nil }
        XCTAssertEqual(unknown?.reason, .recipient)
        XCTAssertEqual(ending(nobody), "Formola's server doesn't know that account code. Have them sign in, then read you the code again.")

        // Someone else gets hold of the invitation that was made for Grace.
        let code = SyncWords.grouped(try XCTUnwrap(guest.account.signedIn?.id))
        let adding = sync.add(person: nil, name: "Grace", account: code)
        let waiting = Task { try await follow(adding) { _, _ in nil } }
        let text = try await invitation(adding)
        await guest.account.refresh()
        XCTAssertEqual(guest.account.facts?.invitations?.map(\.handle), [handle])
        let trying = stranger.join(text, at: server)
        let refused = try await follow(trying) { _, _ in nil }
        XCTAssertEqual(refused?.reason, .revoked)
        XCTAssertEqual(ending(trying), "The server refused this invitation. It may be used, stopped or too old, or made for another account. Ask for a new one.")
        XCTAssertEqual(stranger.phase, .firstRun)
        adding?.stop()
        let stopped = try await waiting.value
        XCTAssertEqual(stopped?.reason, .cancelled)
        XCTAssertEqual(ending(adding), "Nothing was shared. Start again for a new invitation.")
        XCTAssertEqual(sync.status?.members.count, 1)

        try await pair(desk, guest, person: nil, name: "Grace", account: code)
        let theirs = try XCTUnwrap(guest.workspace)
        XCTAssertEqual(theirs.me?.name, "Grace")
        XCTAssertEqual(theirs.people.count, 2)
        XCTAssertNotEqual(theirs.me?.person, desk.workspace?.me?.person)
        try await until("Grace's Mac is quiet") { theirs.sync.isShared && theirs.sync.background == nil }
        XCTAssertEqual(theirs.sync.status?.account, guest.account.signedIn?.id)
        _ = try await issue(guest, "From Grace")
        try await settled(guest)
        try await settled(desk)
        try await until("the desk shows it") { Set(desk.workspace?.rows.map(\.title) ?? []) == ["Everyone sees this", "From Grace"] }

        // Being removed isn't being signed out. The copy stays Grace's.
        let device = try XCTUnwrap(sync.status?.members.first { !$0.owner }).device
        let next = owner.drawer.appendingPathComponent("After Grace.key")
        let removed = try await follow(sync.remove([device], newKey: true)) { _, question in
            switch question {
            case .findKey: .file(key)
            case .saveKey(nil): .file(next)
            case .saveKey: .yes
            default: nil
            }
        }
        XCTAssertNil(removed)
        theirs.sync.syncNow()
        try await until("Grace's Mac hears about it") { theirs.sync.problem?.reason == .revoked }
        XCTAssertFalse(theirs.sync.needsSignIn)
        XCTAssertEqual(theirs.sync.glance.action, .separate)
        XCTAssertNotNil(guest.account.signedIn)
        let reason = await guest.separate(theirs.engine.workspace)
        XCTAssertNil(reason)
        XCTAssertEqual(guest.workspace?.me?.name, "Grace")
        XCTAssertEqual(Set(guest.workspace?.rows.map(\.title) ?? []), ["Everyone sees this", "From Grace"])
        let kept = try await get(guest, shared)
        XCTAssertEqual(kept.title, "Everyone sees this")
        await guest.account.refresh()
        XCTAssertEqual(guest.account.facts?.workspaces, [])
    }

    func testSigningOutWaitsForTheSameAccount() async throws {
        let (ada, eve) = (someone(7121, "Ada"), someone(7122, "Eve"))
        let (owner, desk) = try await mac("Desk")
        let (_, other) = try await mac("Another Mac")
        try await signIn([(desk, ada), (other, ada)])
        let (sync, _) = try await share(desk, owner)
        try await until("the first check is over") { sync.background == nil }
        XCTAssertFalse(desk.waitsForAccount)

        let confirmed = await desk.signOut()
        XCTAssertEqual(confirmed, true)
        XCTAssertTrue(sync.needsSignIn)
        // Signing in sends what waits here, so nobody is told that it sends nothing.
        XCTAssertTrue(desk.waitsForAccount)
        XCTAssertFalse(sync.isConnected)
        XCTAssertEqual(sync.glance.text, "Signed out. Edits stay here.")
        XCTAssertEqual(sync.glance.action, .signIn)
        _ = try await issue(desk, "Written while signed out")
        XCTAssertEqual(sync.waiting, 1)
        sync.focused()
        sync.syncNow()
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNil(sync.background)

        // Someone else's account gets nothing that belongs to Ada's.
        try await signIn([(desk, eve)])
        XCTAssertEqual(sync.otherAccount?.login, "octo-eve")
        XCTAssertEqual(sync.glance.text, "Another account is signed in")
        XCTAssertEqual(desk.account.facts?.workspaces, [])
        XCTAssertEqual(sync.waiting, 1)
        XCTAssertNil(sync.background)

        try await signIn([(desk, ada)])
        try await until("it goes on by itself") { sync.waiting == 0 && sync.background == nil && sync.problem == nil }

        // Ada ends this Mac's session from the other one.
        await other.account.refresh()
        let here = try XCTUnwrap(other.account.facts?.sessions?.first { $0.current != true })
        await other.account.end(here)
        XCTAssertEqual(other.account.facts?.sessions?.count, 1)
        _ = try await issue(desk, "Written after that")
        try await until("the desk learns it") { desk.account.hasEnded }
        try await until("the run is over") { sync.background == nil }
        XCTAssertNil(desk.account.signedIn)
        XCTAssertEqual(sync.glance.text, "Signed out. Edits stay here.")
        XCTAssertEqual(sync.waiting, 1)
        try await signIn([(desk, ada)])
        try await until("nothing was lost") { sync.waiting == 0 && sync.background == nil }
        XCTAssertEqual(Set(desk.workspace?.rows.map(\.title) ?? []), ["Written while signed out", "Written after that"])
        let phone = other.account.facts?.workspaces?.count
        XCTAssertEqual(phone, 1)
    }

    func testARecoveryKeyOpensOnlyForItsOwner() async throws {
        let (ada, eve) = (someone(7131, "Ada"), someone(7132, "Eve"))
        let (owner, desk) = try await mac("Desk")
        let (fresh, next) = try await mac("A new Mac")
        let (_, finder) = try await mac("Eve's Mac")
        try await signIn([(desk, ada), (finder, eve)])
        _ = try await create(desk)
        _ = try await issue(desk, "In the encrypted copy")
        let key = try await turnOn(desk, owner)
        let me = desk.workspace?.me?.person

        // Formola's server wants its owner to sign in. There is no code to ask for.
        var place: String?
        let selected = next.recover()
        let early = try await follow(selected) { run, question in
            if question == .ticket {
                place = run.origin
                XCTAssertTrue(run.hosted)
            }
            return question == .findKey ? .file(key) : nil
        }
        XCTAssertEqual(early?.reason, .cancelled)
        XCTAssertEqual(place, server.origin)

        let found = finder.recover()
        let refused = try await follow(found) { _, question in question == .findKey ? .file(key) : nil }
        XCTAssertEqual(refused?.reason, .revoked)
        XCTAssertEqual(ending(found)?.hasPrefix("Either another account owns the workspace this key is for,"), true)
        XCTAssertEqual(finder.phase, .firstRun)

        try await signIn([(next, ada)])
        let failure = try await follow(next.recover(reusing: selected)) { _, question in
            switch question {
            case .recovery(let copy):
                XCTAssertEqual(copy.name, "Core")
                return .yes
            default: return nil
            }
        }
        XCTAssertNil(failure)
        let copy = try XCTUnwrap(next.workspace)
        XCTAssertEqual(copy.me?.person, me)
        XCTAssertNotEqual(copy.engine.workspace, desk.workspace?.engine.workspace)
        XCTAssertEqual(copy.rows.map(\.title), ["In the encrypted copy"])
        try await until("the copy is only here") { copy.sync.state == .off }

        // It can sync again next to the first. A third is one too many, and says so.
        await next.account.refresh()
        XCTAssertFalse(next.account.ownsItsShare)
        _ = try await turnOn(next, fresh)
        await next.account.refresh()
        XCTAssertEqual(next.account.facts?.workspaces?.filter(\.owner).count, 2)
        XCTAssertTrue(next.account.ownsItsShare)
        let third = try await create(next, name: "Third")
        let extra = third.turnOn(server, label: "A new Mac")
        let full = try await follow(extra) { _, _ in nil }
        XCTAssertEqual(full?.reason, .limit)
        XCTAssertEqual(ending(extra)?.hasPrefix("Formola's server has no free place."), true)
        XCTAssertEqual(third.state, .off)
    }

    /// Turning sync on stops once the key is saved, because this Mac's session ends elsewhere.
    private func interrupt(_ desk: AppModel, _ sync: SyncModel, _ key: URL, as someone: Cloud.Someone) async throws {
        let (_, other) = try await mac("Another Mac")
        try await signIn([(desk, someone), (other, someone)])
        let run = try XCTUnwrap(sync.turnOn(server, label: "Desk"))
        try await until("there is a key to save") { run.isAsking && run.question == .saveKey(nil) }
        run.answer(.file(key))
        try await until("it is saved") { if case .saveKey(.some)? = run.question { run.isAsking } else { false } }
        await other.account.refresh()
        await other.account.end(try XCTUnwrap(other.account.facts?.sessions?.first { $0.current != true }))
        let failure = try await follow(run, careful(key, sync))
        XCTAssertEqual(failure?.reason, .authentication)
        XCTAssertEqual(ending(run), "Your sign-in on this Mac ended, so nothing was done. Sign in again, then go on.")
        XCTAssertTrue(sync.isUnfinished)
        XCTAssertTrue(sync.needsSignIn)
        try await signIn([(desk, someone)])
        XCTAssertFalse(sync.needsSignIn)
    }

    func testAnInterruptedSetUpWaitsForItsAccount() async throws {
        let (owner, desk) = try await mac("Desk")
        let sync = try await create(desk)
        try await interrupt(desk, sync, owner.drawer.appendingPathComponent("Core.key"), as: someone(7141, "Ada"))

        // After signing in only the sending is left. Nobody asks for the key again.
        let handle = sync.status?.handle
        let done = try await follow(sync.turnOn(nil, label: "Desk")) { _, _ in nil }
        XCTAssertNil(done)
        XCTAssertTrue(sync.isShared)
        XCTAssertEqual(sync.status?.handle, handle)
    }

    func testStartingOverLeavesNothingBehind() async throws {
        let (owner, desk) = try await mac("Desk")
        let sync = try await create(desk)
        let lost = owner.drawer.appendingPathComponent("Lost.key")
        try await interrupt(desk, sync, lost, as: someone(7171, "Ada"))
        let first = sync.status?.handle

        // They can't find that key any more. A new one makes a new group.
        let key = owner.drawer.appendingPathComponent("Core.key")
        let done = try await follow(sync.turnOn(server, label: "Desk", again: true), careful(key, sync))
        XCTAssertNil(done)
        XCTAssertTrue(sync.isShared)
        XCTAssertNotEqual(sync.status?.handle, first)
        let wrong = try await follow(sync.checkKey()) { _, question in question == .findKey ? .file(lost) : nil }
        XCTAssertNotNil(wrong)
        await desk.account.refresh()
        XCTAssertEqual(desk.account.facts?.workspaces?.count, 1)

        // The set-up that was given up takes no place from the next workspace.
        _ = try await create(desk, name: "Second")
        _ = try await turnOn(desk, owner)
        await desk.account.refresh()
        XCTAssertEqual(desk.account.facts?.workspaces?.count, 2)
        XCTAssertTrue(desk.account.ownsItsShare)
        XCTAssertFalse(desk.account.hasRoom)
    }

    func testClosingAnAccountLeavesEverythingHere() async throws {
        let ada = someone(7151, "Ada")
        let (owner, desk) = try await mac("Desk")
        try await signIn([(desk, ada)])
        let (sync, _) = try await share(desk, owner)
        _ = try await issue(desk, "Still here afterwards")
        let early = await desk.account.close()
        XCTAssertEqual(early.map(SyncWords.closure), "You still own a workspace on Formola's server. Turn off sync there first, on the Mac that turned it on. Every device keeps its copy. If that Mac is lost, this account can't be closed yet.")
        XCTAssertNotNil(desk.account.signedIn)

        let off = try await follow(sync.end()) { _, _ in nil }
        XCTAssertNil(off)
        let closed = await desk.account.close()
        XCTAssertEqual(closed?.closed, true)
        XCTAssertNil(desk.account.identity)
        XCTAssertNil(desk.account.facts)
        XCTAssertEqual(desk.workspace?.rows.map(\.title), ["Still here afterwards"])
        XCTAssertEqual(sync.glance.action, .turnOn)

        let soon = desk.account
        let refused = try await signIn(desk, as: ada)
        XCTAssertEqual(refused?.reason, .conflict)
        XCTAssertEqual(ending(soon.run), "This account was closed, and the server is still erasing what it had. That can take a few days. Sign in again after that.")
    }

    func testAWorkspaceMovesToAServerOfTheirOwn() async throws {
        let folder = try privateFolder()
        defer { try? FileManager.default.removeItem(at: folder) }
        let relay = try Relay(path: try XCTUnwrap(Mac.tools).relay, in: folder)
        defer { relay.stop() }
        let (owner, desk) = try await mac("Desk")
        try await signIn([(desk, someone(7181, "Ada"))])
        let (sync, _) = try await share(desk, owner)
        let first = sync.status?.handle
        _ = try await issue(desk, "Goes with it")
        await desk.account.refresh()
        XCTAssertEqual(desk.account.facts?.workspaces?.map(\.handle), [try XCTUnwrap(first)])
        let off = try await follow(sync.end()) { _, _ in nil }
        XCTAssertNil(off)
        // It ended here, so it isn't on some other Mac and waits for nobody.
        XCTAssertEqual(desk.elsewhere, 0)
        XCTAssertFalse(desk.waitsForAccount)

        // Something else pasted by mistake, then a code this server never gave.
        var problems: [SyncFailure.Reason?] = []
        let key = owner.drawer.appendingPathComponent("Own.key")
        let done = try await follow(sync.turnOn(relay.server, label: "Desk", again: true)) { run, question in
            switch question {
            case .saveKey(nil): return .file(key)
            case .saveKey: return .yes
            case .ticket:
                problems.append(run.problem?.reason)
                switch problems.count {
                case 1: return .text("https://sync.example.com")
                case 2: return .text(String(repeating: "0", count: 64))
                default: return .text(try relay.code("ticket", try XCTUnwrap(sync.status?.handle)))
                }
            default: return nil
            }
        }
        XCTAssertNil(done)
        XCTAssertEqual(problems, [nil, .invalid, .authentication])
        XCTAssertTrue(sync.isShared)
        XCTAssertNotEqual(sync.status?.handle, first)
        XCTAssertEqual(sync.status?.origin, relay.origin)

        // It needs no account from then on.
        let told = await desk.account.signOut()
        XCTAssertEqual(told, true)
        XCTAssertFalse(sync.needsSignIn)
        _ = try await issue(desk, "Written afterwards")
        try await settled(desk)
        XCTAssertEqual(sync.glance.text, "Synced · just now")
        XCTAssertEqual(Set(desk.workspace?.rows.map(\.title) ?? []), ["Goes with it", "Written afterwards"])
    }

    func testQuittingDuringASignInSignsNobodyIn() async throws {
        let ada = someone(7191, "Ada")
        let (_, desk) = try await mac("Desk")
        let run = try XCTUnwrap(desk.account.signIn())
        var code: String?
        try await until("GitHub has a code") {
            if case .code(_, let shown, _) = run.step { code = shown }
            return code != nil || run.isOver
        }
        let began = Date()
        let again = try await relaunch(desk)
        XCTAssertLessThan(Date().timeIntervalSince(began), 8)
        XCTAssertTrue(run.isOver)

        // Whoever enters that code now lets nobody in.
        try await cloud.approve(try XCTUnwrap(code), as: ada)
        try await until("the account is read") { again.account.isRead }
        XCTAssertNil(again.account.signedIn)
        XCTAssertNil(again.account.run)
        try await signIn([(again, ada)])
        XCTAssertEqual(again.account.facts?.sessions?.count, 1)
    }

    func testAFullAccountAsksWhichSessionGivesWay() async throws {
        let ada = someone(7161, "Ada")
        var macs: [AppModel] = []
        for number in 1...9 { macs.append(try await mac("Mac \(number)").1) }
        try await signIn(macs[0..<4].map { ($0, ada) })
        try await signIn(macs[4..<8].map { ($0, ada) })
        let last = macs[8]
        // Closing the question signs nobody in and nobody out.
        let kept = try await signIn(last, as: ada)
        XCTAssertEqual(kept?.reason, .cancelled)
        XCTAssertNil(last.account.identity)
        await macs[2].account.refresh()
        let gives = try XCTUnwrap(macs[2].account.facts?.sessions?.first { $0.current == true })
        let failure = try await signIn(last, as: ada) { all in
            XCTAssertEqual(all.count, 8)
            return all.first { $0.id == gives.id }
        }
        XCTAssertNil(failure)
        XCTAssertEqual(last.account.facts?.sessions?.count, 8)
        await macs[2].account.refresh()
        XCTAssertTrue(macs[2].account.hasEnded)
        await macs[3].account.refresh()
        XCTAssertFalse(macs[3].account.hasEnded)
    }
}
