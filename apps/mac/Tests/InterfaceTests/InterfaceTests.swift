import AppKit
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess

/// Hosts the real views over the real helper and a synthetic workspace, drives them by
/// keyboard and saves pictures for visual review. Pictures go to TEST_EVIDENCE.
@MainActor
final class InterfaceTests: XCTestCase {
    private var root: URL!
    private var helper: URL!
    private var windows: [NSWindow] = []

    override func setUp() async throws {
        guard let path = ProcessInfo.processInfo.environment["TEST_HELPER"] else {
            throw XCTSkip("Set TEST_HELPER to a built formola CLI")
        }
        helper = URL(fileURLWithPath: path)
        root = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("formola-ui-\(newID())")
        for folder in ["data", "profile"] {
            try FileManager.default.createDirectory(at: root.appendingPathComponent(folder), withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
        }
        root = root.resolvingSymlinksInPath()
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)
        Typeface.register()
    }

    override func tearDown() async throws {
        for window in windows { window.orderOut(nil) }
        windows = []
        if let root { try? FileManager.default.removeItem(at: root) }
    }

    private var evidence: URL {
        let path = ProcessInfo.processInfo.environment["TEST_EVIDENCE"]
            ?? URL(fileURLWithPath: #filePath).deletingLastPathComponent().appendingPathComponent("../../../../.local/evidence/mac-ui").path
        let url = URL(fileURLWithPath: path).standardizedFileURL
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    private func sample() async throws -> AppModel {
        let app = AppModel(installation: Installation(executable: helper, home: root.appendingPathComponent("data")),
                           profile: root.appendingPathComponent("profile"))
        await app.start()
        await app.openSample()
        XCTAssertEqual(app.phase, .open)
        return app
    }

    /// Puts a view in a real window, lets it settle, then saves a picture of it.
    @discardableResult
    private func show<V: View>(_ view: V, _ size: CGSize, _ name: String, app: AppModel? = nil) throws -> NSWindow {
        let content = view.environment(\.look, Look()).preferredColorScheme(.dark)
        let host = NSHostingView(rootView: content)
        let window = NSWindow(contentRect: CGRect(origin: CGPoint(x: 80, y: 80), size: size),
                              styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.backgroundColor = .black
        window.appearance = NSAppearance(named: .darkAqua)
        window.contentView = host
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        windows.append(window)
        settle(0.6)
        try snapshot(window, name)
        return window
    }

    private func snapshot(_ window: NSWindow, _ name: String) throws {
        guard let view = window.contentView else { return }
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        let rep = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: bounds))
        view.cacheDisplay(in: bounds, to: rep)
        let data = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        try data.write(to: evidence.appendingPathComponent("\(name).png"))
    }

    private func settle(_ seconds: Double) {
        RunLoop.main.run(until: Date().addingTimeInterval(seconds))
    }

    private func wait(_ timeout: Double = 5, until condition: () -> Bool) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if condition() { return true }
            settle(0.05)
        }
        return condition()
    }

    private func press(_ window: NSWindow, _ characters: String, code: UInt16, modifiers: NSEvent.ModifierFlags = []) {
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: modifiers,
                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                               context: nil, characters: characters, charactersIgnoringModifiers: characters,
                                               isARepeat: false, keyCode: code) else { continue }
            NSApp.sendEvent(event)
        }
        settle(0.25)
    }

    private static let down = String(Character(UnicodeScalar(NSDownArrowFunctionKey)!))

    func testFirstRunScreen() async throws {
        let app = AppModel(installation: Installation(executable: helper, home: root.appendingPathComponent("data")),
                           profile: root.appendingPathComponent("profile"))
        await app.start()
        XCTAssertEqual(app.phase, .firstRun)
        try show(RootView(app: app, ui: ListUI()), CGSize(width: 380, height: 680), "01-first-run")
    }

    func testListSelectionAndMenus() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "02-list")

        let target = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        workspace.selection = [target.issue]
        settle(0.4)
        try snapshot(window, "03-list-selected")
        ui.menu = .status
        settle(0.4)
        try snapshot(window, "04-status-menu")
        ui.menu = .more
        settle(0.4)
        try snapshot(window, "05-more-menu")
        ui.menu = .assign
        settle(0.4)
        try snapshot(window, "06-assign-menu")
        ui.menu = nil
        await workspace.choose(.mine)
        settle(0.4)
        try snapshot(window, "07-mine")
        await app.finish()
    }

    /// Arrow, Space, P, then 1 sets Urgent through the real list keys and engine.
    func testKeyboardSetsPriority() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "08-keyboard-start")
        press(window, Self.down, code: 125)
        press(window, Self.down, code: 125)
        press(window, " ", code: 49)
        let selected = wait { workspace.selection.count == 1 }
        XCTAssertTrue(selected, "Space selects the focused row")
        guard selected, let issue = workspace.selection.first else { return }
        press(window, "p", code: 35)
        XCTAssertTrue(wait { ui.menu == .priority }, "P opens Priority")
        try snapshot(window, "09-keyboard-priority")
        press(window, "1", code: 18)
        XCTAssertTrue(wait { workspace.rows.first { $0.issue == issue }?.priority == "urgent" }, "1 chooses Urgent")
        try snapshot(window, "10-keyboard-urgent")
        press(window, "\u{1b}", code: 53)
        XCTAssertTrue(wait { workspace.selection.isEmpty }, "Escape clears the selection")
        await app.finish()
    }

    func testIssueWindowAndDraft() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let target = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let document = workspace.open(target.issue)
        await document.load()
        _ = workspace.open(try XCTUnwrap(workspace.rows.first { $0.key == "COR-127" }).issue)
        workspace.activeDocument = target.issue
        let window = try show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "11-issue")
        document.title = "Sync conflicts when editing offline on two Macs"
        document.edit(.title)
        XCTAssertTrue(wait { document.saveState == .saved }, "A pause commits the title")
        XCTAssertEqual(document.detail?.title, "Sync conflicts when editing offline on two Macs")
        try snapshot(window, "12-issue-saved")
        await app.finish()
    }

    func testSheetsAndSettings() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let row = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let ui = ListUI()
        try show(ToolSheetView(sheet: .startWork(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "13-start-work")
        try show(ToolSheetView(sheet: .agent(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "14-agent")
        try show(ToolSheetView(sheet: .share(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 330), "15-share")
        let preview = try await workspace.previewDelete(row)
        try show(ToolSheetView(sheet: .delete(row, preview), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "16-delete")
        try show(SettingsView(app: app), CGSize(width: 480, height: 420), "17-settings")
        try show(TrashWindow(app: app), CGSize(width: 460, height: 360), "18-trash")
        await app.finish()
    }
}
