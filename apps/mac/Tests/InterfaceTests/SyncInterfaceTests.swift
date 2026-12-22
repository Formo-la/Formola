import AppKit
import CoreImage
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// The windows people see while a workspace reaches more Macs. Each Mac has its own data and
/// keys. The helper, the private worker and an independent server are real.
@MainActor
final class SyncInterfaceTests: HostedTests {
    private var relay: Relay!
    private var folder: URL!
    private var desks: [Desk] = []

    override func setUp() async throws {
        try await super.setUp()
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        folder = try privateFolder()
        relay = try Relay(path: tools.relay, in: folder)
    }

    override func tearDown() async throws {
        try await super.tearDown()
        for desk in desks { await desk.close() }
        desks = []
        relay?.stop()
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }

    private func desk(_ name: String) async throws -> Desk {
        let desk = try await Desk(name)
        desk.app.introduction.update { $0.server = relay.origin }
        desks.append(desk)
        return desk
    }

    private func issue(_ app: AppModel, _ title: String) async throws -> String {
        let workspace = try XCTUnwrap(app.workspace)
        let id = newID()
        let params = workspace.engine.write(["issue": .string(id), "fields": .object(["title": .string(title)])], op: newID())
        let _: Receipt = try await workspace.engine.call("issue.create", params)
        await workspace.catchUp()
        return id
    }

    private func isAsked(_ run: SyncRun?, _ matches: (SyncRun.Question) -> Bool, line: UInt = #line) async {
        let asked = await wait(20) { run?.isAsking == true && run?.question.map(matches) == true }
        XCTAssertTrue(asked, "\(String(describing: run?.question)), \(String(describing: run?.outcome))", line: line)
        await settle(0.3)
    }

    private func isWords(_ question: SyncRun.Question) -> Bool { if case .words = question { true } else { false } }

    /// Sync turned on through its own window, with the keyboard and the names of its controls.
    private func share(_ desk: Desk, pictures: Bool = false) async throws -> (window: NSWindow, ui: SyncUI, key: URL) {
        let app = desk.app
        let sync = try XCTUnwrap(app.workspace?.sync)
        let ui = SyncUI()
        func take(_ window: NSWindow, _ name: String) throws {
            guard pictures else { return }
            try snapshot(window, name)
            try describe(window, name)
        }
        let window = try await show(SyncWindow(app: app, ui: ui).environment(ui), WindowSize.sync, "80-sync-before")
        try take(window, "80-sync-before")
        await proceed(window)
        XCTAssertEqual(ui.page, .server)
        await settle(0.3)
        try take(window, "81-sync-server")
        // Checking the address comes before anything else is sent there.
        await proceed(window)
        XCTAssertNil(sync.run)
        await settle(1)
        try take(window, "82-sync-server-checked")
        await proceed(window)

        let key = desk.mac.drawer.appendingPathComponent("Core recovery key.formolakey")
        await isAsked(sync.run) { $0 == .saveKey(nil) }
        let run = try XCTUnwrap(sync.run)
        try take(window, "83-sync-key")
        run.answer(.file(key))
        await isAsked(run) { $0 != .saveKey(nil) }
        // Return does nothing until the person says the key is somewhere safe.
        await proceed(window)
        XCTAssertTrue(run.isAsking)
        await activate(window, "I saved my recovery key somewhere safe")
        try take(window, "84-sync-key-saved")
        await proceed(window)

        await isAsked(run) { $0 == .ticket }
        try take(window, "85-sync-operator-code")
        await type(window, try relay.code("ticket", try XCTUnwrap(sync.status?.handle)))
        await proceed(window)
        let shared = await wait(20) { sync.isShared && run.isOver && sync.background == nil }
        XCTAssertTrue(shared, String(describing: run.outcome))
        await settle(0.5)
        try take(window, "86-sync-on")
        return (window, ui, key)
    }

    func testSettingUpInvitingAndJoining() async throws {
        let owner = try await desk("Desk")
        await owner.app.create(name: "Core")
        let first = try await issue(owner.app, "Shared from the start")
        let (window, ui, _) = try await share(owner, pictures: true)
        let workspace = try XCTUnwrap(owner.app.workspace), sync = workspace.sync
        await owner.app.setMyName("Ada")

        // Another device of the same person.
        await activate(window, "Add a device")
        let adding = try XCTUnwrap(sync.run)
        var invitation: String?
        let ready = await wait(20) {
            if case .invited(let text, _, _) = adding.step { invitation = text }
            return invitation != nil
        }
        XCTAssertTrue(ready)
        await settle(0.4)
        try snapshot(window, "87-sync-invitation")
        try describe(window, "87-sync-invitation")

        let guest = try await desk("Laptop")
        let welcome = try await show(RootView(app: guest.app, ui: ListUI()), WindowSize.list, "88-first-run-join")
        try describe(welcome, "88-first-run-join")
        let join = try await show(JoinWindow(app: guest.app), WindowSize.join, "89-join")
        await type(join, try XCTUnwrap(invitation))
        await proceed(join)
        await settle(1)
        try snapshot(join, "90-join-server")
        try describe(join, "90-join-server")
        XCTAssertNil(guest.app.arrival, "Nothing is sent before the address was shown")
        await proceed(join)
        let joining = guest.app.arrival
        await isAsked(joining, isWords)
        await isAsked(adding, isWords)
        try snapshot(window, "91-sync-words")
        try snapshot(join, "92-join-words")
        try describe(join, "92-join-words")
        // Return is too quick an answer to the words.
        await proceed(window)
        XCTAssertTrue(adding.isAsking)
        await activate(window, "They match")
        await activate(join, "They match")
        let paired = await wait(30) { adding.isOver && joining?.isOver == true }
        XCTAssertTrue(paired)
        XCTAssertEqual(adding.outcome, .done)
        XCTAssertEqual(joining?.outcome, .done)
        await settle(0.4)
        try snapshot(window, "93-sync-added")
        try snapshot(join, "94-join-done")
        await proceed(window)
        _ = await wait(10) { sync.background == nil }
        try snapshot(window, "95-sync-two-devices")
        try describe(window, "95-sync-two-devices")

        // The list says where its edits are, and more when asked.
        let other = try XCTUnwrap(guest.app.workspace)
        _ = await wait(20) { other.sync.isShared && other.sync.background == nil }
        try await show(RootView(app: guest.app, ui: ListUI()).environment(SyncUI()), WindowSize.list, "96-list-synced")
        try await show(SyncPopover(workspace: other, open: { _ in }, close: {}), CGSize(width: 290, height: 300), "97-sync-popover")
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
        let window = try await show(IssueWindow(app: laptop, ui: ListUI()).environment(SyncUI()), WindowSize.issue, "98-issue-conflict")
        try describe(window, "98-issue-conflict")
        await activate(window, "Keep this title")
        let kept = await wait(10) { document.conflicts.isEmpty }
        XCTAssertTrue(kept)
        try snapshot(window, "99-issue-kept")
        try await show(RootView(app: desk, ui: ListUI()).environment(SyncUI()), WindowSize.list, "100-list-light", scheme: .light)
    }

    private func settings(_ app: AppModel, _ ui: SyncUI) async throws {
        let tall = CGSize(width: 520, height: 1000)
        let window = try await show(AccountPane(app: app).environment(ui), tall, "101-account")
        try describe(window, "101-account")
        await activate(window, "Manage people")
        try snapshot(window, "102-people")
        try describe(window, "102-people")
        try await show(AccountPane(app: app).environment(ui), tall, "103-account-light", scheme: .light)
    }

    func testAddingRemovingAndRecovering() async throws {
        let owner = try await desk("Desk")
        await owner.app.create(name: "Core")
        _ = try await issue(owner.app, "Kept in the encrypted copy")
        let (window, ui, key) = try await share(owner)
        let workspace = try XCTUnwrap(owner.app.workspace), sync = workspace.sync

        // Someone new. Both need a name first.
        ui.page = .person
        await settle(0.4)
        try snapshot(window, "110-add-person")
        try describe(window, "110-add-person")
        await owner.app.setMyName("Ada")
        ui.invitee = SyncUI.Invitee(person: nil, name: "Grace", account: nil)
        ui.invite(sync)
        let adding = try XCTUnwrap(sync.run)
        var typed: String?
        _ = await wait(20) {
            if case .invited(_, let code, _) = adding.step { typed = code }
            return typed != nil
        }
        let guest = try await desk("Grace's Mac")
        // A typed code names no server, so the person confirms its address too.
        let join = try await show(JoinWindow(app: guest.app), WindowSize.join, "111-join-typed")
        await type(join, SyncWords.grouped(try XCTUnwrap(typed)))
        await proceed(join)
        await settle(1)
        try snapshot(join, "112-join-typed-server")
        await proceed(join)
        await settle(1)
        await proceed(join)
        await isAsked(guest.app.arrival, isWords)
        await isAsked(adding, isWords)
        for window in [window, join] { await activate(window, "They match") }
        let paired = await wait(30) { adding.isOver && guest.app.arrival?.isOver == true }
        XCTAssertTrue(paired)
        XCTAssertEqual(adding.outcome, .done)
        try snapshot(window, "113-person-added")
        await proceed(window)

        // Removing them is asked about where it is done, and followed in the sync window.
        let pane = try await show(AccountPane(app: owner.app).environment(ui), CGSize(width: 520, height: 900), "114-account")
        await activate(pane, "Manage people")
        _ = await wait(10) { sync.background == nil }
        await activate(pane, "Remove Grace")
        try snapshot(pane, "115-remove-person")
        try describe(pane, "115-remove-person")
        await activate(pane, "Remove person")
        let removing = sync.run
        let removed = await wait(30) { removing?.isOver == true }
        XCTAssertTrue(removed)
        XCTAssertEqual(removing?.purpose, .remove)
        XCTAssertEqual(removing?.outcome, .done)
        await settle(0.4)
        try snapshot(window, "116-removed")
        await proceed(window)
        let theirs = try XCTUnwrap(guest.app.workspace)
        theirs.sync.syncNow()
        let told = await wait(20) { theirs.sync.problem?.reason == .revoked }
        XCTAssertTrue(told)
        let left = SyncUI()
        try await show(SyncWindow(app: guest.app, ui: left).environment(left), WindowSize.sync, "117-sync-removed")

        // Every device is gone. The key opens the encrypted copy on a new one.
        let new = try await desk("New Mac")
        let recover = try await show(JoinWindow(app: new.app), WindowSize.join, "118-join-empty")
        await activate(recover, "Lost every device? Recover with your recovery key")
        let run = try XCTUnwrap(new.app.arrival)
        await isAsked(run) { $0 == .findKey }
        try snapshot(recover, "119-recover-key")
        run.answer(.file(key))
        await isAsked(run) { $0 == .ticket }
        try snapshot(recover, "120-recover-code")
        await type(recover, try relay.code("recovery", try XCTUnwrap(sync.status?.handle)))
        await proceed(recover)
        await isAsked(run) { if case .recovery = $0 { true } else { false } }
        try snapshot(recover, "121-recover-copy")
        try describe(recover, "121-recover-copy")
        await proceed(recover)
        let opened = await wait(30) { run.isOver }
        XCTAssertTrue(opened)
        XCTAssertEqual(run.outcome, .done)
        XCTAssertEqual(new.app.workspace?.rows.map(\.title), ["Kept in the encrypted copy"])
        try snapshot(recover, "122-recovered")
    }

    /// What GitHub's part of signing in looks like. The service itself is tested with its Workers.
    func testSigningInPages() async throws {
        let run = SyncRun(.signIn)
        let window = try await show(RunView(run: run, name: "") {}, CGSize(width: 420, height: 440), "130-sign-in")
        let hour = Int(Date().timeIntervalSince1970) + 3600
        let line = run.line
        XCTAssertTrue(line.step(.code(url: "https://github.com/login/device", code: "WDJB-MJHT", expires: hour)))
        await settle(0.4)
        try snapshot(window, "131-github-code")
        try describe(window, "131-github-code")
        func ask(_ body: @escaping @Sendable () -> Void) async { DispatchQueue.global().async(execute: body); await settle(0.5) }
        let account = SyncReview.Account(account: String(repeating: "a", count: 32), login: "octo-tester", name: "Ada Lovelace", revoked: true)
        await ask { _ = line.review(.account(account)) }
        try snapshot(window, "132-github-account")
        run.answer(.yes)
        await settle(0.2)
        let sessions = (1...8).map { AccountSession(id: "\($0)", issued: hour - 86_400 * $0, expires: hour + 86_400 * (30 - $0), current: nil) }
        await ask { _ = line.choose(sessions) }
        try snapshot(window, "133-github-sessions")
        try describe(window, "133-github-sessions")
        run.stop()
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
