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
        // Under home: macOS temporary paths sit behind /private, which the helper and the
        // preference store resolve differently.
        root = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".formola-tests/\(newID())")
        for folder in ["data", "profile"] {
            try FileManager.default.createDirectory(at: root.appendingPathComponent(folder), withIntermediateDirectories: true,
                                                    attributes: [.posixPermissions: 0o700])
        }
        root = canonical(root)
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
    private func show<V: View>(_ view: V, _ size: CGSize, _ name: String) async throws -> NSWindow {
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
        await settle(0.6)
        try snapshot(window, name)
        return window
    }

    private func snapshot(_ window: NSWindow, _ name: String) throws {
        guard let view = window.contentView else { return }
        view.layoutSubtreeIfNeeded()
        let bounds = view.bounds
        let rep = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: bounds))
        // Draw system controls in the window's dark appearance, as on screen.
        window.effectiveAppearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: bounds, to: rep) }
        let data = try XCTUnwrap(rep.representation(using: .png, properties: [:]))
        try data.write(to: evidence.appendingPathComponent("\(name).png"))
    }

    /// Suspends so the app's own tasks and SwiftUI updates run on the main actor.
    private func settle(_ seconds: Double) async {
        try? await Task.sleep(for: .milliseconds(Int(seconds * 1000)))
    }

    private func wait(_ timeout: Double = 6, until condition: () -> Bool) async -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if condition() { return true }
            await settle(0.05)
        }
        return condition()
    }

    private func press(_ window: NSWindow, _ characters: String, code: UInt16, modifiers: NSEvent.ModifierFlags = []) async {
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: modifiers,
                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                               context: nil, characters: characters, charactersIgnoringModifiers: characters,
                                               isARepeat: false, keyCode: code) else { continue }
            NSApp.sendEvent(event)
        }
        await settle(0.25)
    }

    private static let down = String(Character(UnicodeScalar(NSDownArrowFunctionKey)!))

    /// Opening and first layout through the real helper, for the gate R record. These are
    /// in-process times on a shared runner, not physical display latency.
    func testOpeningTimes() async throws {
        let clock = ContinuousClock()
        let installation = Installation(executable: helper, home: root.appendingPathComponent("data"))
        let cold = AppModel(installation: installation, profile: root.appendingPathComponent("profile"))
        let coldOpen = await clock.measure {
            await cold.start()
            await cold.openSample()
        }
        XCTAssertEqual(cold.workspace?.phase, .ready)
        let started = clock.now
        let host = NSHostingView(rootView: RootView(app: cold, ui: ListUI()))
        host.frame = CGRect(x: 0, y: 0, width: 380, height: 680)
        host.layoutSubtreeIfNeeded()
        host.display()
        let firstLayout = clock.now - started
        await cold.finish()

        let warm = AppModel(installation: installation, profile: root.appendingPathComponent("profile"))
        let warmOpen = await clock.measure { await warm.start() }
        XCTAssertEqual(warm.workspace?.phase, .ready)
        let target = try XCTUnwrap(warm.workspace?.rows.first { $0.key == "COR-124" })
        let write = await clock.measure { await warm.workspace?.setPriority(.high, for: [target.issue]) }
        await warm.finish()

        func ms(_ duration: Duration) -> Double {
            Double(duration.components.seconds) * 1000 + Double(duration.components.attoseconds) / 1e15
        }
        let report: [String: Double] = ["coldOpenSampleMs": ms(coldOpen), "firstLayoutMs": ms(firstLayout),
                                        "warmReopenMs": ms(warmOpen), "priorityWriteAndRefreshMs": ms(write)]
        let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
        try data.write(to: evidence.appendingPathComponent("timings.json"))
    }

    func testFirstRunScreen() async throws {
        let app = AppModel(installation: Installation(executable: helper, home: root.appendingPathComponent("data")),
                           profile: root.appendingPathComponent("profile"))
        await app.start()
        XCTAssertEqual(app.phase, .firstRun)
        try await show(RootView(app: app, ui: ListUI()), CGSize(width: 380, height: 680), "01-first-run")
    }

    func testListSelectionAndMenus() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "02-list")

        let target = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        workspace.selection = [target.issue]
        await settle(0.4)
        try snapshot(window, "03-list-selected")
        ui.menu = .status
        await settle(0.4)
        try snapshot(window, "04-status-menu")
        ui.menu = .more
        await settle(0.4)
        try snapshot(window, "05-more-menu")
        ui.menu = .assign
        await settle(0.4)
        try snapshot(window, "06-assign-menu")
        ui.menu = nil
        await workspace.choose(.mine)
        await settle(0.4)
        try snapshot(window, "07-mine")
        await app.finish()
    }

    /// Arrow, Space, P, then 1 sets Urgent through the real list keys and engine.
    func testKeyboardSetsPriority() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "08-keyboard-start")
        await press(window, Self.down, code: 125)
        await press(window, Self.down, code: 125)
        await press(window, " ", code: 49)
        let selected = await wait { workspace.selection.count == 1 }
        XCTAssertTrue(selected, "Space selects the focused row")
        guard selected, let issue = workspace.selection.first else { return }
        await press(window, "p", code: 35)
        let waited1 = await wait { ui.menu == .priority }
        XCTAssertTrue(waited1, "P opens Priority")
        try snapshot(window, "09-keyboard-priority")
        await press(window, "1", code: 18)
        let waited2 = await wait { workspace.rows.first { $0.issue == issue }?.priority == "urgent" }
        XCTAssertTrue(waited2, "1 chooses Urgent. Menu: \(String(describing: ui.menu)). Toast: \(workspace.toast?.message ?? "none")")
        XCTAssertNil(ui.menu, "Choosing closes the menu")
        try snapshot(window, "10-keyboard-urgent")
        await press(window, "\u{1b}", code: 53)
        let waited3 = await wait { workspace.selection.isEmpty }
        XCTAssertTrue(waited3, "Escape clears the selection")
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
        let window = try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "11-issue")
        document.title = "Sync conflicts when editing offline on two Macs"
        document.edit(.title)
        let waited4 = await wait { document.saveState == .saved }
        XCTAssertTrue(waited4, "A pause commits the title")
        XCTAssertEqual(document.detail?.title, "Sync conflicts when editing offline on two Macs")
        try snapshot(window, "12-issue-saved")
        UserDefaults.standard.set(true, forKey: "properties")
        await settle(0.5)
        try snapshot(window, "12b-issue-properties")
        UserDefaults.standard.set(false, forKey: "properties")
        await app.finish()
    }

    /// Option-Space registers only when turned on; typing in the panel creates an issue
    /// through the same workspace session.
    func testQuickCapture() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.state, .off)
        app.general.update { $0.quickCapture = true }
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.state, .on, "Option-Space registered")
        QuickCapture.shared.show()
        let panel = try XCTUnwrap(QuickCapture.shared.panelWindow)
        await settle(0.5)
        try snapshot(panel, "19-quick-capture")
        for character in "Quick note" {
            let text = String(character)
            guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                               windowNumber: panel.windowNumber, context: nil, characters: text,
                                               charactersIgnoringModifiers: text, isARepeat: false, keyCode: 0) else { continue }
            panel.sendEvent(event)
        }
        await press(panel, "\r", code: 36)
        let created = await wait { workspace.rows.contains { $0.title == "Quick note" } }
        XCTAssertTrue(created, "Typing and Return in the panel creates the issue")
        app.general.update { $0.quickCapture = false }
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.state, .off, "Turning it off releases the shortcut")
        await app.finish()
    }

    func testSheetsAndSettings() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let row = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let ui = ListUI()
        try await show(ToolSheetView(sheet: .startWork(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "13-start-work")
        try await show(ToolSheetView(sheet: .agent(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "14-agent")
        try await show(ToolSheetView(sheet: .share(row), workspace: workspace, ui: ui), CGSize(width: 360, height: 330), "15-share")
        let preview = try await workspace.previewDelete(row)
        try await show(ToolSheetView(sheet: .delete(row, preview), workspace: workspace, ui: ui), CGSize(width: 360, height: 200), "16-delete")
        try await show(SettingsView(app: app), CGSize(width: 480, height: 420), "17-settings")
        try await show(TrashWindow(app: app), CGSize(width: 460, height: 360), "18-trash")
        await app.finish()
    }
}
