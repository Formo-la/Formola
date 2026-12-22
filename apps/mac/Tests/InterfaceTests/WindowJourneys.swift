import AppKit
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// People at their own Macs, in front of the real windows. Each Mac has its own data and
/// keys. The helper, the private worker and the servers are real.
@MainActor
class WindowJourneys: HostedTests {
    /// Keeps the pictures of one suite apart from the same pages in another.
    var series: String { "" }
    private(set) var folder: URL!
    private var desks: [Desk] = []

    override func setUp() async throws {
        try await super.setUp()
        guard Mac.tools != nil else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        folder = try privateFolder()
    }

    override func tearDown() async throws {
        try await super.tearDown()
        for desk in desks { await desk.close() }
        desks = []
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }

    func desk(_ name: String, service: SyncServer?, helper: String? = nil) async throws -> Desk {
        let desk = try await Desk(name, service: service, helper: helper)
        desks.append(desk)
        return desk
    }

    func issue(_ app: AppModel, _ title: String) async throws -> String {
        let workspace = try XCTUnwrap(app.workspace)
        let id = newID()
        let params = workspace.engine.write(["issue": .string(id), "fields": .object(["title": .string(title)])], op: newID())
        let _: Receipt = try await workspace.engine.call("issue.create", params)
        await workspace.catchUp()
        return id
    }

    @nonobjc func isAsked(_ run: SyncRun?, _ matches: (SyncRun.Question) -> Bool,
                          file: StaticString = #filePath, line: UInt = #line) async {
        let asked = await wait(20) { run?.isAsking == true && run?.question.map(matches) == true }
        XCTAssertTrue(asked, "\(String(describing: run?.question)), \(String(describing: run?.outcome))", file: file, line: line)
        await settle(0.3)
    }

    func isWords(_ question: SyncRun.Question) -> Bool { if case .words = question { true } else { false } }
    func isKey(_ question: SyncRun.Question) -> Bool { question == .saveKey(nil) }

    /// A picture of the window and everything VoiceOver finds in it.
    func take(_ window: NSWindow, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws {
        try snapshot(window.attachedSheet ?? window, series + name)
        try await describe(window, series + name, file: file, line: line)
    }

    /// Opens a window of the app and looks at it.
    func open(_ view: some View, _ size: CGSize, _ name: String, file: StaticString = #filePath, line: UInt = #line) async throws -> NSWindow {
        let window = try await show(view, size, series + name)
        try await describe(window, series + name, file: file, line: line)
        return window
    }

    /// The sync window from its first page to the choice of a server.
    func openSync(_ desk: Desk) async throws -> (window: NSWindow, ui: SyncUI) {
        let ui = SyncUI()
        let window = try await open(SyncWindow(app: desk.app, ui: ui).environment(ui), WindowSize.sync, "80-sync-before")
        await proceed(window)
        XCTAssertEqual(ui.page, .server)
        try await says(window, "Choose where encrypted sync data is kept")
        return (window, ui)
    }

    /// Saves the key and says so, which the page wants before it goes on.
    func saveKey(_ desk: Desk, _ window: NSWindow, _ run: SyncRun) async throws -> URL {
        let key = desk.mac.drawer.appendingPathComponent("Core recovery key.formolakey")
        await isAsked(run, isKey)
        try await take(window, "83-sync-key")
        run.answer(.file(key))
        await isAsked(run) { !isKey($0) }
        await proceed(window)
        XCTAssertTrue(run.isAsking, "Return does nothing until the key is somewhere safe")
        try await activate(window, "I saved my recovery key somewhere safe")
        try await take(window, "84-sync-key-saved")
        await proceed(window)
        return key
    }

    /// The text on the page someone shows to the other device.
    func invitation(_ run: SyncRun) async throws -> (text: String, code: String) {
        var found: (text: String, code: String)?
        _ = await wait(20) {
            if case .invited(let text, let code, _) = run.step { found = (text: text, code: code) }
            return found != nil || run.isOver
        }
        await settle(0.4)
        return try XCTUnwrap(found, String(describing: run.outcome))
    }

    /// Both people look at the words and agree, each on their own screen.
    func agree(_ owner: (window: NSWindow, run: SyncRun), _ guest: (window: NSWindow, run: SyncRun)) async throws {
        await isAsked(guest.run, isWords)
        await isAsked(owner.run, isWords)
        try await take(owner.window, "91-sync-words")
        try await take(guest.window, "92-join-words")
        await proceed(owner.window)
        XCTAssertTrue(owner.run.isAsking, "Return is too quick an answer to the words")
        for side in [owner, guest] { try await activate(side.window, "They match") }
        let paired = await wait(30) { owner.run.isOver && guest.run.isOver }
        XCTAssertTrue(paired)
        XCTAssertEqual(owner.run.outcome, .done)
        XCTAssertEqual(guest.run.outcome, .done)
        await settle(0.4)
    }
}
