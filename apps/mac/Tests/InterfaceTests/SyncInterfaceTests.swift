import AppKit
import CoreImage
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Starts neither a relay nor an account service for this installation.
@MainActor
final class LocalWindowJourneyTests: WindowJourneys {
    func testCreateAndReturnWithoutAnAccountOrServer() async throws {
        let local = try await desk("Offline Mac", service: nil)
        XCTAssertNil(local.app.account.server)
        XCTAssertEqual(local.app.phase, .firstRun)
        let profile = local.app.profile
        let window = try await open(RootView(app: local.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "202-local-start")
        try await says(window, "No account needed")
        try await fill(window, "Workspace name", "Field notes")
        try await activate(window, "New workspace")
        try await says(window, "New issue")
        try await activate(window, "New issue")
        try await fill(window, "New issue title", "Measure the quiet room")
        await proceed(window)
        let saved = await wait(10) { local.app.workspace?.rows.first?.title == "Measure the quiet room" }
        XCTAssertTrue(saved)
        let workspace = try XCTUnwrap(local.app.workspace)
        let person = workspace.engine.person
        let identifier = workspace.engine.workspace
        let issue = try XCTUnwrap(workspace.rows.first?.issue)
        XCTAssertEqual(workspace.sync.state, .off)
        XCTAssertNil(local.app.account.signedIn)
        await escape(window)
        try await take(window, "203-local-issue")
        await shut(window)
        await local.relaunch()

        let back = try await open(RootView(app: local.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "204-local-return")
        try await says(back, "Measure the quiet room")
        let reopened = try XCTUnwrap(local.app.workspace)
        XCTAssertEqual(local.app.profile, profile)
        XCTAssertEqual(reopened.engine.person, person)
        XCTAssertEqual(reopened.engine.workspace, identifier)
        XCTAssertEqual(reopened.name, "Field notes")
        XCTAssertEqual(reopened.rows.map(\.issue), [issue])
        XCTAssertEqual(reopened.sync.state, .off)
        XCTAssertNil(local.app.account.signedIn)
    }
}

/// The windows people see while a workspace reaches more Macs through their own server.
@MainActor
final class SyncInterfaceTests: WindowJourneys {
    private var relay: Relay!

    override func setUp() async throws {
        try await super.setUp()
        relay = try Relay(path: XCTUnwrap(Mac.tools).relay, in: folder)
    }

    override func tearDown() async throws {
        try await super.tearDown()
        relay?.stop()
    }

    private func desk(_ name: String) async throws -> Desk { try await desk(name, service: nil) }

    /// Sync turned on through its own window, with the keyboard and the names of its controls,
    /// by someone who used this server before.
    private func share(_ desk: Desk) async throws -> (window: NSWindow, ui: SyncUI, key: URL) {
        desk.app.introduction.update { $0.server = relay.origin }
        let sync = try XCTUnwrap(desk.app.workspace?.sync)
        let (window, ui) = try await openSync(desk)
        // Formola's own server stays in sight and says why it isn't an answer here.
        try await says(window, "This build isn't connected to it")
        // Checking the address comes before anything else is sent there.
        await proceed(window)
        XCTAssertNil(sync.run)
        try await says(window, "Formola's sync runs here")
        try await take(window, "82-sync-server-checked")
        await proceed(window)
        let run = try XCTUnwrap(sync.run)
        let key = try await saveKey(desk, window, run)

        await isAsked(run) { $0 == .ticket }
        try await take(window, "85-sync-operator-code")
        await type(window, try relay.code("ticket", XCTUnwrap(sync.status?.handle)))
        await proceed(window)
        let shared = await wait(20) { sync.isShared && run.isOver && sync.background == nil }
        XCTAssertTrue(shared, String(describing: run.outcome))
        try await says(window, "Synced")
        try await take(window, "86-sync-on")
        return (window, ui, key)
    }

    /// The same for a new workspace, without looking at it.
    private func turnOn(_ desk: Desk, at server: SyncServer) async throws -> SyncModel {
        await desk.app.create(name: "Core")
        let sync = try XCTUnwrap(desk.app.workspace?.sync)
        _ = await wait(10) { sync.state == .off }
        let run = try XCTUnwrap(sync.turnOn(server, label: desk.app.deviceName))
        await isAsked(run, isKey)
        run.answer(.file(desk.mac.drawer.appendingPathComponent("Core.key")))
        await isAsked(run) { !isKey($0) }
        run.answer(.yes)
        await isAsked(run) { $0 == .ticket }
        run.answer(.text(try relay.code("ticket", XCTUnwrap(sync.status?.handle))))
        let on = await wait(20) { sync.isShared && run.isOver && sync.background == nil }
        XCTAssertTrue(on, String(describing: run.outcome))
        return sync
    }

    /// One Mac lets another in, again without looking. `person` is nil for someone new.
    private func pair(_ owner: Desk, _ guest: Desk, person: String?, name: String, at server: SyncServer) async throws {
        let sync = try XCTUnwrap(owner.app.workspace?.sync)
        let adding = try XCTUnwrap(sync.add(person: person, name: name))
        let text = try await invitation(adding).text
        let joining = try XCTUnwrap(guest.app.join(text, at: server))
        await isAsked(joining, isWords)
        await isAsked(adding, isWords)
        for run in [joining, adding] { run.answer(.yes) }
        let both = await wait(30) { joining.isOver && adding.isOver }
        XCTAssertTrue(both)
        XCTAssertEqual([joining.outcome, adding.outcome], [.done, .done])
        sync.dismiss(adding)
        guest.app.dismissArrival(joining)
        let quiet = await wait(20) { guest.app.workspace?.sync.isShared == true && guest.app.workspace?.sync.background == nil }
        XCTAssertTrue(quiet)
    }

    /// The page that manages sync, in a window of its own.
    private func manage(_ desk: Desk, _ name: String, size: CGSize = WindowSize.sync) async throws -> NSWindow {
        let ui = SyncUI()
        return try await open(SyncWindow(app: desk.app, ui: ui).environment(ui), size, name)
    }

    /// Formola's server can be full, and an account can have its share there. The page says
    /// which it is and goes on with the other answer.
    func testNoRoomOnFormolasServer() async throws {
        // Nobody answers there, so what the service said last stands.
        let desk = try await desk("Desk", service: .hosted(accounts: "http://127.0.0.1:9", relay: "http://127.0.0.1:9"))
        await desk.app.create(name: "Core")
        let (window, _) = try await openSync(desk)
        try await says(window, "The first time, that creates your account")
        func facts(_ said: String) throws -> AccountFacts { try JSONDecoder().decode(AccountFacts.self, from: Data(said.utf8)) }
        desk.app.account.facts = try facts(#"{"available":false}"#)
        try await says(window, "It has no room for more workspaces right now")
        try await says(window, "The server's address")
        try await take(window, "215-no-room")
        desk.app.account.facts = try facts(#"{"available":true,"workspaces":[{"handle":"a","owner":true,"devices":1},{"handle":"b","owner":true,"devices":2}]}"#)
        try await says(window, "Your account already has the two workspaces it can have there")
        try await take(window, "216-share-taken")
        XCTAssertFalse(desk.app.account.hasRoom)
    }

    func testSelfHostedInvitationLinkAfterQuitting() async throws {
        let owner = try await desk("Desk")
        _ = try await turnOn(owner, at: relay.server)
        await owner.app.setMyName("Ada")
        _ = try await issue(owner.app, "For Bea")
        let window = try await manage(owner, "189-owner-start")
        let guest = try await desk("Laptop")
        try await openInvitation(from: window, owner: owner, guest: guest)
    }

    func testJoinFromADeviceRequestAndPrivateReply() async throws {
        let owner = try await desk("Desk")
        _ = try await turnOn(owner, at: relay.server)
        await owner.app.setMyName("Ada")
        _ = try await issue(owner.app, "On the second device")
        let guest = try await desk("Laptop")
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "180-join-request")
        try await activate(join, "Other ways to pair")
        try await activate(join, "Copy device request")
        let window = try await manage(owner, "181-invite-owner")
        let original = try XCTUnwrap(owner.app.workspace?.me?.person)
        try await finishInvitation(from: join, guest: guest, through: window, owner: owner, teammate: nil)
        XCTAssertEqual(guest.app.workspace?.me?.person, original)
        XCTAssertEqual(guest.app.workspace?.rows.first?.title, "On the second device")
    }

    func testSettingUpInvitingAndJoining() async throws {
        let owner = try await desk("Desk")
        await owner.app.create(name: "Core")
        let first = try await issue(owner.app, "Shared from the start")
        let (window, ui, _) = try await share(owner)
        let sync = try XCTUnwrap(owner.app.workspace?.sync)
        await owner.app.setMyName("Ada")

        // Another device of the same person.
        try await activate(window, "Add a device")
        try await activate(window, "Other ways to pair")
        try await activate(window, "Pair live instead")
        try await activate(window, "Make invitation")
        _ = await wait(10) { sync.run != nil }
        let adding = try XCTUnwrap(sync.run)
        let invited = try await invitation(adding)
        // A typed code needs the address too, and this is where someone finds it.
        try await says(window, "server's address: \(relay.origin)")
        try await take(window, "87-sync-invitation")

        let guest = try await desk("Laptop")
        _ = try await open(RootView(app: guest.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "88-first-run-join")
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "89-join")
        await type(join, invited.text)
        await proceed(join)
        try await says(join, relay.origin)
        try await take(join, "90-join-server")
        XCTAssertNil(guest.app.arrival, "Nothing is sent before the address was shown")
        await proceed(join)
        try await agree((window, adding), (join, XCTUnwrap(guest.app.arrival)))
        try await take(window, "93-sync-added")
        try await take(join, "94-join-done")
        await proceed(window)
        _ = await wait(10) { sync.background == nil }
        try await says(window, "Laptop")
        try await take(window, "95-sync-two-devices")
        try await activate(window, "Pause sync")
        try await says(window, "Sync paused")
        try await activate(window, "Pause sync")
        try await says(window, "Synced")

        // The list says where its edits are, and more when asked.
        let other = try XCTUnwrap(guest.app.workspace)
        _ = await wait(20) { other.sync.isShared && other.sync.background == nil }
        _ = try await open(RootView(app: guest.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "96-list-synced")
        _ = try await open(SyncPopover(workspace: other, open: { _ in }, close: {}), CGSize(width: 290, height: 300), "97-sync-popover")
        try await conflict(owner.app, guest.app, first)
        try await settings(owner.app, ui)
    }

    /// Both rename one issue while they can't hear each other. One of them chooses.
    private func conflict(_ desk: AppModel, _ laptop: AppModel, _ issue: String) async throws {
        for app in [desk, laptop] { await app.workspace?.sync.setPaused(true) }
        for (app, title) in [(desk, "Offline edits vanish after a restart"), (laptop, "Edits made offline are lost on restart")] {
            let document = try XCTUnwrap(app.workspace).open(issue)
            await document.load()
            document.title = title
            document.edit(.title)
            await document.commit(.title, .enter)
        }
        for app in [desk, laptop] {
            let sync = try XCTUnwrap(app.workspace?.sync)
            await sync.setPaused(false)
            sync.syncNow()
            let sent = await wait(20) { sync.waiting == 0 && sync.background == nil }
            XCTAssertTrue(sent)
        }
        let workspace = try XCTUnwrap(laptop.workspace)
        let document = try XCTUnwrap(workspace.documents.first)
        let both = await wait(10) { document.conflicts.count == 1 }
        XCTAssertTrue(both)
        let window = try await open(IssueWindow(app: laptop, ui: ListUI()).environment(SyncUI()), WindowSize.issue, "98-issue-conflict")
        try await activate(window, "Keep this title")
        let kept = await wait(10) { document.conflicts.isEmpty }
        XCTAssertTrue(kept)
        await settle(0.4)
        try await take(window, "99-issue-kept")
        try await show(RootView(app: desk, ui: ListUI()).environment(SyncUI()), WindowSize.list, "100-list-light", scheme: .light)
    }

    private func settings(_ app: AppModel, _ ui: SyncUI) async throws {
        let tall = CGSize(width: 520, height: 1000)
        let window = try await open(AccountPane(app: app).environment(ui), tall, "101-account")
        try await says(window, "No account needed")
        // A name and a color are all others see of someone. Only they change them.
        try await fill(window, "Your name", "Ada Tester")
        await proceed(window)
        try await activate(window, "Blue")
        let changed = await wait(5) { app.workspace?.me.map { $0.name == "Ada Tester" && $0.color == "blue" } == true }
        XCTAssertTrue(changed, String(describing: app.workspace?.me))
        await settle(0.3)
        try await take(window, "102-profile")
        try await activate(window, "Manage people")
        try await take(window, "103-people")
        try await show(AccountPane(app: app).environment(ui), tall, "104-account-light", scheme: .light)
        let privacy = try await open(PrivacyPane(app: app), CGSize(width: 520, height: 420), "105-privacy")
        try await says(privacy, "The key you saved opens the last encrypted copy")
        try await says(privacy, "Desk and Laptop.")
    }

    func testAddingRemovingAndRecovering() async throws {
        let owner = try await desk("Desk")
        await owner.app.create(name: "Core")
        _ = try await issue(owner.app, "Kept in the encrypted copy")
        let (window, ui, key) = try await share(owner)
        let sync = try XCTUnwrap(owner.app.workspace?.sync)

        // Someone new. Both need a name first.
        try await activate(window, "Add a person")
        try await take(window, "110-add-person")
        try await fill(window, "Your name", "Ada")
        try await fill(window, "Their name", "Grace")
        try await take(window, "111-add-person-named")
        try await activate(window, "Other ways to pair")
        try await activate(window, "Pair live instead")
        try await activate(window, "Make invitation")
        let started = await wait(10) { sync.run != nil }
        XCTAssertTrue(started)
        let adding = try XCTUnwrap(sync.run)
        let invited = try await invitation(adding)
        try await take(window, "112-person-invitation")
        let guest = try await desk("Grace's Mac")
        // A typed code names no server, so the person confirms its address too.
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "89-join")
        await type(join, SyncWords.grouped(invited.code))
        await proceed(join)
        try await fill(join, "The server's address", relay.origin)
        try await take(join, "113-join-typed-server")
        await proceed(join)
        try await says(join, "This Mac talks to it when you continue")
        await proceed(join)
        try await agree((window, adding), (join, XCTUnwrap(guest.app.arrival)))
        try await take(window, "114-person-added")
        await proceed(window)

        // Removing them is asked about where it is done, and followed in the sync window.
        let pane = try await open(AccountPane(app: owner.app).environment(ui), CGSize(width: 520, height: 900), "115-account")
        try await activate(pane, "Manage people")
        _ = await wait(10) { sync.background == nil }
        try await activate(pane, "Remove Grace")
        try await take(pane, "116-remove-person")
        // Escape says no to the question. The page it is on stays.
        await escape(pane)
        try await hides(pane, "Remove Grace?")
        try await activate(pane, "Remove Grace")
        try await activate(pane, "Remove person")
        let removing = sync.run
        let removed = await wait(30) { removing?.isOver == true }
        XCTAssertTrue(removed)
        XCTAssertEqual(removing?.purpose, .remove)
        XCTAssertEqual(removing?.outcome, .done)
        await settle(0.4)
        try await take(window, "117-removed")
        await proceed(window)
        let theirs = try XCTUnwrap(guest.app.workspace)
        theirs.sync.syncNow()
        let told = await wait(20) { theirs.sync.problem?.reason == .revoked }
        XCTAssertTrue(told)
        try await leave(guest)

        // Every device is gone. The key opens the encrypted copy on a new one.
        let new = try await desk("New Mac")
        let recover = try await open(JoinWindow(app: new.app), WindowSize.join, "119-join-empty")
        try await activate(recover, "Lost every device? Recover with your recovery key")
        let run = try XCTUnwrap(new.app.arrival)
        await isAsked(run) { $0 == .findKey }
        try await take(recover, "120-recover-key")
        run.answer(.file(key))
        await isAsked(run) { $0 == .ticket }
        try await take(recover, "121-recover-code")
        await type(recover, try relay.code("recovery", XCTUnwrap(sync.status?.handle)))
        await proceed(recover)
        await isAsked(run) { if case .recovery = $0 { true } else { false } }
        try await take(recover, "122-recover-copy")
        await proceed(recover)
        let opened = await wait(30) { run.isOver }
        XCTAssertTrue(opened)
        XCTAssertEqual(run.outcome, .done)
        XCTAssertEqual(new.app.workspace?.rows.map(\.title), ["Kept in the encrypted copy"])
        try await take(recover, "123-recovered")
    }

    /// What someone removed can do: go on alone with everything their Mac has.
    private func leave(_ guest: Desk) async throws {
        let old = try XCTUnwrap(guest.app.workspace)
        let window = try await manage(guest, "118-sync-removed")
        try await hides(window, "Pause sync")
        try await activate(window, "Keep as my own")
        try await says(window, "Everything here stays, sent or not.")
        try await take(window, "124-leave")
        await escape(window)
        try await hides(window, "Keep your own copy of Core?")

        // Something else still has the workspace open, so nothing can happen yet.
        try await activate(window, "Keep as my own")
        let other = try guest.mac.open(old.engine.workspace)
        try await activate(window, "Keep my own copy")
        try await says(window, "Core is still open somewhere else")
        try await take(window, "125-leave-failed")
        other.close()
        try await activate(window, "Keep my own copy")
        let own = await wait(20) { guest.app.workspace?.sync.state == .off }
        XCTAssertTrue(own)
        XCTAssertNotEqual(guest.app.workspace?.engine.workspace, old.engine.workspace)
        XCTAssertEqual(guest.app.workspace?.rows.map(\.title), ["Kept in the encrypted copy"])
        try await says(window, "Use Core on more than one device")
        _ = try await open(RootView(app: guest.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "126-on-its-own")
    }

    /// One of them sees other words. Both windows say what that means.
    func testTheSixWordsDiffer() async throws {
        let owner = try await desk("Desk"), guest = try await desk("Laptop")
        let sync = try await turnOn(owner, at: relay.server)
        let window = try await manage(owner, "130-sync-manage")
        try await activate(window, "Add a device")
        try await activate(window, "Other ways to pair")
        try await activate(window, "Pair live instead")
        try await activate(window, "Make invitation")
        _ = await wait(10) { sync.run != nil }
        let adding = try XCTUnwrap(sync.run)
        let first = try await invitation(adding)
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "89-join")
        await type(join, first.text)
        await proceed(join)
        try await says(join, relay.origin)
        await proceed(join)
        let joining = try XCTUnwrap(guest.app.arrival)
        await isAsked(joining, isWords)
        await isAsked(adding, isWords)
        for side in [join, window] { try await activate(side, "They don't match") }
        try await says(join, "This Mac got no issues.")
        await hears("This Mac didn't join. This Mac got no issues.")
        try await take(join, "131-join-declined")
        try await says(window, "Nothing was shared.")
        await hears("No device was added. Nothing was shared. Start again for a new invitation.")
        try await take(window, "132-sync-declined")
        XCTAssertEqual(guest.app.phase, .firstRun)

        // Another try starts from here. Closing the window takes that invitation back.
        try await activate(window, "Start again")
        let again = try XCTUnwrap(sync.run)
        let second = try await invitation(again)
        XCTAssertNotEqual(second.code, first.code)
        await shut(window)
        let gone = await wait(10) { again.isOver && sync.run == nil }
        XCTAssertTrue(gone)
        let later = try await manage(owner, "133-sync-reopened")
        try await says(later, "Synced")
        try await says(later, "DEVICES · 1 OF 8")
    }

    /// The server never hears of a removal. The window says so until it has.
    func testARemovalThatGotCutOff() async throws {
        let way = try Way(to: relay.port)
        let owner = try await desk("Desk"), guest = try await desk("Laptop")
        let sync = try await turnOn(owner, at: way.server)
        let me = try XCTUnwrap(owner.app.workspace?.me)
        try await pair(owner, guest, person: me.person, name: me.name, at: way.server)
        _ = await wait(10) { sync.background == nil }

        // The window is as low as it gets, so a question at its foot has to come into view.
        let window = try await manage(owner, "134-sync-low", size: CGSize(width: WindowSize.sync.width, height: 460))
        // With details collapsed the action now fits. Open them to exercise scrolling
        // from the same short window, including the server and last check.
        try await activate(window, "Sync details")
        try await says(window, "Last checked, ")
        let before = await isInSight(window, "Disconnect this Mac…")
        XCTAssertFalse(before)
        try await activate(window, "Disconnect this Mac…")
        let after = await isInSight(window, "Disconnect")
        XCTAssertTrue(after)
        try await take(window, "135-sync-disconnect")
        await escape(window)
        try await hides(window, "Disconnect this Mac?")

        way.set { $0 == "transition" ? .cut : .pass }
        try await activate(window, "Remove Laptop")
        try await activate(window, "Remove device")
        let removing = try XCTUnwrap(sync.run)
        let failed = await wait(30) { removing.isOver }
        XCTAssertTrue(failed)
        try await says(window, "Laptop may still read new changes until Formola finishes this")
        await hears("Removal pending. Laptop may still read new changes until Formola finishes this with 127.0.0.1. Formola couldn't reach the server. Check the address and your connection.")
        try await take(window, "136-removal-pending")
        await proceed(window)
        try await says(window, "Laptop, You · Removal pending")
        try await take(window, "137-sync-pending")
        way.clear()
        sync.syncNow()
        let out = await wait(20) { sync.status?.members.count == 1 && sync.background == nil }
        XCTAssertTrue(out)
        try await says(window, "Synced")

        // They disconnect this Mac, and later that server is gone for good. Only its answer
        // could end sync for everyone, so the page offers what works without one.
        try await activate(window, "Disconnect this Mac…")
        try await activate(window, "Disconnect")
        try await says(window, "Disconnected. Edits stay here.")
        relay.stop()
        try await activate(window, "Turn off sync…")
        try await says(window, "What was written on this Mac since you disconnected it stays here.")
        try await take(window, "171-turn-off-disconnected")
        try await activate(window, "Turn off sync")
        try await says(window, "Sync is still on")
        try await take(window, "172-server-gone")
        try await activate(window, "Leave with my own copy…")
        try await says(window, "Keep your own copy of Core?")
        try await activate(window, "Keep my own copy")
        let own = await wait(20) { owner.app.workspace?.sync.state == .off }
        XCTAssertTrue(own)
    }

    /// A new key waits for the server, which later loses everything it had. The window says
    /// so each time, and shows the way on.
    func testANewKeyThatWaitsAndAServerThatForgotEverything() async throws {
        let way = try Way(to: relay.port)
        let owner = try await desk("Desk")
        let sync = try await turnOn(owner, at: way.server)
        _ = try await issue(owner.app, "Here to stay")
        let window = try await manage(owner, "166-sync-one-device")
        let next = owner.mac.drawer.appendingPathComponent("Next.key")
        way.set { $0 == "transition" ? .refuse(429, #"{"v":1,"error":"throttled"}"#) : .pass }
        try await activate(window, "Recovery key")
        try await activate(window, "Replace the recovery key")
        let replacing = try XCTUnwrap(sync.run)
        await isAsked(replacing, isKey)
        replacing.answer(.file(next))
        await isAsked(replacing) { !isKey($0) }
        replacing.answer(.yes)
        try await says(window, "The new key isn't in use yet")
        try await take(window, "167-new-key-waits")
        await proceed(window)
        try await says(window, "The new key you saved isn't in use yet. Keep both files until it is.")
        try await take(window, "168-finish-key")

        way.clear()
        try await activate(window, "Finish changing the recovery key")
        let finishing = try XCTUnwrap(sync.run)
        await isAsked(finishing) { $0 == .findKey }
        try await take(window, "169-find-key")
        finishing.answer(.file(next))
        try await says(window, "The new recovery key is in use")
        await proceed(window)

        try relay.loseData()
        sync.syncNow()
        try await says(window, "127.0.0.1 doesn't know Core any more")
        try await activate(window, "Turn off sync")
        try await take(window, "170-server-forgot")
        await escape(window)
        try await hides(window, "Turn off sync for every device?")
        for _ in 0..<2 { try await activate(window, "Turn off sync") }
        try await says(window, "Sync is off")
        await proceed(window)
        try await says(window, "Turn on sync again")
        XCTAssertEqual(owner.app.workspace?.rows.map(\.title), ["Here to stay"])
    }

    /// Edits that waited on a Mac while someone else came in.
    func testLookingAtWhoGetsWaitingEdits() async throws {
        let owner = try await desk("Desk"), laptop = try await desk("Laptop"), guest = try await desk("Bo's Mac")
        _ = try await turnOn(owner, at: relay.server)
        let me = try XCTUnwrap(owner.app.workspace?.me)
        try await pair(owner, laptop, person: me.person, name: me.name, at: relay.server)
        let mine = try XCTUnwrap(laptop.app.workspace?.sync)
        await mine.setPaused(true)
        _ = try await issue(laptop.app, "Before Bo was here")
        try await pair(owner, guest, person: nil, name: "Bo", at: relay.server)
        await mine.setPaused(false)
        let asked = await wait(20) { mine.needsRecipientReview && mine.background == nil }
        XCTAssertTrue(asked)

        let window = try await manage(laptop, "138-sync-recipients")
        try await activate(window, "Look at who gets them")
        let run = try XCTUnwrap(mine.run)
        await isAsked(run) { if case .recipients = $0 { true } else { false } }
        try await says(window, "Bo's Mac")
        try await says(window, "New")
        try await says(window, "Laptop, You")
        try await take(window, "139-recipients")
        await proceed(window)
        XCTAssertTrue(run.isAsking, "Return is too quick an answer to who gets them")
        try await activate(window, "Send them")
        try await says(window, "Your edits can go now")
        await proceed(window)
        let sent = await wait(20) { mine.waiting == 0 && mine.background == nil && !mine.needsRecipientReview }
        XCTAssertTrue(sent)
    }

    /// Text about issues that were deleted for good waits on top of Trash.
    func testTextThatLostItsIssue() async throws {
        let keeper = try Keeper(try XCTUnwrap(Mac.tools).helper, in: folder)
        let desk = try await desk("Desk", service: nil, helper: keeper.helper)
        await desk.app.create(name: "Core")
        let here = try await issue(desk.app, "Still here")
        let gone = newID()
        func row(_ issue: String, _ key: String, _ title: String, _ body: String) -> [String: Value] {
            ["issue": .string(issue), "key": .string(key), "title": .string(title), "body": .string(body)]
        }
        try keeper.keep([row(gone, "COR-7", "Weekly summary", "Every Monday, with what changed since the last one."),
                         row(here, "COR-1", "Still here", "One comment").merging(["comment": .string(newID())]) { $1 },
                         row(newID(), "COR-8", "Never mind", "")])
        let workspace = try XCTUnwrap(desk.app.workspace)
        await workspace.loadKept(announcing: true)
        let window = try await open(TrashWindow(app: desk.app), WindowSize.trash, "141-trash-kept")
        try await activate(window, "Make a new issue")
        let made = await wait(10) { workspace.rows.contains { $0.title == "Weekly summary" } }
        XCTAssertTrue(made)
        try await hides(window, "Weekly summary")
        try await activate(window, "Throw away…")
        try await take(window, "142-throw-away")
        await escape(window)
        try await hides(window, "Throw this text away?")
        XCTAssertEqual(workspace.kept.map(\.key), ["COR-1", "COR-8"])
        try await activate(window, "Throw away…")
        try await activate(window, "Throw away")
        try await hides(window, "One comment")
        XCTAssertEqual(workspace.kept.map(\.key), ["COR-8"])
    }

    /// The code on screen is one a camera can read.
    func testTheInvitationsCodeCanBeRead() async throws {
        // A URL uses mixed case and punctuation, unlike a live pairing code.
        let live = String(repeating: "FORMOLA234567", count: 13)
        let link = "formola://invite/v1#" + String(repeating: "FRmla_2-p89Dk", count: 14)
        for (text, side, name) in [(live, CGFloat(164), "140-code"), (link, CGFloat(220), "201-link-code")] {
            let window = try await show(QRCode(text: text, size: side), CGSize(width: side + 56, height: side + 56), name)
            let image = try XCTUnwrap(picture(window).cgImage)
            XCTAssertEqual(CodeReader().text(in: CIImage(cgImage: image)), text)
            await shut(window)
        }
        XCTAssertNil(CodeReader().text(in: CIImage(color: .white).cropped(to: CGRect(x: 0, y: 0, width: 200, height: 200))))
    }
}
