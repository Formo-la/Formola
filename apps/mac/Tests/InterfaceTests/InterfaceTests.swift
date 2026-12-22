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
        root = FileManager.default.temporaryDirectory.appendingPathComponent(newID(), isDirectory: true)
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
    private func show<V: View>(_ view: V, _ size: CGSize, _ name: String, scheme: ColorScheme = .dark) async throws -> NSWindow {
        let content = view.environment(\.look, Look()).preferredColorScheme(scheme)
        let host = NSHostingView(rootView: content)
        let window = NSWindow(contentRect: CGRect(origin: CGPoint(x: 80, y: 80), size: size),
                              styleMask: [.titled, .closable, .resizable, .fullSizeContentView], backing: .buffered, defer: false)
        window.titlebarAppearsTransparent = true
        window.titleVisibility = .hidden
        window.backgroundColor = NSColor(Palette.floor)
        window.appearance = NSAppearance(named: scheme == .dark ? .darkAqua : .aqua)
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
        // Draw system controls in the window's effective appearance, as on screen.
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

    /// The window as drawn, for reading pixels.
    private func picture(_ window: NSWindow) throws -> NSBitmapImageRep {
        let view = try XCTUnwrap(window.contentView)
        view.layoutSubtreeIfNeeded()
        let rep = try XCTUnwrap(view.bitmapImageRepForCachingDisplay(in: view.bounds))
        window.effectiveAppearance.performAsCurrentDrawingAppearance { view.cacheDisplay(in: view.bounds, to: rep) }
        return rep
    }

    /// The color at a point measured in points from the window's top left.
    private func color(_ rep: NSBitmapImageRep, _ x: CGFloat, _ y: CGFloat, width: CGFloat) -> (r: Int, g: Int, b: Int) {
        let scale = CGFloat(rep.pixelsWide) / width
        guard let color = rep.colorAt(x: Int(x * scale), y: Int(y * scale))?.usingColorSpace(.sRGB) else { return (0, 0, 0) }
        return (Int(color.redComponent * 255), Int(color.greenComponent * 255), Int(color.blueComponent * 255))
    }

    /// The middle of the selected row, in points from the top: the run of the raised fill
    /// in the row's left padding, where nothing else is drawn.
    private func selectedRowMiddle(_ window: NSWindow) throws -> CGFloat? {
        let rep = try picture(window)
        let width = window.contentView?.bounds.width ?? 380
        let height = window.contentView?.bounds.height ?? 680
        var run: [CGFloat] = []
        for y in stride(from: CGFloat(60), to: height - 60, by: 1) {
            let pixel = color(rep, 11, y, width: width)
            if abs(pixel.r - 0x14) <= 6, abs(pixel.g - 0x14) <= 6, abs(pixel.b - 0x14) <= 6 { run.append(y) }
            else if run.count >= 16 { break } else { run = [] }
        }
        return run.count >= 16 ? (run[0] + run[run.count - 1]) / 2 : nil
    }

    /// The scroll view behind a SwiftUI one.
    private func scroll(_ view: NSView?) -> NSScrollView? {
        if let found = view as? NSScrollView { return found }
        for child in view?.subviews ?? [] { if let found = scroll(child) { return found } }
        return nil
    }

    /// Where a panel that starts at the top of an otherwise empty window ends, as drawn.
    private func bottom(_ window: NSWindow) throws -> CGFloat {
        let rep = try picture(window)
        let bytes = try XCTUnwrap(rep.bitmapData)
        let middle = rep.pixelsWide / 2 * (rep.bitsPerPixel / 8) + 1
        let last = (0..<rep.pixelsHigh).last { bytes[$0 * rep.bytesPerRow + middle] > 4 } ?? 0
        return CGFloat(last + 1) * (window.contentView?.bounds.height ?? 0) / CGFloat(rep.pixelsHigh)
    }

    /// What the status mark of the row at this height shows, read from its lower half.
    private func markColor(_ window: NSWindow, row y: CGFloat) throws -> String {
        let pixel = color(try picture(window), 25, y + 3, width: window.contentView?.bounds.width ?? 380)
        if pixel.r > 200, (130...190).contains(pixel.g), pixel.b < 90 { return "progress" }
        if pixel.r < 140, pixel.g > 130, pixel.b > 200 { return "review" }
        return "empty \(pixel)"
    }

    /// A left click at a point measured from the window's top left. The mouse-up is queued
    /// first so a control that tracks the mouse finds it, and is sent if nothing took it.
    private func click(_ window: NSWindow, x: CGFloat, y: CGFloat, count: Int = 1) {
        guard let view = window.contentView else { return }
        let point = view.convert(NSPoint(x: x, y: view.isFlipped ? y : view.bounds.height - y), to: nil)
        func event(_ type: NSEvent.EventType) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: count,
                               pressure: type == .leftMouseDown ? 1 : 0)
        }
        guard let down = event(.leftMouseDown), let up = event(.leftMouseUp) else { return }
        NSApp.postEvent(up, atStart: false)
        NSApp.sendEvent(down)
        if let queued = NSApp.nextEvent(matching: .leftMouseUp, until: Date(), inMode: .default, dequeue: true) {
            NSApp.sendEvent(queued)
        }
    }

    private func doubleClick(_ window: NSWindow, x: CGFloat, y: CGFloat) {
        click(window, x: x, y: y)
        click(window, x: x, y: y, count: 2)
    }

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

    func testNativeDesignRoles() {
        let standard = Look()
        XCTAssertEqual(standard.rowHeight, RowHeight.standard)
        XCTAssertEqual(Look(compact: true).rowHeight, RowHeight.compact)
        // Movement springs into place, a change in place fades, and reduced motion has neither.
        XCTAssertEqual(standard.move(MoveMs.panel), .smooth(duration: MoveMs.panel / 1000))
        XCTAssertEqual(standard.fade(FadeMs.focus), .easeOut(duration: FadeMs.focus / 1000))
        XCTAssertNil(Look(reduceMotion: true).move(MoveMs.panel))
        XCTAssertNil(Look(reduceMotion: true).fade(FadeMs.focus))
        XCTAssertEqual(standard.nsFont(TypeSize.body).pointSize, TypeSize.body)
        XCTAssertEqual(Look(systemFace: true).nsFont(TypeSize.control), NSFont.systemFont(ofSize: TypeSize.control, weight: .regular))
        XCTAssertEqual(Palette.status(.progress), Palette.progress)
        XCTAssertEqual(Palette.status(.done), Palette.done)
        XCTAssertEqual(Palette.status(.canceled), Palette.backlog)
    }

    func testSystemAppearanceAndResizeKeepSelection() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "list-light", scheme: .light)
        let row = try XCTUnwrap(workspace.rows.first)
        workspace.selection = [row.issue]
        let agent = try XCTUnwrap(toolChoices(.more, workspace: workspace, ui: ui).first { $0.title == "Agent" })
        XCTAssertFalse(agent.enabled)
        XCTAssertNotNil(agent.note)
        let size = CGSize(width: 580, height: 540)
        window.setContentSize(size)
        await settle(0.4)
        XCTAssertEqual(window.contentView?.bounds.size, size)
        XCTAssertEqual(workspace.selection, [row.issue])
        let floor = color(try picture(window), 3, 160, width: size.width)
        XCTAssertGreaterThan(min(floor.r, min(floor.g, floor.b)), 220)
        try snapshot(window, "list-light-resized")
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

    /// A click selects at once; a status change redraws the moved row with its new mark;
    /// the row's mark opens Status beside it. Read from the pixels on screen, not the model.
    func testRowClicksAndStatusChanges() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "20-rows")
        let todo = workspace.rows.filter { $0.state == .todo }
        XCTAssertGreaterThanOrEqual(todo.count, 2, "The sample has two Todo issues")
        guard todo.count >= 2 else { return }
        let target = todo[0]

        // Find the row on screen by selecting it, then clear and click it like a person.
        workspace.selection = [target.issue]
        await settle(0.4)
        let found = try XCTUnwrap(try selectedRowMiddle(window), "The selected row is drawn")
        workspace.selection = []
        await settle(0.4)
        let clock = ContinuousClock()
        let started = clock.now
        click(window, x: 200, y: found)
        let selected = await wait(2) { workspace.selection == [target.issue] }
        let elapsed = clock.now - started
        XCTAssertTrue(selected, "A click selects the row. Selection: \(workspace.selection)")
        XCTAssertLessThan(elapsed, .milliseconds(400), "Selecting doesn't wait out the double-click time")
        try snapshot(window, "21-row-clicked")
        click(window, x: 200, y: 520)
        let cleared = await wait(2) { workspace.selection.isEmpty }
        XCTAssertTrue(cleared, "A click on empty space below the rows clears the selection")

        // The row moves to In progress and is drawn with the new mark, twice in a row.
        workspace.selection = [target.issue]
        await workspace.setStatus(.progress, for: [target.issue])
        await settle(0.5)
        let moved = try XCTUnwrap(try selectedRowMiddle(window), "The moved row is drawn")
        XCTAssertEqual(try markColor(window, row: moved), "progress", "The moved row shows In progress")
        workspace.selection = [todo[1].issue]
        await workspace.setStatus(.progress, for: [todo[1].issue])
        await settle(0.5)
        let second = try XCTUnwrap(try selectedRowMiddle(window), "The second moved row is drawn")
        XCTAssertEqual(try markColor(window, row: second), "progress", "The second row shows In progress too")
        try snapshot(window, "22-rows-moved")

        // The toast steps aside while a menu is open.
        XCTAssertNotNil(workspace.toast)
        ui.menu = .status
        await settle(0.4)
        try snapshot(window, "23-menu-over-toast")
        ui.menu = nil
        await settle(0.4)

        // Clicking the status mark opens Status beside it; 4 chooses In review.
        workspace.selection = [target.issue]
        await settle(0.4)
        let markRow = try XCTUnwrap(try selectedRowMiddle(window))
        workspace.selection = []
        await settle(0.4)
        click(window, x: 25, y: markRow)
        let anchored = await wait(2) { ui.menu == .status && ui.menuAnchor == target.issue }
        XCTAssertTrue(anchored, "Clicking the status mark opens Status for that row. Menu: \(String(describing: ui.menu))")
        try snapshot(window, "24-status-from-mark")
        await press(window, "4", code: 21)
        let reviewed = await wait { workspace.rows.first { $0.issue == target.issue }?.state == .review }
        XCTAssertTrue(reviewed, "4 in the anchored menu chooses In review")
        await settle(0.5)
        let reviewedRow = try XCTUnwrap(try selectedRowMiddle(window))
        XCTAssertEqual(try markColor(window, row: reviewedRow), "review", "The row is drawn In review")

        await press(window, "\u{1b}", code: 53)
        await press(window, Self.down, code: 125)
        try snapshot(window, "25-keyboard-ring")
        await press(window, "\u{1b}", code: 53)
        try snapshot(window, "26-ring-cleared")
        await app.finish()
    }

    /// A sub-issue names its parent and offers Back; adjacent changes share one line.
    func testSubIssueWayBackAndQuietHistory() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let parent = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let parentDocument = workspace.open(parent.issue)
        await parentDocument.load()
        let child = try XCTUnwrap(parentDocument.plan.first)
        let document = workspace.open(child.issue)
        await document.load()
        for status in [IssueStatus.progress, .review, .progress] { await workspace.setStatus(status, for: [child.issue]) }
        await document.refresh()
        XCTAssertEqual(document.parent?.issue, parent.issue)
        XCTAssertEqual(workspace.backTarget?.id, parent.issue)
        let window = try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "27-sub-issue")
        workspace.goBack()
        await settle(0.4)
        XCTAssertEqual(workspace.activeDocument, parent.issue)
        try snapshot(window, "28-back-to-parent")
        await app.finish()
    }

    /// The toolbar shows the issue's priority and your assignment; a long plan shows five
    /// items and Show all; a nested plan shows its progress; a +1 is a thumbs up.
    func testToolsLongPlanAndReactions() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let parent = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let ui = ListUI()
        let list = try await show(RootView(app: app, ui: ui), CGSize(width: 380, height: 680), "29-list-tools")
        workspace.selection = [parent.issue]
        await settle(0.4)
        try snapshot(list, "30-tools-show-values")
        ui.menu = .more
        await settle(0.4)
        try snapshot(list, "31-more-with-agent")
        ui.menu = nil
        let light = try await show(RootView(app: app, ui: ui), CGSize(width: 520, height: 640), "30b-tools-light", scheme: .light)
        light.orderOut(nil)

        let document = workspace.open(parent.issue)
        await document.load()
        for index in 1...12 {
            let added = await document.addSubIssue(title: "Step \(index)")
            XCTAssertTrue(added)
        }
        let first = try XCTUnwrap(document.plan.first)
        let child = workspace.open(first.issue)
        await child.load()
        let nested = await child.addSubIssue(title: "Nested step")
        XCTAssertTrue(nested)
        workspace.activeDocument = parent.issue
        await document.refresh()
        XCTAssertEqual(document.plan.count, 15)
        XCTAssertEqual(document.plan.first { $0.issue == first.issue }?.nestedPlan?.total, 1)
        if let comment = document.discussion.compactMap({ if case .comment(let c) = $0 { c } else { nil } }).first(where: { _ in true }) {
            await document.react(comment)
        }
        let window = try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "32-long-plan")
        let deeper = try XCTUnwrap(child.plan.first)
        let deeperDocument = workspace.open(deeper.issue)
        await deeperDocument.load()
        XCTAssertEqual(deeperDocument.ancestors.map(\.key), ["COR-128", first.key])
        UserDefaults.standard.set(true, forKey: "properties")
        await settle(0.6)
        try snapshot(window, "32b-sub-sub-issue-path-and-properties")
        UserDefaults.standard.set(false, forKey: "properties")
        workspace.activeDocument = parent.issue
        await settle(0.4)
        window.setContentSize(CGSize(width: 980, height: 760))
        await settle(0.4)
        try snapshot(window, "33-long-plan-wide")
        try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "34-long-plan-light", scheme: .light)
        await app.finish()
    }

    /// Decision 49: filter from what you see, save as a view, switch back and forth, the
    /// formula line, Display, the board and the empty state, all on the real helper.
    func testSavedViews() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        XCTAssertTrue(views.supported)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "40-views-at-rest")

        await views.edit { $0.clauses.append(Clause(.match(field: "label", values: [.string("Sync")]))) }
        await views.edit { $0.grouping = .priority }
        await settle(0.4)
        XCTAssertTrue(views.isEdited)
        XCTAssertEqual(workspace.groups.first?.kind, .priority)
        try snapshot(window, "41-view-edited")

        let saved = await views.saveNew(name: "Sync bugs", scope: .personal)
        XCTAssertEqual(saved, .saved)
        let ref = views.selected
        await settle(0.4)
        try snapshot(window, "42-saved-view")

        // The segment: All, then the saved view's slot, by click.
        click(window, x: 60, y: 91)
        let onAll = await wait(2) { views.selected == .builtin(.all) }
        XCTAssertTrue(onAll, "Clicking All shows All")
        let slot = views.selected == ref
        XCTAssertFalse(slot)
        await workspace.select(ref)
        XCTAssertEqual(workspace.views.current?.name, "Sync bugs")

        await views.edit { $0.layout = "board"; $0.properties = ["key", "priority", "assignee", "labels"] }
        await settle(0.4)
        try snapshot(window, "43-board-narrow")
        window.setContentSize(NSSize(width: 1000, height: 680))
        await settle(0.8)
        try snapshot(window, "44-board")
        window.setContentSize(NSSize(width: 380, height: 680))
        await views.revert()

        await views.edit { $0.clauses.append(Clause(.match(field: "label", values: [.string("Nowhere")]))) }
        await settle(0.4)
        XCTAssertTrue(workspace.rows.isEmpty)
        try snapshot(window, "45-view-empty")
        await views.revert()

        // dev.35: a new view starts from nothing, named in its own tab.
        await views.startNew()
        await settle(0.5)
        XCTAssertTrue(views.isFresh(views.selected))
        try snapshot(window, "46-new-view")
        await views.discardFresh()
        try await show(DisplayPanel(workspace: workspace), CGSize(width: 340, height: 600), "47-display")
        await app.finish()
    }

    /// dev.33: ⌘K closes with Escape and with a click outside it; N starts a new issue
    /// after a click on a tab; the picker and the condition editor read like the app.
    func testCommandsCloseAndNWorks() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "50-list")
        ui.commands = true
        await settle(0.5)
        try snapshot(window, "51-commands")
        await press(window, "\u{1b}", code: 53)
        let escaped = await wait(2) { !ui.commands }
        XCTAssertTrue(escaped, "Escape closes ⌘K")
        ui.commands = true
        await settle(0.5)
        click(window, x: 190, y: 620)
        let clicked = await wait(2) { !ui.commands }
        XCTAssertTrue(clicked, "A click outside closes ⌘K")

        await settle(0.5)
        click(window, x: 175, y: 99)
        let mine = await wait(3) { workspace.views.selected == .builtin(.mine) }
        XCTAssertTrue(mine, "Clicking Mine after ⌘K closed shows Mine")
        await press(window, "n", code: 45)
        let capturing = await wait(2) { ui.capturing }
        XCTAssertTrue(capturing, "N after clicking a tab starts a new issue")
        await press(window, "\u{1b}", code: 53)

        try await show(ChoicePicker(workspace: workspace) { _ in }, CGSize(width: 270, height: 340), "52-filter-picker")
        await workspace.views.edit { $0.add(Clause(.match(field: "label", values: [.string("Sync")]))) }
        try await show(ClauseEditor(workspace: workspace, index: 0) {}, CGSize(width: 260, height: 300), "53-condition-editor")
        try snapshot(window, "54-filter-line")
        await app.finish()
    }

    /// dev.49: a pinned view's name is whole, and a double-click on its tab edits it there.
    /// Return and a click elsewhere save it; Escape doesn't.
    func testTabNamesAreWholeAndEditedInPlace() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        for name in ["Low In Progress", "Waiting for me"] {
            await workspace.select(.builtin(.all))
            await views.edit { $0.grouping = .priority }
            let saved = await views.saveNew(name: name, scope: .personal)
            XCTAssertEqual(saved, .saved)
            views.pin(views.selected)
        }
        let (first, second) = (views.pinned[0], views.pinned[1])
        await workspace.select(.builtin(.all))
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "64-pinned-tabs")
        window.setContentSize(NSSize(width: 620, height: 680))
        await settle(0.4)
        try snapshot(window, "65-pinned-tabs-wide")
        window.setContentSize(NSSize(width: 380, height: 680))
        await settle(0.4)
        XCTAssertEqual(window.contentView?.fittingSize.width ?? 0, 380, accuracy: 1, "The tabs give room back when the window narrows")
        await workspace.select(first)
        await settle(0.6)

        // The view shown is the last tab, just before ⌄.
        doubleClick(window, x: 310, y: 91)
        let editing = await wait(2) { ui.renaming == first && window.firstResponder is NSTextView }
        XCTAssertTrue(editing, "A double-click edits the name in the tab")
        await settle(0.3)
        let editor = try XCTUnwrap(window.firstResponder as? NSTextView)
        XCTAssertEqual(editor.string, "Low In Progress")
        XCTAssertEqual(editor.selectedRange().length, editor.string.utf16.count, "Typing replaces the name")
        try snapshot(window, "66-rename-in-tab")
        await type(window, "Low now")
        await press(window, "\r", code: 36)
        let renamed = await wait(3) { views.name(first) == "Low now" && ui.renaming == nil }
        XCTAssertTrue(renamed, "Return saves the name, got \(views.name(first))")

        await settle(0.6)
        doubleClick(window, x: 310, y: 91)
        _ = await wait(2) { ui.renaming == first && window.firstResponder is NSTextView }
        await settle(0.3)
        await type(window, "Not this")
        await press(window, "\u{1b}", code: 53)
        let left = await wait(2) { ui.renaming == nil }
        XCTAssertTrue(left, "Escape leaves the name")
        XCTAssertEqual(views.name(first), "Low now")
        // The list has the keys back.
        await press(window, "n", code: 45)
        let capturing = await wait(2) { ui.capturing }
        XCTAssertTrue(capturing, "N starts an issue again after naming")
        await press(window, "\u{1b}", code: 53)

        // The menus and ⌘K name in place too; a click on another tab keeps what was typed.
        ui.rename(second, in: workspace)
        let naming = await wait(3) { views.selected == second && window.firstResponder is NSTextView }
        XCTAssertTrue(naming)
        await settle(0.3)
        await type(window, "Mine next")
        click(window, x: 40, y: 91)
        let kept = await wait(3) { views.name(second) == "Mine next" && ui.renaming == nil }
        XCTAssertTrue(kept, "A click elsewhere keeps the typed name, got \(views.name(second))")

        // A preset has no name to edit.
        await settle(0.6)
        doubleClick(window, x: 40, y: 91)
        await settle(0.3)
        XCTAssertNil(ui.renaming)
        await app.finish()
    }

    /// dev.49: the unsaved row is one short line for a new view and for an edited one.
    func testUnsavedRowIsOneLine() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        let ui = ListUI()
        func height() -> CGFloat {
            let host = NSHostingView(rootView: ViewFormula(workspace: workspace, ui: ui)
                .environment(\.look, Look()).frame(width: 380))
            host.layoutSubtreeIfNeeded()
            return host.fittingSize.height
        }
        await views.startNew()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "67-unsaved-new")
        XCTAssertLessThan(height(), 80, "The filter line and one line below it")
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        await settle(0.4)
        try snapshot(window, "68-unsaved-new-filtered")
        views.setName("In flight")
        await views.saveFresh(scope: .personal)
        await views.edit { $0.grouping = .priority }
        await settle(0.4)
        try snapshot(window, "69-unsaved-changes")
        XCTAssertLessThan(height(), 80)
        XCTAssertEqual(Words.unsaved(new: true, savable: true), "Unsaved")
        XCTAssertEqual(Words.unsaved(new: false, savable: true), "Unsaved changes")
        await app.finish()
    }

    /// dev.49: everything the view controls do is in the View menu, dimmed when it can't apply.
    func testViewMenuHasEveryViewControl() async throws {
        guard #available(macOS 14.4, *) else { throw XCTSkip("NSHostingMenu needs macOS 14.4") }
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        let ui = ListUI()
        var revealed = 0
        func menu(_ workspace: WorkspaceModel?) -> NSMenu {
            let menu = NSHostingMenu(rootView: ViewCommands(workspace: workspace, ui: ui) { revealed += 1 })
            menu.update()
            return menu
        }
        func item(_ title: String) throws -> NSMenuItem {
            let items = menu(workspace).items
            return try XCTUnwrap(items.first { $0.title == title }, "\(title) in \(items.map(\.title))")
        }
        func choose(_ title: String, under parent: String? = nil) throws {
            var from = menu(workspace)
            if let parent {
                from = try XCTUnwrap(from.items.first { $0.title == parent }?.submenu, parent)
                from.update()
            }
            let index = try XCTUnwrap(from.items.firstIndex { $0.title == title }, "\(title) in \(from.items.map(\.title))")
            from.performActionForItem(at: index)
        }

        // On All: everything is listed, and what needs a saved or edited view is dimmed.
        let titles = menu(workspace).items.filter { !$0.isSeparatorItem }.map(\.title)
        XCTAssertEqual(titles, ["All", "Mine", "Urgent", "Saved Views", "Filter…", "Group By", "Layout", "Show Done", "Display…",
                                "New View", "Save View", "Save as New View", "Revert View",
                                "Unpin from Tabs", "Rename", "Duplicate", "Share with \(workspace.name)", "Delete…", "Reset Tabs"])
        XCTAssertEqual(try item("All").state, .on)
        XCTAssertEqual(try item("Urgent").keyEquivalent, "3")
        for title in ["Save View", "Save as New View", "Revert View", "Unpin from Tabs", "Rename", "Duplicate", "Delete…", "Reset Tabs"] {
            XCTAssertFalse(try item(title).isEnabled, "\(title) has nothing to act on")
        }

        // dev.57: Mine comes out of the tabs, stays among the views and goes back.
        try choose("Mine")
        let onMine = await wait(3) { views.selected == .builtin(.mine) }
        XCTAssertTrue(onMine)
        XCTAssertFalse(menu(workspace).items.contains { $0.title == "Pin to Tabs" }, "A tab that shows never offers Pin")
        try choose("Unpin from Tabs")
        let out = await wait(3) { views.tabs == [.builtin(.all), .builtin(.urgent)] && views.selected == .builtin(.all) }
        XCTAssertTrue(out, "\(views.tabs)")
        XCTAssertEqual(try item("Urgent").keyEquivalent, "2", "⌘ numbers follow the tabs shown")
        try choose("Mine", under: "Saved Views")
        let back = await wait(3) { views.selected == .builtin(.mine) }
        XCTAssertTrue(back)
        try choose("Pin to Tabs")
        XCTAssertTrue(views.isPinned(.builtin(.mine)))
        try choose("Unpin from Tabs")
        let again = await wait(3) { views.canResetTabs && views.selected == .builtin(.all) }
        XCTAssertTrue(again)
        try choose("Reset Tabs")
        XCTAssertEqual(views.tabs, [.builtin(.all), .builtin(.mine), .builtin(.urgent)])

        try choose("Priority", under: "Group By")
        let grouped = await wait(3) { views.current?.grouping == .priority && views.isEdited }
        XCTAssertTrue(grouped)
        XCTAssertTrue(try item("Save View").isEnabled)
        try choose("Revert View")
        let reverted = await wait(3) { !views.isEdited }
        XCTAssertTrue(reverted)

        try choose("Show Done")
        let done = await wait(3) { workspace.showsClosed }
        XCTAssertTrue(done)
        try choose("Hide Done")
        let hidden = await wait(3) { !workspace.showsClosed }
        XCTAssertTrue(hidden)

        // A saved view: ⌘4, pin, rename in its tab, delete.
        await views.edit { $0.grouping = .priority }
        let saved = await views.saveNew(name: "By weight", scope: .personal)
        XCTAssertEqual(saved, .saved)
        XCTAssertEqual(try item("By weight").keyEquivalent, "4")
        try choose("Pin to Tabs")
        XCTAssertTrue(views.isPinned(views.selected))
        XCTAssertTrue(try item("Unpin from Tabs").isEnabled)
        try choose("Rename")
        XCTAssertEqual(ui.renaming, views.selected)
        ui.renaming = nil
        try choose("Delete…")
        XCTAssertEqual(ui.viewSheet?.id, "delete" + views.selected.id)
        XCTAssertGreaterThan(revealed, 0, "The list window comes forward")
        try choose("Mine")
        let mine = await wait(3) { views.selected == .builtin(.mine) }
        XCTAssertTrue(mine)
        await app.finish()
    }

    /// dev.57: the highlight slides to the next tab and settles there without passing it.
    func testTabHighlightGlides() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let window = try await show(VStack(spacing: 0) {
            ViewSegments(workspace: workspace, ui: ListUI())
            Spacer(minLength: 0)
        }.ignoresSafeArea(), CGSize(width: 380, height: 48), "75-tab-highlight")
        /// The left edge of the raised plate, read just under its top edge, above the names.
        func edge() throws -> Int? {
            let rep = try picture(window)
            return (15..<340).first { color(rep, CGFloat($0), 6, width: 380).r >= 0x11 }
        }
        let start = try XCTUnwrap(edge())
        var edges: [Int] = []
        let watch = Task { @MainActor in
            while !Task.isCancelled {
                if let now = try? edge(), edges.last != now { edges.append(now) }
                try? await Task.sleep(for: .milliseconds(4))
            }
        }
        await workspace.select(.builtin(.urgent))
        await settle(0.8)
        watch.cancel()
        try snapshot(window, "76-tab-highlight-moved")
        XCTAssertGreaterThan(edges.last ?? 0, start + 180, "\(edges)")
        XCTAssertGreaterThan(edges.count, 4, "It slides rather than blinks: \(edges)")
        XCTAssertEqual(edges, edges.sorted(), "It never overshoots")
        await app.finish()
    }

    /// dev.49: ⌘K is as tall as what it found, and eases there in one direction.
    func testCommandsFitTheirResults() async throws {
        XCTAssertEqual(CommandField.height(issues: 0, actions: 0), 52)
        XCTAssertEqual(CommandField.height(issues: 1, actions: 0), 67)
        XCTAssertEqual(CommandField.height(issues: 20, actions: 20), CommandField.tallest)

        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "70-list-before-commands")
        let title = "sync"
        ui.commands = true
        await settle(0.5)
        await type(window, title)
        await settle(0.8)
        try snapshot(window, "71-commands-few-results")
        ui.commands = false

        let panel = try await show(VStack(spacing: 0) {
            CommandField(app: app, workspace: workspace, ui: ui) { _ in }
            Spacer(minLength: 0)
        }.ignoresSafeArea(), CGSize(width: 360, height: 420), "72-commands-panel")
        XCTAssertEqual(try bottom(panel), 41 + CommandField.tallest, accuracy: 2)

        // Watch the results' own height while they narrow to one.
        let row = try XCTUnwrap(workspace.rows.first { $0.key == "COR-124" })
        let results = try XCTUnwrap(scroll(panel.contentView), "The results scroll")
        XCTAssertEqual(results.frame.height, CommandField.tallest, accuracy: 1)
        var heights: [CGFloat] = []
        let watch = Task { @MainActor in
            while !Task.isCancelled {
                if heights.last != results.frame.height { heights.append(results.frame.height) }
                try? await Task.sleep(for: .milliseconds(4))
            }
        }
        await type(panel, row.title)
        await settle(0.8)
        watch.cancel()
        try snapshot(panel, "73-commands-one-result")
        let found = await workspace.find(row.title).count
        XCTAssertEqual(found, 1)
        XCTAssertEqual(heights.last ?? 0, CommandField.height(issues: found, actions: 0), accuracy: 1)
        XCTAssertGreaterThan(heights.count, 3, "It eases rather than jumps: \(heights)")
        XCTAssertEqual(heights, heights.sorted(by: >), "It only gets shorter")
        await type(panel, " zzz")
        await settle(0.8)
        try snapshot(panel, "74-commands-nothing")
        XCTAssertEqual(try bottom(panel), 41 + CommandField.height(issues: 0, actions: 0), accuracy: 2)
        await app.finish()
    }

    /// Recurring cycles in the window: the Cycle menu, the issue header, the footer.
    func testCyclesInTheWindow() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        await workspace.setCycles(true)
        let current = try XCTUnwrap(workspace.currentCycle)
        let row = try XCTUnwrap(workspace.rows.first)
        await workspace.setCycle(current.cycle, for: [row.issue])
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "60-cycles-list")
        workspace.selection = [row.issue]
        ui.menu = .cycle
        await settle(0.4)
        try snapshot(window, "61-cycle-menu")
        ui.menu = nil
        let document = workspace.open(row.issue)
        await document.load()
        workspace.activeDocument = row.issue
        XCTAssertEqual(document.detail?.cycle, current.cycle)
        try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "62-cycle-issue")
        await app.finish()
    }

    /// A chosen Quick capture shortcut is stored on this Mac and registered in place of
    /// Option-Space; reset brings Option-Space back.
    func testQuickCaptureShortcut() async throws {
        let app = try await sample()
        app.general.update { $0.quickCapture = true }
        app.shortcuts.update { $0.quickCaptureKey = 40; $0.quickCaptureModifiers = [.control, .option] }
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.shortcut, Shortcut(keyCode: 40, modifiers: [.option, .control]))
        XCTAssertEqual(QuickCapture.shared.state, .on, "⌃⌥K registered")
        XCTAssertTrue(QuickCapture.shared.shortcut.title.hasPrefix("⌃⌥ "))
        try await show(SettingsView(app: app), CGSize(width: 560, height: 640), "63-shortcut-settings")
        app.shortcuts.update { $0.quickCaptureKey = nil; $0.quickCaptureModifiers = nil }
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.shortcut, .standard)
        app.general.update { $0.quickCapture = false }
        QuickCapture.shared.update(app)
        XCTAssertEqual(QuickCapture.shared.state, .off)
        await app.finish()
    }

    /// Label colors from the workspace palette, in the list, the issue page and Settings.
    func testLabelColors() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        await workspace.setTone("teal", for: "Sync")
        await workspace.setTone("purple", for: "Relay")
        XCTAssertEqual(workspace.tone(of: "Sync"), "teal")
        await workspace.views.edit { $0.properties = ["key", "labels", "priority", "assignee"] }
        let ui = ListUI()
        try await show(RootView(app: app, ui: ui), WindowSize.list, "58-label-colors-list")
        let target = try XCTUnwrap(workspace.rows.first { $0.labels.contains("Sync") })
        let document = workspace.open(target.issue)
        await document.load()
        workspace.activeDocument = target.issue
        try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "59-label-colors-issue")
        await app.finish()
    }

    /// dev.35: creating inside a filtered view shows what the issue takes from the view,
    /// and the issue lands in the view.
    func testCreateInsideAView() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "55-view-before-create")
        await views.edit { definition in
            definition.add(Clause(.match(field: "priority", values: [.string("high")])))
            definition.add(Clause(.match(field: "assignee", values: [.string("me")])))
        }
        let before = workspace.rows.count
        ui.capturing = true
        await settle(0.5)
        try snapshot(window, "56-create-in-view")
        await type(window, "Lands here")
        await press(window, "\r", code: 36)
        let landed = await wait(3) { workspace.rows.count == before + 1 }
        XCTAssertTrue(landed, "The new issue takes the view's values and shows in it")
        XCTAssertEqual(workspace.rows.first { $0.title == "Lands here" }?.priority, "high")
        try snapshot(window, "57-created-in-view")
        await app.finish()
    }

    /// dev.25: a sub-issue dragged past its neighbour lands there through the engine,
    /// and the release doesn't open it.
    func testDragReordersSubIssues() async throws {
        let app = try await sample()
        let workspace = try XCTUnwrap(app.workspace)
        let target = try XCTUnwrap(workspace.rows.first { $0.key == "COR-128" })
        let document = workspace.open(target.issue)
        await document.load()
        workspace.activeDocument = target.issue
        let before = document.plan.map(\.key)
        XCTAssertEqual(before.count, 3)
        let window = try await show(IssueWindow(app: app, ui: ListUI()), CGSize(width: 720, height: 640), "37-before-drag")
        await drag(window, from: CGPoint(x: 300, y: 269), to: CGPoint(x: 300, y: 312))
        let moved = await wait(3) { document.plan.map(\.key) == [before[0], before[2], before[1]] }
        XCTAssertTrue(moved, "Dragging the second sub-issue below the third moves it: \(document.plan.map(\.key))")
        XCTAssertEqual(workspace.activeDocument, target.issue, "Letting go doesn't open the dragged sub-issue")
        try snapshot(window, "38-after-drag")
        await app.finish()
    }

    /// Presses at one point, moves in small steps and lets go at another. Like click(),
    /// the later events are queued first so a control that tracks the mouse finds them.
    private func drag(_ window: NSWindow, from start: CGPoint, to end: CGPoint) async {
        guard let view = window.contentView else { return }
        func event(_ type: NSEvent.EventType, _ at: CGPoint) -> NSEvent? {
            let point = view.convert(NSPoint(x: at.x, y: view.isFlipped ? at.y : view.bounds.height - at.y), to: nil)
            return NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                      windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
                                      pressure: type == .leftMouseUp ? 0 : 1)
        }
        let steps = 14
        var later: [NSEvent] = []
        for step in 1...steps {
            let f = CGFloat(step) / CGFloat(steps)
            if let moved = event(.leftMouseDragged, CGPoint(x: start.x + (end.x - start.x) * f, y: start.y + (end.y - start.y) * f)) {
                later.append(moved)
            }
        }
        if let up = event(.leftMouseUp, end) { later.append(up) }
        guard let down = event(.leftMouseDown, start) else { return }
        for queued in later { NSApp.postEvent(queued, atStart: false) }
        NSApp.sendEvent(down)
        while let queued = NSApp.nextEvent(matching: [.leftMouseDragged, .leftMouseUp], until: Date(), inMode: .default, dequeue: true) {
            NSApp.sendEvent(queued)
            await settle(0.03)
        }
        await settle(0.6)
    }

    /// In an empty workspace New issue opens the title field where the button was.
    func testEmptyWorkspaceCapturesInPlace() async throws {
        let app = AppModel(installation: Installation(executable: helper, home: root.appendingPathComponent("data")),
                           profile: root.appendingPathComponent("profile"))
        await app.start()
        await app.create(name: "Team")
        let workspace = try XCTUnwrap(app.workspace)
        XCTAssertTrue(workspace.rows.isEmpty)
        let ui = ListUI()
        let window = try await show(RootView(app: app, ui: ui), WindowSize.list, "35-empty-workspace")
        // dev.33: filtering an empty workspace still shows only the empty-workspace screen.
        await workspace.views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        await settle(0.4)
        XCTAssertTrue(workspace.hasNoIssues)
        try snapshot(window, "35b-empty-with-filter")
        await workspace.views.revert()
        ui.capturing = true
        await settle(0.4)
        try snapshot(window, "36-capture-in-place")
        // dev.25: Enter creates one issue, it shows at once and the field clears.
        await type(window, "First issue")
        await press(window, "\r", code: 36)
        let shown = await wait(3) { workspace.rows.count == 1 }
        XCTAssertTrue(shown, "Enter shows the new issue at once")
        XCTAssertEqual(workspace.rows.first?.title, "First issue", "Every key typed reaches the field")
        let drawn = await wait(2) { ((try? self.selectedRowMiddle(window)) ?? nil) != nil }
        XCTAssertTrue(drawn, "The new issue is drawn, selected, in place of the empty state")
        try snapshot(window, "36b-first-issue")
        await press(window, "\r", code: 36)
        await settle(0.6)
        XCTAssertEqual(workspace.rows.count, 1, "The field cleared, so a second Enter makes nothing")
        await type(window, "Second issue")
        await press(window, "\r", code: 36)
        let second = await wait(3) { workspace.rows.count == 2 }
        XCTAssertTrue(second, "The field stays open at the top for the next issue")
        try snapshot(window, "36c-second-issue")
        await app.finish()
    }

    /// Types into whatever has focus in the window, one key at a time, with the key codes
    /// of a US keyboard so the list's own key handling sees what a person's keys send.
    private func type(_ window: NSWindow, _ text: String) async {
        let codes: [Character: UInt16] = ["a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9,
                                          "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "o": 31, "u": 32,
                                          "i": 34, "p": 35, "l": 37, "j": 38, "k": 40, "n": 45, "m": 46, " ": 49]
        for character in text {
            let key = String(character)
            let lower = Character(key.lowercased())
            let shift: NSEvent.ModifierFlags = character.isUppercase ? [.shift] : []
            for type in [NSEvent.EventType.keyDown, .keyUp] {
                guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: shift,
                                                   timestamp: ProcessInfo.processInfo.systemUptime,
                                                   windowNumber: window.windowNumber, context: nil, characters: key,
                                                   charactersIgnoringModifiers: String(lower), isARepeat: false,
                                                   keyCode: codes[lower] ?? 0) else { continue }
                NSApp.sendEvent(event)
            }
        }
        await settle(0.2)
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
