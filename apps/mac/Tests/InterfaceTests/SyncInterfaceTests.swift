import AppKit
import CoreImage
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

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

    private func desk(_ name: String) async throws -> Desk {
        let desk = try await self.desk(name, service: nil)
        desk.app.introduction.update { $0.server = relay.origin }
        return desk
    }

    /// Sync turned on through its own window, with the keyboard and the names of its controls.
    private func share(_ desk: Desk) async throws -> (window: NSWindow, ui: SyncUI, key: URL) {
        let sync = try XCTUnwrap(desk.app.workspace?.sync)
        let (window, ui) = try await openSync(desk)
        try await take(window, "81-sync-server")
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

    func testSettingUpInvitingAndJoining() async throws {
        let owner = try await desk("Desk")
        await owner.app.create(name: "Core")
        let first = try await issue(owner.app, "Shared from the start")
        let (window, ui, _) = try await share(owner)
        let sync = try XCTUnwrap(owner.app.workspace?.sync)
        await owner.app.setMyName("Ada")

        // Another device of the same person.
        try await activate(window, "Add a device")
        let adding = try XCTUnwrap(sync.run)
        let invited = try await invitation(adding)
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
        try await says(join, "Its address")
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
        let left = SyncUI()
        _ = try await open(SyncWindow(app: guest.app, ui: left).environment(left), WindowSize.sync, "118-sync-removed")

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

    /// The code on screen is one a camera can read.
    func testTheInvitationsCodeCanBeRead() async throws {
        let text = String(repeating: "FORMOLA234567", count: 13)
        let window = try await show(QRCode(text: text), CGSize(width: 220, height: 220), "140-code")
        let picture = try XCTUnwrap(picture(window).cgImage)
        XCTAssertEqual(CodeReader().text(in: CIImage(cgImage: picture)), text)
        XCTAssertNil(CodeReader().text(in: CIImage(color: .white).cropped(to: CGRect(x: 0, y: 0, width: 200, height: 200))))
    }
}
