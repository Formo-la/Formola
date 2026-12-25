import AppKit
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// The same windows with a Formola account: signing in on the way to something else, and
/// everything about the account under Settings. `services/relay/journeys.mjs` runs Formola's
/// own service for them, with a GitHub that exists only there.
@MainActor
final class SyncWithAccountTests: WindowJourneys {
    private var cloud: Cloud!
    override var series: String { "account-" }

    override func setUp() async throws {
        try await super.setUp()
        guard let here = Cloud.here else { throw XCTSkip("Run by services/relay/journeys.mjs") }
        cloud = here
    }

    /// Someone enters the code in their browser, then looks at who this Mac says they are.
    private func signIn(_ app: AppModel, in window: NSWindow, as person: Cloud.Someone, staging: Bool = false) async throws {
        _ = await wait(10) { app.account.run != nil }
        let run = try XCTUnwrap(app.account.run, "Nobody was asked to sign in")
        var code: String?
        _ = await wait(20) {
            if case .code(_, let shown, _) = run.step { code = shown }
            return code != nil || run.isOver
        }
        await settle(0.4)
        if staging { try await says(window, "Approve only Formola Staging") }
        try await take(window, "150-github-code")
        try await cloud.approve(XCTUnwrap(code, String(describing: run.outcome)), as: person)
        await isAsked(run) { if case .account = $0 { true } else { false } }
        try await says(window, "Sign in as @\(person.login)?")
        try await take(window, "151-github-account")
        await proceed(window)
    }

    /// A workspace with one issue, turned on from its window by someone without an account.
    private func share(_ title: String, as person: Cloud.Someone, handoff: (any PersonalHandoff)? = nil) async throws -> (desk: Desk, window: NSWindow, ui: SyncUI, key: URL) {
        let desk = try await self.desk("Desk", service: cloud.server, handoff: handoff)
        await desk.app.create(name: "Core")
        _ = try await issue(desk.app, title)
        let sync = try XCTUnwrap(desk.app.workspace?.sync)
        let (window, ui) = try await openSync(desk)
        try await says(window, "The first time, that creates your account")
        await proceed(window)
        try await signIn(desk.app, in: window, as: person)
        // It was for turning on sync, so that goes on by itself.
        _ = await wait(10) { sync.run != nil }
        let run = try XCTUnwrap(sync.run, "Signing in led nowhere")
        let key = try await saveKey(desk, window, run)
        let shared = await wait(30) { sync.isShared && run.isOver && sync.background == nil }
        XCTAssertTrue(shared, String(describing: run.outcome))
        XCTAssertEqual(sync.status?.hosted, true)
        return (desk, window, ui, key)
    }

    /// The account comes first in Settings, and Sync asks one question: whose server.
    func testOnePlaceForSyncAndTheAccount() async throws {
        let ada = Cloud.Someone(id: 7294, login: "ada-starts", name: "Ada")
        let desk = try await self.desk("Desk", service: cloud.server)
        await desk.app.create(name: "Core")
        _ = try await issue(desk.app, "Written before any account")
        let sync = try XCTUnwrap(desk.app.workspace?.sync)
        // The smallest size the page can have. Nobody scrolls to sign in or to sync.
        let pane = try await open(AccountPane(app: desk.app).environment(SyncUI()), CGSize(width: 520, height: 320), "210-account-first")
        let first = await isInSight(pane, "Sign in to sync")
        XCTAssertTrue(first)
        let second = await isInSight(pane, "Turn on sync")
        XCTAssertTrue(second)
        try await says(pane, "Syncing through Formola's server needs an account")
        try await says(pane, "or through your own server without one")

        // Someone who used a server of their own before finds it chosen, and can choose again.
        desk.app.introduction.update { $0.server = "https://sync.example.com" }
        let (window, _) = try await openSync(desk)
        try await says(window, "The server's address")
        try await activate(window, "What the server can see")
        try await hides(window, "Your GitHub account")
        try await take(window, "211-own-server")
        try await activate(window, "Formola's server, Sign in with GitHub. The first time, that creates your account.")
        try await hides(window, "The server's address")
        try await says(window, "Your GitHub account")
        try await take(window, "212-formola-server")
        // Whoever changes their mind on GitHub comes back to the same answer.
        try await activate(window, "Sign in to sync")
        try await says(window, "Enter this code on GitHub")
        await escape(window)
        try await activate(window, "Close")
        try await says(window, "Where should the encrypted copy be kept?")
        try await hides(window, "The server's address")
        XCTAssertEqual(sync.state, .off)
        XCTAssertNil(desk.app.account.signedIn)
        await shut(window)

        // Signing in from Settings leads on to that page, and turns on nothing by itself.
        var opened = 0
        let row = try await open(AccountSection(app: desk.app, manage: {}) { opened += 1 }, CGSize(width: 520, height: 160), "213-account")
        try await activate(row, "Sign in to sync")
        try await signIn(desk.app, in: row, as: ada)
        try await says(row, "@ada-starts")
        let led = await wait(5) { opened == 1 }
        XCTAssertTrue(led)
        XCTAssertEqual(sync.state, .off)
        XCTAssertNil(sync.run)
        let (next, _) = try await openSync(desk)
        try await says(next, "Signed in as @ada-starts.")
        try await take(next, "214-signed-in")
        await proceed(next)
        let run = await wait(10) { sync.run != nil }
        XCTAssertTrue(run, "Return turns on sync there")
        sync.run?.stop()
    }

    func testHostedInvitationLinkWhileOwnerIsAway() async throws {
        let ada = Cloud.Someone(id: 7291, login: "ada-shares", name: "Ada")
        let bea = Cloud.Someone(id: 7292, login: "bea-joins", name: "Bea")
        let (owner, window, _, _) = try await share("For Bea", as: ada)
        await owner.app.setMyName("Ada")
        let guest = try await desk("Laptop", service: cloud.server)
        try await openInvitation(from: window, owner: owner, guest: guest) { join in
            try await self.signIn(guest.app, in: join, as: bea)
        }
    }

    func testDiscoverPersonalWorkspaceFromFirstRun() async throws {
        let ada = Cloud.Someone(id: 7293, login: "ada-travels", name: "Ada")
        let vault = SharedVault()
        let handoff = try XCTUnwrap(KeychainHandoff(service: cloud.server, vault: vault, now: { Int(Date().timeIntervalSince1970) }))
        let (owner, window, _, _) = try await share("On both Macs", as: ada, handoff: handoff)
        let identity = try XCTUnwrap(owner.app.workspace?.me?.person)
        try await activate(window, "Add a device")
        try await activate(window, "Create invitation link")
        try await activate(window, "Send through iCloud Keychain")
        try await says(window, "Saved on this Mac")
        await shut(window)
        await owner.app.finish()

        let other = try XCTUnwrap(KeychainHandoff(service: cloud.server, vault: vault, now: { Int(Date().timeIntervalSince1970) }))
        let second = try await desk("Laptop", service: cloud.server, handoff: other)
        var discoveryRequested = false
        let first = FirstRunView(app: second.app) { discoveryRequested = true }
            .environment(\.build, BuildInfo(channel: .staging, version: "0.1.0-staging.0", commit: nil))
        let root = try await open(first, WindowSize.list, "199-first-run")
        try await says(root, "Use test workspaces only")
        try await activate(root, "Sign in to find your workspaces")
        try await signIn(second.app, in: root, as: ada, staging: true)
        try await says(root, "Your workspaces and invitations")
        XCTAssertTrue(discoveryRequested, "Signing in on a new Mac should open Join automatically")
        XCTAssertNil(second.app.workspace)
        // Sign-in survived, but no cached directory or window state did.
        await shut(root)
        await second.relaunch()
        let join = try await open(JoinWindow(app: second.app), WindowSize.join, "200-discover")
        try await activate(join, "Add this Mac to Your workspace")
        try await says(join, "Accept this invitation?")
        try await activate(join, "Accept invitation")
        try await finishAccess(owner: owner, guest: second, join: join)
        XCTAssertEqual(second.app.workspace?.me?.person, identity)
        XCTAssertEqual(second.app.workspace?.rows.first?.title, "On both Macs")
    }

    func testJoinAfterTheOwnerHasLeft() async throws {
        let ada = Cloud.Someone(id: 7281, login: "ada-invites", name: "Ada")
        let bo = Cloud.Someone(id: 7282, login: "bo-joins", name: "Bo")
        let (owner, window, _, _) = try await share("Before Bo joined", as: ada)
        await owner.app.setMyName("Ada")
        let guest = try await desk("Laptop", service: cloud.server)
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "180-join-request")
        try await activate(join, "Other ways to pair")
        try await activate(join, "Copy device request")
        try await signIn(guest.app, in: join, as: bo)
        let original = try XCTUnwrap(owner.app.workspace?.me?.person)
        try await finishInvitation(from: join, guest: guest, through: window, owner: owner, teammate: "Bo")
        XCTAssertEqual(guest.app.workspace?.me?.name, "Bo")
        XCTAssertNotEqual(guest.app.workspace?.me?.person, original)
        XCTAssertEqual(guest.app.workspace?.rows.first?.title, "Before Bo joined")
    }

    func testOneAccountOnTwoMacs() async throws {
        let ada = Cloud.Someone(id: 7201, login: "ada-tester", name: "Ada Tester")
        let (owner, window, ui, _) = try await share("Written before any account", as: ada)
        let sync = try XCTUnwrap(owner.app.workspace?.sync)
        try await says(window, "Synced")
        try await take(window, "86-sync-on")

        try await activate(window, "Add a device")
        try await activate(window, "Other ways to pair")
        try await activate(window, "Pair live instead")
        try await activate(window, "Make invitation")
        _ = await wait(10) { sync.run != nil }
        let adding = try XCTUnwrap(sync.run)
        let invited = try await invitation(adding)
        let guest = try await desk("Laptop", service: cloud.server)
        let join = try await open(JoinWindow(app: guest.app), WindowSize.join, "89-join")
        await type(join, invited.text)
        await proceed(join)
        try await says(join, "Formola's server")
        try await take(join, "90-join-server")
        await proceed(join)
        // The invitation is for this account, so the window signs in first and then goes on.
        try await signIn(guest.app, in: join, as: ada)
        _ = await wait(10) { guest.app.arrival != nil }
        try await agree((window, adding), (join, XCTUnwrap(guest.app.arrival, "Signing in led nowhere")))
        XCTAssertEqual(guest.app.workspace?.rows.map(\.title), ["Written before any account"])
        await proceed(window)

        let pane = try await open(AccountPane(app: owner.app).environment(ui), CGSize(width: 520, height: 1000), "160-settings")
        try await says(pane, "@ada-tester")
        // The name GitHub gave is an offer. It changes nothing until someone takes it.
        XCTAssertNotEqual(owner.app.workspace?.me?.name, "Ada Tester")
        try await activate(pane, "Use it here")
        let named = await wait(5) { owner.app.workspace?.me?.name == "Ada Tester" }
        XCTAssertTrue(named)
        try await activate(pane, "Manage account")
        try await says(pane, "Another device or browser")
        try await take(pane, "161-manage-account")
        try await activate(pane, "Close account…")
        try await take(pane, "162-close-account")
        try await activate(pane, "Close account")
        try await says(pane, "You still own a workspace on Formola's server")
        try await take(pane, "163-not-closed")
        try await activate(pane, "Sign out on this Mac")
        try await says(pane, "You're signed out")
        try await take(pane, "164-signed-out")

        // Sync waits for the same account and goes on once it's back.
        _ = try await issue(owner.app, "Written while signed out")
        try await says(window, "Signed out. Edits stay here.")
        try await take(window, "165-sync-signed-out")
        try await activate(window, "Sign in")
        try await signIn(owner.app, in: window, as: ada)
        let back = await wait(20) { !sync.needsSignIn && sync.waiting == 0 && sync.background == nil && sync.justChecked }
        XCTAssertTrue(back, "\(sync.glance.text), \(sync.waiting)")
        try await take(window, "166-sync-back")

        // Settings signs in too, in a sheet of its own.
        let other = try await desk("Another Mac", service: cloud.server)
        await other.app.create(name: "Elsewhere")
        let settings = try await open(AccountPane(app: other.app).environment(SyncUI()), CGSize(width: 520, height: 1000), "167-settings-signed-out")
        try await activate(settings, "Sign in to sync")
        try await signIn(other.app, in: settings, as: ada)
        try await says(settings, "Signed in with GitHub. 1 workspace isn't on this Mac yet.")
        try await take(settings, "168-settings-signed-in")
        XCTAssertEqual(other.app.workspace?.sync.state, .off, "Signing in turns on nothing")
        // Turning on sync here would make one more workspace, so that waits for the person.
        XCTAssertFalse(other.app.syncsNext)
    }

    func testRecoveringWithAnAccount() async throws {
        let ada = Cloud.Someone(id: 7202, login: "ada-again", name: "Ada Tester")
        let (_, _, _, key) = try await share("Kept in the encrypted copy", as: ada)

        // Every device is gone. Formola's service hands the copy to its owner alone.
        let new = try await desk("New Mac", service: cloud.server)
        let window = try await open(JoinWindow(app: new.app), WindowSize.join, "170-join-empty")
        try await activate(window, "Lost every device? Recover with your recovery key")
        let first = try XCTUnwrap(new.app.arrival)
        await isAsked(first) { $0 == .findKey }
        first.answer(.file(key))
        try await says(window, "Sign in first")
        try await take(window, "171-recover-sign-in")
        await proceed(window)
        try await signIn(new.app, in: window, as: ada)
        _ = await wait(10) { new.app.arrival != nil }
        let run = try XCTUnwrap(new.app.arrival, "Signing in led nowhere")
        // The selected key is reopened through the same checked reader.
        await isAsked(run) { if case .recovery = $0 { true } else { false } }
        try await take(window, "172-recover-copy")
        await proceed(window)
        let opened = await wait(30) { run.isOver }
        XCTAssertTrue(opened)
        XCTAssertEqual(run.outcome, .done)
        XCTAssertEqual(new.app.workspace?.rows.map(\.title), ["Kept in the encrypted copy"])
        try await take(window, "173-recovered")
    }
}
