import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess

/// Journeys through the interface model against the real helper and a fresh
/// synthetic workspace. Nothing here is mocked; every outcome comes from Rust.
@MainActor
final class JourneyTests: XCTestCase {
    private var root: URL!
    private var helper: URL!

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
    }

    override func tearDown() async throws {
        if let root { try? FileManager.default.removeItem(at: root) }
    }

    /// A fresh app process: same data and profile, new helper session.
    private func launch() async -> AppModel {
        let app = AppModel(installation: Installation(executable: helper, home: root.appendingPathComponent("data")),
                           profile: root.appendingPathComponent("profile"))
        await app.start()
        return app
    }

    private func sample() async throws -> (AppModel, WorkspaceModel) {
        let app = await launch()
        XCTAssertEqual(app.phase, .firstRun)
        await app.openSample()
        let workspace = try XCTUnwrap(app.workspace)
        XCTAssertEqual(app.phase, .open)
        return (app, workspace)
    }

    private func row(_ workspace: WorkspaceModel, _ key: String) throws -> IssueRow {
        try XCTUnwrap(workspace.rows.first { $0.key == key }, "\(key) is not in the list")
    }

    func testFirstRunOpensSampleAndReturnsToIt() async throws {
        let (app, workspace) = try await sample()
        XCTAssertEqual(workspace.phase, .ready)
        XCTAssertEqual(workspace.name, "Core")
        XCTAssertEqual(workspace.groups.map(\.status), [.progress, .review, .todo, .backlog])
        XCTAssertEqual(workspace.openCount, workspace.groups.reduce(0) { $0 + ($1.count ?? 0) })
        XCTAssertNotNil(workspace.me)
        await app.finish()

        let again = await launch()
        XCTAssertEqual(again.phase, .open)
        XCTAssertEqual(again.workspace?.name, "Core")
        await again.finish()
    }

    func testPriorityGroupsAcrossPages() async throws {
        let (app, workspace) = try await sample()
        let engine = workspace.engine
        XCTAssertTrue(engine.capabilities.supportsViews)
        let params: [String: Value] = ["query": .object(["groupBy": .string("priority")]), "limit": .integer(1)]
        let first: ListPage = try await engine.call("issue.list", params)
        let counts = try XCTUnwrap(first.counts)
        let buckets = try XCTUnwrap(counts.byPriority)
        XCTAssertEqual(buckets.count, 5)
        XCTAssertEqual(buckets.values.reduce(0, +), counts.total)
        XCTAssertGreaterThan(counts.total, first.items.count)
        var next = params
        next["cursor"] = .string(try XCTUnwrap(first.next))
        let second: ListPage = try await engine.call("issue.list", next)
        XCTAssertEqual(second.counts, counts)
        let legacy: ListPage = try await engine.call("issue.list")
        XCTAssertNil(legacy.counts?.byPriority)
        await app.finish()
    }

    // MARK: Saved views (decision 49)

    private func label(_ name: String) -> Clause { Clause(.match(field: "label", values: [.string(name)])) }

    func testSavedViewJourneyAcrossRestart() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        XCTAssertTrue(views.supported)
        XCTAssertEqual(views.selected, .builtin(.all))
        XCTAssertEqual(views.catalog?.builtin.count, 3)
        XCTAssertFalse(views.isEdited)
        let allOpen = try XCTUnwrap(workspace.openCount)

        // Filter from what you see, then group: an unsaved change to All.
        await views.edit { $0.clauses.append(self.label("Sync")) }
        XCTAssertTrue(views.isEdited)
        XCTAssertFalse(workspace.rows.isEmpty)
        XCTAssertTrue(workspace.rows.allSatisfy { $0.labels.contains("Sync") && $0.state?.isOpen == true })
        XCTAssertLessThan(try XCTUnwrap(workspace.openCount), allOpen)
        await views.edit { $0.grouping = .priority }
        XCTAssertEqual(workspace.groups.first?.kind, .priority)
        let shown = workspace.rows.map(\.issue)

        // Matching the saved definition again clears the change, like an edited document.
        await views.revert()
        XCTAssertFalse(views.isEdited)
        XCTAssertEqual(workspace.openCount, allOpen)
        await views.edit { $0.clauses.append(self.label("Sync")) }
        await views.edit { $0.grouping = .priority }

        let result1 = await views.saveNew(name: "Sync bugs", scope: .personal)

        XCTAssertEqual(result1, .saved)
        let saved = views.selected
        XCTAssertEqual(saved.scope, .personal)
        XCTAssertFalse(views.isEdited)
        XCTAssertFalse(views.isEdited(.builtin(.all)), "Saving consumed the change to All")
        XCTAssertEqual(views.catalog?.personal[saved.id]?.name, "Sync bugs")
        XCTAssertEqual(workspace.rows.map(\.issue), shown, "The saved view runs by reference with the same result")

        await views.edit { $0.order = ["key"] }
        let result2 = await views.save()
        XCTAssertEqual(result2, .saved)
        XCTAssertEqual(views.catalog?.personal[saved.id]?.order, ["key"])
        let result3 = await views.rename(saved, to: "Sync work")
        XCTAssertEqual(result3, .saved)
        XCTAssertEqual(views.selectedName, "Sync work")
        await app.finish()

        // Offline restart: the catalog is the engine's, the last view shown is reopened.
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(reopened.views.selected, saved)
        XCTAssertEqual(reopened.views.current?.name, "Sync work")
        XCTAssertEqual(reopened.views.current?.grouping, .priority)
        XCTAssertTrue(reopened.rows.allSatisfy { $0.labels.contains("Sync") })
        await again.finish()
    }

    func testShareDeleteAndUndo() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await views.edit { $0.clauses.append(self.label("Sync")) }
        let result4 = await views.saveNew(name: "Mine to share", scope: .personal)
        XCTAssertEqual(result4, .saved)
        let personal = views.selected
        XCTAssertTrue(views.canShare)
        let result5 = await views.copy(personal, to: .shared)
        XCTAssertEqual(result5, .saved)
        let shared = views.selected
        XCTAssertEqual(shared.scope, .shared)
        XCTAssertNotEqual(shared.id, personal.id, "Sharing is a copy with a fresh identity")
        XCTAssertEqual(views.catalog?.shared[shared.id]?.name, "Mine to share")
        XCTAssertNotNil(views.catalog?.personal[personal.id], "The personal view stays")

        let result6 = await views.delete(shared)

        XCTAssertEqual(result6, .saved)
        XCTAssertEqual(views.selected, .builtin(.all))
        XCTAssertNil(views.catalog?.shared[shared.id])
        guard case let .restoreView(ref, definition)? = workspace.toast?.action else { return XCTFail("No Undo") }
        await views.restoreDeleted(ref, definition)
        XCTAssertEqual(views.selected, shared)
        XCTAssertEqual(views.catalog?.shared[shared.id]?.name, "Mine to share")

        let result7 = await views.copy(shared, to: .personal)

        XCTAssertEqual(result7, .saved)
        XCTAssertEqual(views.selected.scope, .personal)
        XCTAssertEqual(views.current?.name, "Mine to share", "A personal copy keeps the name")
        await app.finish()
    }

    /// A save over a view changed elsewhere asks which to keep; it never overwrites theirs.
    func testStaleViewSaveKeepsBoth() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await views.edit { $0.clauses.append(self.label("Sync")) }
        let result8 = await views.saveNew(name: "Review", scope: .personal)
        XCTAssertEqual(result8, .saved)
        let ref = views.selected
        await views.edit { $0.grouping = .none }
        let mine = try XCTUnwrap(views.draft)

        // Another window changes the same view through the engine.
        let catalog = try XCTUnwrap(views.catalog)
        var theirs = try XCTUnwrap(catalog.personal[ref.id])
        theirs.name = "Review (theirs)"
        let op = newID()
        let _: WriteReceipt = try await workspace.engine.call("view.put", workspace.engine.write([
            "scope": .string("personal"), "id": .string(ref.id), "expected": .string(catalog.personalRevision),
            "definition": theirs.value], op: op))

        let result2 = await views.save()

        XCTAssertEqual(result2, .stale)
        let conflict = try XCTUnwrap(views.conflict)
        XCTAssertEqual(conflict.mine, mine)
        XCTAssertEqual(conflict.theirs?.name, "Review (theirs)")
        XCTAssertEqual(views.catalog?.personal[ref.id]?.name, "Review (theirs)", "Theirs is untouched")
        XCTAssertEqual(views.draft, mine, "Mine is kept until a choice")

        await views.resolve(keepMine: true)
        XCTAssertNil(views.conflict)
        XCTAssertNotEqual(views.selected, ref)
        XCTAssertEqual(views.current?.grouping, ViewDefinition.Grouping.none)
        XCTAssertEqual(views.catalog?.personal.count, 2)
        await app.finish()
    }

    /// Deleted elsewhere: back to All with a toast, and unsaved changes can be kept.
    func testViewDeletedElsewhereKeepsChanges() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await views.edit { $0.clauses.append(self.label("Sync")) }
        let result9 = await views.saveNew(name: "Gone soon", scope: .personal)
        XCTAssertEqual(result9, .saved)
        let ref = views.selected
        await views.edit { $0.order = ["-key"] }
        let catalog = try XCTUnwrap(views.catalog)
        let _: WriteReceipt = try await workspace.engine.call("view.put", workspace.engine.write([
            "scope": .string("personal"), "id": .string(ref.id), "expected": .string(catalog.personalRevision),
            "definition": .null], op: newID()))
        await views.load()
        XCTAssertEqual(views.selected, .builtin(.all))
        guard case let .saveViewCopy(kept)? = workspace.toast?.action else { return XCTFail("No Save my copy") }
        XCTAssertEqual(kept.order, ["-key"])
        await views.keepCopy(kept)
        XCTAssertEqual(views.selected.scope, .personal)
        XCTAssertNotEqual(views.selected, ref)
        XCTAssertEqual(views.current?.order, ["-key"])
        await app.finish()
    }

    /// Text, hidden buckets, Show Done in a formula and engine totals, never summed rows.
    func testInlineQueryTotalsAndHiddenGroups() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await workspace.setShowDone(true)
        let withDone = try XCTUnwrap(workspace.counts?.total)
        await views.edit { $0.hidden = ["done"] }
        XCTAssertTrue(views.isEdited)
        XCTAssertFalse(workspace.groups.contains { $0.bucket == "done" }, "A hidden bucket has no header")
        XCTAssertLessThan(try XCTUnwrap(workspace.counts?.total), withDone)
        await views.edit { $0.hidden = []; $0.text = "s" }
        let counts = try XCTUnwrap(workspace.counts, "Totals are the engine's, from the page or issue.count")
        XCTAssertEqual(counts.byStatus.values.reduce(0, +), counts.total)
        XCTAssertTrue(workspace.groups.allSatisfy { $0.count != nil })
        await views.edit { $0.grouping = .none }
        XCTAssertEqual(workspace.groups.count, 1)
        XCTAssertEqual(workspace.groups.first?.kind, .flat)
        await workspace.setShowDone(false)
        XCTAssertFalse(workspace.showsClosed)
        XCTAssertTrue(workspace.rows.allSatisfy { $0.state?.isOpen == true })
        await app.finish()
    }

    /// Review findings on the first pass, each against the real helper.
    func testViewEdgesFromReview() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views

        // A hidden status bucket doesn't follow a switch to priority, which the engine refuses.
        await views.edit { $0.hidden = ["todo"] }
        await views.edit { $0.grouping = .priority }
        XCTAssertEqual(views.current?.hidden, [])
        XCTAssertNil(workspace.toast, "The engine accepted the query")
        XCTAssertEqual(workspace.groups.first?.kind, .priority)
        await views.revert()

        // The CLI's way of leaving out Done and Canceled is recognised and removable.
        var cli = try XCTUnwrap(ViewDefinition(.object(["name": .string("CLI"), "query": .object([
            "where": .object(["not": .object(["status": .array([.string("done"), .string("canceled")])])])])])))
        XCTAssertTrue(cli.hidesClosed)
        cli.showClosed(true)
        XCTAssertFalse(cli.hidesClosed)
        XCTAssertNil(cli.filter)

        // Rename never writes over a change made elsewhere since the catalog was read.
        await views.edit { $0.clauses.append(self.label("Sync")) }
        let created = await views.saveNew(name: "Edges", scope: .personal)
        XCTAssertEqual(created, .saved)
        let ref = views.selected
        let catalog = try XCTUnwrap(views.catalog)
        var theirs = try XCTUnwrap(catalog.personal[ref.id])
        theirs.grouping = .priority
        let _: WriteReceipt = try await workspace.engine.call("view.put", workspace.engine.write([
            "scope": .string("personal"), "id": .string(ref.id), "expected": .string(catalog.personalRevision),
            "definition": theirs.value], op: newID()))
        let renamed = await views.rename(ref, to: "Edges renamed")
        XCTAssertEqual(renamed, .stale)
        XCTAssertEqual(views.catalog?.personal[ref.id]?.grouping, .priority, "Their grouping stays")
        let again = await views.rename(ref, to: "Edges renamed")
        XCTAssertEqual(again, .saved, "Against the catalog just read, it saves")
        let same = await views.rename(ref, to: "Edges renamed")
        XCTAssertEqual(same, .saved, "An unchanged name writes nothing")
        // Renaming a view with unsaved changes, then saving them, is no conflict.
        await views.edit { $0.order = ["key"] }
        let renamedEdited = await views.rename(ref, to: "Edges again")
        XCTAssertEqual(renamedEdited, .saved)
        let savedAfterRename = await views.save()
        XCTAssertEqual(savedAfterRename, .saved)
        XCTAssertEqual(views.catalog?.personal[ref.id]?.name, "Edges again")
        XCTAssertEqual(views.catalog?.personal[ref.id]?.order, ["key"])

        // A built-in view restored on launch is shown with its own query.
        await workspace.select(.builtin(.mine))
        let mine = workspace.openCount
        await app.finish()
        let relaunched = await launch()
        let reopened = try XCTUnwrap(relaunched.workspace)
        XCTAssertEqual(reopened.views.selected, .builtin(.mine))
        XCTAssertEqual(reopened.segment, .mine)
        XCTAssertEqual(reopened.openCount, mine)
        await relaunched.finish()
    }

    /// dev.33: one condition per field, the app's status words, grouped choices, and an
    /// empty workspace known as empty whatever is filtered.
    func testFiltersReadPlainlyAndEmptyIsEmpty() async throws {
        let app = await launch()
        await app.create(name: "Empty")
        let workspace = try XCTUnwrap(app.workspace)
        let views = workspace.views
        XCTAssertEqual(workspace.isEmpty, true)
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        XCTAssertTrue(workspace.hasNoIssues, "Filtering an empty workspace is still an empty workspace")
        await views.revert()
        let created = await workspace.create(title: "One")
        guard case .visible = created else { return XCTFail("\(created)") }
        XCTAssertEqual(workspace.isEmpty, false)

        // Picking a status replaces the built-in open filter; a second joins it with "or".
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("todo")]))) }
        await views.edit { $0.add(self.label("Sync")) }
        let clauses = try XCTUnwrap(views.current?.clauses)
        XCTAssertEqual(clauses.count, 2)
        XCTAssertEqual(clauses[0], Clause(.match(field: "status", values: [.string("progress"), .string("todo")])))
        XCTAssertEqual(workspace.hasNoIssues, false)
        await views.edit { $0.only("status", .string("backlog")) }
        XCTAssertEqual(views.current?.clauses.first, Clause(.match(field: "status", values: [.string("backlog")])))

        // The built-in open filter reads in the app's own status words.
        let open = Clause(.match(field: "status", values: ViewDefinition.openStatuses))
        XCTAssertEqual(Words.condition(open, name: workspace.valueName).sentence, "status is not Done or Canceled")

        // Choices come grouped by field, each value once, no field name repeated.
        let choices = workspace.filterChoices("")
        let groups = choices.map(\.group).reduce(into: [String]()) { if $0.last != $1 { $0.append($1) } }
        XCTAssertEqual(groups, ["Status", "Priority", "Assignee", "Cycle", "Parent"])
        XCTAssertEqual(choices.first?.label, "In progress")
        XCTAssertFalse(choices.contains { $0.label.hasPrefix("Status is") })
        let typed = workspace.filterChoices("sync")
        XCTAssertTrue(typed.contains { $0.group == "Label" })
        XCTAssertEqual(typed.last?.group, "Text")
        await app.finish()
    }

    /// dev.35: a new view starts from nothing and is named in place; a status pick always
    /// means "show"; an issue created in a view takes the view's values; pins and recents.
    func testTabsKeepWholeNames() {
        let presets = WorkspaceModel.Segment.allCases.map(ViewRef.builtin)
        let first = ViewRef(.personal, "first"), second = ViewRef(.personal, "second"), third = ViewRef(.shared, "third")
        var needs: [ViewRef: CGFloat] = [presets[0]: 35, presets[1]: 45, presets[2]: 60]
        func widths(_ refs: [ViewRef], kept: ViewRef, room: CGFloat) -> [ViewRef: CGFloat] {
            let tabs = TabLayout.arrange(refs, kept: [kept], room: room, needs: needs)
            XCTAssertEqual(tabs.map(\.ref), refs.filter { ref in tabs.contains { $0.ref == ref } }, "Order never changes")
            XCTAssertEqual(tabs.reduce(0) { $0 + $1.width }, room, accuracy: 0.01, "The tabs fill the line exactly")
            return Dictionary(uniqueKeysWithValues: tabs.map { ($0.ref, $0.width) })
        }
        XCTAssertEqual(widths(presets, kept: presets[0], room: 330), [presets[0]: 110, presets[1]: 110, presets[2]: 110])

        needs[first] = 110; needs[second] = 90; needs[third] = 60
        let all = presets + [first, second, third]
        // Two of three fit whole, and what is left over is shared equally.
        let resting = widths(all, kept: presets[0], room: 320)
        XCTAssertEqual(resting, [presets[0]: 37, presets[1]: 47, presets[2]: 62, first: 112, third: 62],
                       "What doesn't fit leaves the line rather than losing its name")
        // The view shown always has its tab.
        XCTAssertEqual(widths(all, kept: second, room: 320)[second], 96)
        // A wider window fits them all.
        XCTAssertEqual(widths(all, kept: presets[0], room: 700).count, 6)
        // Without the starters, All and the rest fill the line.
        XCTAssertEqual(widths([presets[0], third], kept: presets[0], room: 320), [presets[0]: 160, third: 160])
        XCTAssertEqual(widths([presets[0]], kept: presets[0], room: 320), [presets[0]: 320])
        // Starters wait in ⌄ like any other view; only All and the view shown always stay.
        XCTAssertEqual(widths(all, kept: second, room: 130), [presets[0]: 37.5, second: 92.5])
        // Only a name longer than all the room beside All is shortened.
        needs[first] = 400
        XCTAssertEqual(widths(all, kept: first, room: 320), [presets[0]: 35, first: 285])
    }

    /// dev.57: Mine and Urgent are starter views. They leave the tabs like any pinned view,
    /// stay everywhere else, and one step puts both back at the start.
    func testStarterTabsComeOutAndBack() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        let (all, mine, urgent) = (ViewRef.builtin(.all), ViewRef.builtin(.mine), ViewRef.builtin(.urgent))
        XCTAssertEqual(views.tabs, [all, mine, urgent])
        XCTAssertFalse(views.canResetTabs, "Nothing has been taken out")
        XCTAssertFalse(views.canUnpin(all))
        await views.unpin(all)
        XCTAssertEqual(views.tabs, [all, mine, urgent], "The list goes back to All, so it always stays")

        await views.edit { $0.grouping = .priority }
        let saved = await views.saveNew(name: "By weight", scope: .personal)
        XCTAssertEqual(saved, .saved)
        let own = views.selected
        views.pin(own)

        // Taking out the view shown goes back to All; Mine is still a view.
        await workspace.select(mine)
        await views.unpin(mine)
        XCTAssertEqual(views.tabs, [all, urgent, own])
        XCTAssertEqual(views.selected, all)
        XCTAssertTrue(views.canResetTabs)
        await workspace.select(mine)
        XCTAssertEqual(views.tabs, [all, urgent, own, mine], "The view shown always has a tab")
        XCTAssertEqual(views.current?.name, "Mine")

        // Unsaved changes are never thrown away to close a tab.
        await workspace.select(urgent)
        await views.edit { $0.grouping = .priority }
        await views.unpin(urgent)
        XCTAssertEqual(views.selected, urgent)
        XCTAssertTrue(views.isEdited)
        await views.revert()
        await workspace.select(all)
        XCTAssertEqual(views.tabs, [all, own])

        // Remembered on this Mac, and each goes back to its own place.
        await app.finish()
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace?.views)
        XCTAssertEqual(reopened.tabs, [all, own])
        reopened.pin(urgent)
        XCTAssertEqual(reopened.tabs, [all, urgent, own])
        XCTAssertTrue(reopened.canResetTabs)
        reopened.resetTabs()
        XCTAssertEqual(reopened.tabs, [all, mine, urgent, own], "Your own pins stay where they are")
        XCTAssertFalse(reopened.canResetTabs)
        await again.finish()
    }

    /// Tabs remembered by dev.57 and earlier open with both starters in place.
    func testEarlierTabsStillOpen() async throws {
        let (app, workspace) = try await sample()
        await workspace.select(.builtin(.urgent))
        let file = root.appendingPathComponent("profile/view-\(workspace.engine.workspace).json")
        XCTAssertTrue(FileManager.default.fileExists(atPath: file.path))
        await app.finish()
        try Data(#"{"selected":{"scope":"builtin","id":"mine"},"pinned":[],"recent":[]}"#.utf8).write(to: file)
        let again = await launch()
        let views = try XCTUnwrap(again.workspace?.views)
        XCTAssertEqual(views.selected, .builtin(.mine))
        XCTAssertEqual(views.tabs, WorkspaceModel.Segment.allCases.map(ViewRef.builtin))
        XCTAssertFalse(views.canResetTabs)
        await again.finish()
    }

    func testNewViewsPicksPrefillAndPins() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await views.startNew()
        let everything = try XCTUnwrap(workspace.counts?.total)
        let fresh = views.selected
        XCTAssertTrue(views.isFresh(fresh))
        XCTAssertEqual(views.current?.clauses, [], "A new view starts from nothing")
        XCTAssertTrue(workspace.rows.contains { $0.state == .done }, "Nothing filtered means Done shows too")
        XCTAssertTrue(views.tabs.contains(fresh))
        views.setName("Doing")
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        XCTAssertLessThan(try XCTUnwrap(workspace.counts?.total), everything)
        let saved = await views.saveFresh(scope: .personal)
        XCTAssertEqual(saved, .saved)
        XCTAssertFalse(views.isFresh(views.selected))
        XCTAssertEqual(views.catalog?.personal[views.selected.id]?.name, "Doing")
        let doing = views.selected

        // Discarding a new view returns to the one before.
        await views.startNew()
        await views.discardFresh()
        XCTAssertEqual(views.selected, doing)
        XCTAssertTrue(views.fresh.isEmpty)

        // On All, picking a status shows it; a second joins; "is not" written by the CLI
        // reads and merges as the statuses it shows.
        await workspace.select(.builtin(.all))
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        XCTAssertEqual(views.current?.clauses, [Clause(.match(field: "status", values: [.string("progress")]))])
        let negated = Clause(.match(field: "status", values: [.string("progress")]), negated: true)
        await views.edit { $0.clauses = [negated] }
        XCTAssertEqual(Words.condition(negated, name: workspace.valueName).sentence, "status is not In progress")
        await views.edit { $0.add(Clause(.match(field: "status", values: [.string("progress")]))) }
        XCTAssertEqual(views.current?.clauses ?? [], [], "Showing every status needs no condition")
        await views.revert()

        // A new issue takes the view's values and lands in it.
        await views.edit { definition in
            definition.add(Clause(.match(field: "priority", values: [.string("medium"), .string("high")])))
            definition.add(Clause(.match(field: "assignee", values: [.string("me")])))
            definition.add(Clause(.match(field: "status", values: [.string("review")])))
        }
        let prefill = workspace.prefill()
        XCTAssertEqual(prefill.map(\.field), ["status", "priority", "assignee"])
        XCTAssertEqual(prefill.map(\.label), ["In review", "High", "Me"])
        let created = await workspace.create(title: "Lands in the view", with: prefill)
        guard case let .visible(id) = created else { return XCTFail("\(created)") }
        XCTAssertTrue(workspace.rows.contains { $0.issue == id })
        await views.revert()

        // Pinned and recent views, remembered on this Mac.
        views.pin(doing)
        XCTAssertTrue(views.tabs.contains(doing), "A pinned view stays in the tabs on All")
        XCTAssertEqual(views.recentViews.first, doing)
        await app.finish()
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(reopened.views.pinned, [doing])
        XCTAssertEqual(reopened.views.tabs.prefix(4).last, doing)
        await again.finish()
    }

    /// Label colors live in the workspace palette: set, read back, cleared, kept.
    func testLabelColorsFollowThePalette() async throws {
        let (app, workspace) = try await sample()
        XCTAssertEqual(workspace.tone(of: "Sync"), "neutral")
        XCTAssertEqual(workspace.settings?.owner, true)
        await workspace.setTone("blue", for: "Sync")
        XCTAssertEqual(workspace.tone(of: "Sync"), "blue")
        await workspace.setTone("pink", for: "Unused")
        XCTAssertTrue(workspace.labels.contains("Unused"), "A colored label is offered even before it is used")
        await workspace.setTone("neutral", for: "Unused")
        XCTAssertNil(workspace.settings?.palette?["Unused"])
        await app.finish()
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(reopened.tone(of: "Sync"), "blue", "The palette is the engine's, kept across restart")
        await again.finish()
    }

    /// Recurring cycles: on with a start, the engine's windows, moving an issue in and out,
    /// and dates that can't move while an issue is in a cycle.
    func testRecurringCycles() async throws {
        let (app, workspace) = try await sample()
        XCTAssertTrue(workspace.cycleChoices.isEmpty, "Off: nothing to offer")
        await workspace.setCycles(true)
        XCTAssertEqual(workspace.settings?.cycles.enabled, true)
        XCTAssertEqual(workspace.settings?.cycles.anchor, Words.iso(Date()), "On without a start begins today")
        let current = try XCTUnwrap(workspace.currentCycle)
        XCTAssertEqual(current.cycle, 1)
        XCTAssertGreaterThanOrEqual(workspace.cycleChoices.count, 5)
        let row = try XCTUnwrap(workspace.rows.first)
        await workspace.setCycle(current.cycle, for: [row.issue])
        XCTAssertEqual(workspace.rows.first { $0.issue == row.issue }?.cycle, 1)
        await workspace.setCycles(true, length: 7)
        XCTAssertEqual(workspace.toast?.message, Words.cycleDatesFixed)
        XCTAssertEqual(workspace.settings?.cycles.length, 14)
        await workspace.setCycle(nil, for: [row.issue])
        XCTAssertNil(workspace.rows.first { $0.issue == row.issue }?.cycle)
        await workspace.setCycles(true, length: 7)
        XCTAssertEqual(workspace.settings?.cycles.length, 7)
        await workspace.setCycles(true, anchor: "2020-01-06", length: 7)
        XCTAssertGreaterThan(try XCTUnwrap(workspace.currentCycle).cycle, 300, "A long-running schedule still finds today")
        XCTAssertEqual(Words.dateRange("2026-12-09", "2026-12-22").hasSuffix("22"), true)
        await app.finish()
    }

    func testFormulaReadsAsWords() async throws {
        var definition = try XCTUnwrap(ViewDefinition(.object(["name": .string("X"), "query": .object([:])])))
        definition.clauses = [label("Sync"), Clause(.match(field: "status", values: [.string("done")]), negated: true),
                              Clause(.either([Clause(.match(field: "priority", values: [.string("urgent")])),
                                              Clause(.match(field: "assignee", values: [.null])) ]))]
        definition.grouping = .priority
        definition.order = ["-key"]
        let name: @MainActor (String, Value) -> String = { field, value in
            if field == "assignee", value == .null { return "nobody" }
            if field == "priority" { return Words.priority(value.string ?? "") }
            if field == "status" { return Words.status(value.string ?? "") }
            return value.string ?? ""
        }
        XCTAssertEqual(Words.formula(definition, name: name),
                       "label is Sync · status is not Done · priority is Urgent or assignee is nobody · grouped by priority · by key, reversed")
        XCTAssertEqual(ViewDefinition(definition.value)?.clauses, definition.clauses, "The formula round-trips")
        // A deeper rule from the CLI is kept exactly.
        let deep: Value = .object(["any": .array([.object(["all": .array([.object(["cycleMin": .integer(1)]),
                                                                          .object(["label": .array([.string("red")])])])])])])
        definition.filter = deep
        XCTAssertEqual(definition.clauses.count, 1)
        XCTAssertEqual(definition.filter, deep)
        definition.clauses = definition.clauses
        XCTAssertEqual(definition.filter, deep)
    }

    func testPlanStatusAndPresetBindings() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        XCTAssertEqual(views.catalog?.builtin["all"]?.clauses, [ViewDefinition.openClause])
        for segment in WorkspaceModel.Segment.allCases {
            await workspace.choose(segment)
            XCTAssertEqual(views.query, .string(segment.rawValue))
            await workspace.setShowDone(true)
            var legacy: [String: Value] = ["showDone": .bool(true)]
            if segment == .mine { legacy["assignee"] = .string("me") }
            if segment == .urgent { legacy["priority"] = .string("urgent") }
            let page: ListPage = try await workspace.engine.call("issue.list", legacy)
            XCTAssertEqual(workspace.rows, page.items)
            XCTAssertEqual(workspace.counts, page.counts)
            await workspace.setShowDone(false)
        }
        await views.edit { $0.grouping = .priority; $0.hidden = ["low"] }
        XCTAssertEqual(workspace.boardColumns.map(\.bucket), ["urgent", "high", "medium", "none"])
        XCTAssertEqual(workspace.boardColumns.flatMap(\.rows), workspace.rows)
        XCTAssertEqual(workspace.groups.flatMap(\.rows), workspace.rows)
        await app.finish()
    }

    func testLayoutAndSaveKeepPresetDoneFilter() async throws {
        let (app, workspace) = try await sample()
        let first = try XCTUnwrap(workspace.rows.first)
        let last = try XCTUnwrap(workspace.rows.last)
        await workspace.setStatus(.canceled, for: [first.issue])
        await workspace.setStatus(.done, for: [last.issue])
        await workspace.setShowDone(true)
        let shown = workspace.rows
        XCTAssertFalse(shown.contains { $0.issue == first.issue })
        XCTAssertTrue(shown.contains { $0.issue == last.issue })
        await workspace.views.edit { $0.add(Clause(.match(field: "status", values: [.string("canceled")]))) }
        XCTAssertTrue(workspace.rows.contains { $0.issue == first.issue })
        XCTAssertTrue(workspace.rows.allSatisfy { $0.status == "canceled" })
        await workspace.views.revert()
        await workspace.views.edit { $0.layout = "board" }
        XCTAssertEqual(workspace.rows, shown)
        await workspace.views.saveNew(name: "Open and done", scope: .personal)
        XCTAssertEqual(workspace.rows, shown)
        await workspace.views.edit { $0.add(Clause(.match(field: "status", values: [.string("canceled")]))) }
        XCTAssertTrue(workspace.rows.contains { $0.issue == first.issue })
        XCTAssertTrue(workspace.rows.contains { $0.issue == last.issue })
        await app.finish()
    }

    func testMenuTotalsFollowReloadAheadOfChangeFeed() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await workspace.choose(.urgent)
        await views.saveNew(name: "Menu", scope: .personal)
        let ref = views.selected
        func waitForCount(_ expected: Int) async throws {
            for _ in 0..<60 where views.counts[ref] != expected {
                try await Task.sleep(for: .milliseconds(50))
            }
            XCTAssertEqual(views.counts[ref], expected)
        }
        try await waitForCount(1)
        let target = try XCTUnwrap(workspace.rows.first)
        await workspace.setPriority(.low, for: [target.issue])
        await workspace.reload()
        await workspace.catchUp()
        try await waitForCount(0)
        await app.finish()
    }

    func testBoardReachesTextMatchBeyondEmptyPage() async throws {
        let (app, workspace) = try await sample()
        let engine = workspace.engine
        for index in 0...100 {
            let title = index == 0 ? "farneedle" : "filler"
            let _: WriteReceipt = try await engine.call("issue.create", engine.write([
                "issue": .string(newID()), "fields": .object(["title": .string(title)])], op: newID()))
        }
        await workspace.views.edit { $0.text = "farneedle"; $0.layout = "board" }
        let first: ListPage = try await engine.call("issue.list", ["query": try XCTUnwrap(workspace.views.query)])
        XCTAssertTrue(first.items.isEmpty)
        XCTAssertNotNil(first.next)
        XCTAssertEqual(workspace.boardColumns.flatMap(\.rows).map(\.title), ["farneedle"])
        XCTAssertEqual(workspace.groups.flatMap(\.rows), workspace.rows)
        XCTAssertEqual(workspace.counts?.total, 1)
        await app.finish()
    }

    func testPersonalChangeWithoutIssueFeedRefreshesSelection() async throws {
        let (app, workspace) = try await sample()
        let views = workspace.views
        await views.saveNew(name: "External", scope: .personal)
        let ref = views.selected
        let catalog = try XCTUnwrap(views.catalog)
        let before = workspace.viewSequence
        let oldCursor = try await workspace.engine.run { try $0.status().changeCursor }
        var changed = try XCTUnwrap(catalog.personal[ref.id])
        changed.only("priority", .string("urgent"))
        let _: WriteReceipt = try await workspace.engine.call("view.put", workspace.engine.write([
            "scope": .string("personal"), "id": .string(ref.id), "expected": .string(catalog.personalRevision),
            "definition": changed.value], op: newID()))
        await workspace.catchUp()
        let updated = try await workspace.engine.run { try $0.status() }
        XCTAssertEqual(updated.changeCursor, oldCursor)
        XCTAssertNotEqual(workspace.viewSequence, before)
        XCTAssertEqual(workspace.rows.map(\.priority), ["urgent"])
        XCTAssertEqual(workspace.counts?.total, 1)
        await app.finish()
    }

    func testSegmentsUseEngineQueries() async throws {
        let (app, workspace) = try await sample()
        let all = try XCTUnwrap(workspace.openCount)
        await workspace.choose(.mine)
        XCTAssertTrue(workspace.rows.allSatisfy { $0.assignee == workspace.me?.person })
        XCTAssertLessThan(try XCTUnwrap(workspace.openCount), all)
        await workspace.choose(.urgent)
        XCTAssertTrue(workspace.rows.allSatisfy { $0.priority == "urgent" })
        await app.finish()
    }

    func testToolsPersistAcrossRestartAndUndo() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-124")
        await workspace.setPriority(.urgent, for: [target.issue])
        XCTAssertEqual(workspace.toast?.message, "Priority of COR-124 set to Urgent")
        XCTAssertEqual(try row(workspace, "COR-124").priority, "urgent")

        await workspace.setStatus(.done, for: [target.issue])
        XCTAssertNil(workspace.rows.first { $0.key == "COR-124" }, "Done leaves the open list")
        await workspace.setShowDone(true)
        XCTAssertEqual(try row(workspace, "COR-124").status, "done")
        XCTAssertEqual(workspace.groups.last?.status, .done)
        await workspace.setShowDone(false)
        guard case let .undo(intents)? = workspace.toast?.action else { return XCTFail("Status change offers Undo") }
        await workspace.undo(intents)
        XCTAssertEqual(try row(workspace, "COR-124").status, "todo")
        await app.finish()

        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(try row(reopened, "COR-124").priority, "urgent")
        XCTAssertEqual(try row(reopened, "COR-124").status, "todo")
        await again.finish()
    }

    /// Every menu marks what is set already. Picking that is an ordinary click, not a mistake.
    func testPickingWhatIsSetAlreadyChangesNothing() async throws {
        let (app, workspace) = try await sample()
        await workspace.setCycles(true)
        let due = try XCTUnwrap(Words.civil("2027-01-04"))
        let full = try row(workspace, "COR-124").issue
        await workspace.assign(workspace.me, for: [full])
        await workspace.setDue(due, for: [full])
        await workspace.setCycle(1, for: [full])
        let bare = try XCTUnwrap(workspace.rows.first { $0.assignee == nil && $0.due == nil && $0.issue != full })
        let settings = try XCTUnwrap(workspace.settings)
        let before = workspace.rows
        workspace.dismissToast()

        for issue in [full, bare.issue] {
            let row = try XCTUnwrap(workspace.rows.first { $0.issue == issue })
            let saved = await workspace.setStatus(try XCTUnwrap(row.state), for: [issue])
            XCTAssertEqual(saved, 0, "Nothing was done, so Done makes no sound")
            await workspace.setPriority(try XCTUnwrap(row.level), for: [issue])
            await workspace.assign(workspace.person(row.assignee), for: [issue])
            await workspace.setDue(row.due.flatMap(Words.civil), for: [issue])
            await workspace.setCycle(row.cycle, for: [issue])
        }
        await workspace.setCycles(true, anchor: settings.cycles.anchor, length: settings.cycles.length)
        XCTAssertNil(workspace.toast?.message)
        XCTAssertEqual(workspace.rows, before)
        XCTAssertEqual(workspace.settings?.revision, settings.revision)

        // With several selected, only those that differ change, and Undo knows which.
        let other = try XCTUnwrap(workspace.rows.first { $0.state != .todo })
        let saved = await workspace.setStatus(.todo, for: [full, other.issue])
        XCTAssertEqual(saved, 1)
        XCTAssertEqual(workspace.toast?.message, "\(other.key) moved to Todo")
        XCTAssertEqual(workspace.rows.first { $0.issue == full }, before.first { $0.issue == full })
        guard case let .undo(intents)? = workspace.toast?.action else { return XCTFail("A change offers Undo") }
        XCTAssertEqual(intents.map(\.issue), [other.issue])
        await app.finish()
    }

    /// Someone changes their mind while the first pick is still being saved. The last one counts.
    func testPicksTakeTurns() async throws {
        let (app, workspace) = try await sample()
        await workspace.setCycles(true)
        let all = workspace.rows.map(\.issue)
        XCTAssertGreaterThan(all.count, 4)
        await workspace.setCycle(1, for: all)
        await workspace.setPriority(.low, for: all)
        func isOnItsWay(_ shown: (IssueRow) -> Bool) async {
            let end = Date(timeIntervalSinceNow: 10)
            while !workspace.rows.contains(where: shown), Date() < end { await Task.yield() }
            XCTAssertTrue(workspace.rows.contains(where: shown))
            XCTAssertFalse(workspace.rows.allSatisfy(shown))
        }
        let cycles = Task { await workspace.setCycle(2, for: all) }
        await isOnItsWay { $0.cycle == 2 }
        await workspace.setCycle(1, for: all)
        XCTAssertEqual(workspace.rows.map(\.cycle), all.map { _ in 1 })
        XCTAssertEqual(workspace.toast?.message, "Saved \(all.count) changes.")
        await cycles.value
        let priorities = Task { await workspace.setPriority(.high, for: all) }
        await isOnItsWay { $0.level == .high }
        await workspace.setPriority(.low, for: all)
        XCTAssertEqual(workspace.rows.map(\.level), all.map { _ in .low })
        await priorities.value

        // Another issue doesn't wait for them, and leaving waits for everyone.
        for number in 0..<12 { _ = await workspace.create(title: "Issue \(number)") }
        let many = Array(workspace.rows.map(\.issue).dropFirst())
        let other = try XCTUnwrap(workspace.rows.first)
        let tab = workspace.open(many[3])
        let crowd = Task { await workspace.setPriority(.urgent, for: many) }
        await isOnItsWay { $0.level == .urgent }
        await workspace.setPriority(.high, for: [other.issue])
        XCTAssertEqual(workspace.rows.first { $0.issue == other.issue }?.level, .high)
        XCTAssertFalse(workspace.rows.allSatisfy { $0.level == .urgent || $0.issue == other.issue }, "The others are still on their way")
        await crowd.value
        XCTAssertEqual(tab.detail?.level, .urgent, "An open tab shows it once all of it is saved")
        let again = Task { await workspace.setPriority(.low, for: many) }
        await isOnItsWay { $0.level == .low }
        let behind = Task { await workspace.setDue(Words.civil("2027-01-04"), for: many) }
        for _ in 0..<3 { await Task.yield() }
        let home = try XCTUnwrap(app.registrations.first { $0.workspace == workspace.engine.workspace })
        await app.closeToFirstRun()
        await app.open(home)
        let back = try XCTUnwrap(app.workspace)
        let kept = back.rows.filter { many.contains($0.issue) }
        XCTAssertEqual(kept.count, many.count)
        XCTAssertTrue(kept.allSatisfy { $0.level == .low && $0.due == "2027-01-04" })
        await again.value
        await behind.value
        await app.finish()
    }

    func testLabelsAreAddedOnce() async throws {
        let (app, workspace) = try await sample()
        let row = try row(workspace, "COR-124")
        await workspace.setLabel("one", on: true, for: row)
        workspace.dismissToast()
        await workspace.setLabel("one", on: true, for: row)
        XCTAssertNil(workspace.toast?.message)
        async let two: Void = workspace.toggleLabel("two", for: row)
        async let three: Void = workspace.toggleLabel("three", for: row)
        _ = await (two, three)
        let labels = try self.row(workspace, "COR-124").labels
        XCTAssertEqual(Set(labels), Set(row.labels + ["one", "two", "three"]))
        await workspace.toggleLabel("two", for: try self.row(workspace, "COR-124"))
        XCTAssertFalse(try self.row(workspace, "COR-124").labels.contains("two"))
        await app.finish()
    }

    func testStaleRevisionIsRejectedAndRefreshed() async throws {
        let (app, workspace) = try await sample()
        let old = try row(workspace, "COR-123")
        // Another client changes the issue first.
        let op = newID()
        let _: WriteReceipt = try await workspace.engine.call("issue.update", workspace.engine.write([
            "issue": .string(old.issue), "expected": .string(old.revision),
            "patch": .object(["priority": .string("low")])], op: op))
        await workspace.update([old.issue], ["priority": .string("high")]) { _ in "unused" }
        XCTAssertEqual(workspace.toast?.message, Words.stale)
        XCTAssertEqual(try row(workspace, "COR-123").priority, "low", "The engine's value stands")
        await app.finish()
    }

    func testCreateDeleteAndRestore() async throws {
        let (app, workspace) = try await sample()
        let blank = await workspace.create(title: "   ")
        XCTAssertEqual(blank, .failed(Words.blankTitle))

        let created = await workspace.create(title: "Write the release notes")
        guard case let .visible(issue) = created else { return XCTFail("Created issue shows in its group") }
        XCTAssertEqual(workspace.selection, [issue])
        let fresh = try XCTUnwrap(workspace.rows.first { $0.issue == issue })
        XCTAssertEqual(fresh.status, "todo")

        let preview = try await workspace.previewDelete(fresh)
        XCTAssertEqual(preview.total, 1)
        await workspace.delete(fresh, preview: preview)
        XCTAssertNil(workspace.rows.first { $0.issue == issue })
        let trash = try await workspace.trash()
        let trashed = try XCTUnwrap(trash.first { $0.issue == issue })
        let recovery = try XCTUnwrap(trashed.recovery)
        XCTAssertTrue(recovery.restorable)
        XCTAssertNotNil(recovery.deleted)
        let restored = await workspace.restore(trashed)
        XCTAssertTrue(restored)
        XCTAssertNotNil(workspace.rows.first { $0.issue == issue })
        await app.finish()
    }

    /// dev.25: in a new, empty workspace each Enter must show its issue at once.
    func testCreateInEmptyWorkspaceShowsAtOnce() async throws {
        let app = await launch()
        await app.create(name: "Testing")
        let workspace = try XCTUnwrap(app.workspace)
        XCTAssertEqual(workspace.phase, .ready)
        XCTAssertTrue(workspace.rows.isEmpty)
        for (count, title) in ["First", "Second", "Third"].enumerated() {
            let created = await workspace.create(title: title)
            guard case let .visible(id) = created else { return XCTFail("\(title): \(created)") }
            XCTAssertEqual(workspace.rows.count, count + 1)
            XCTAssertTrue(workspace.rows.contains { $0.issue == id })
            XCTAssertEqual(workspace.selection, [id])
        }
        await app.finish()
    }

    func testNamePictureAndDeviceStayWithThePerson() async throws {
        let app = await launch()
        await app.create(name: "First")
        let first = try XCTUnwrap(app.workspace)
        XCTAssertTrue(try XCTUnwrap(first.me).unnamed)
        XCTAssertFalse(first.avatars.isEmpty)
        let blank = await app.setMyName("  ")
        XCTAssertFalse(blank)
        let named = await app.setMyName(" Ada ")
        XCTAssertTrue(named)
        let picture = try XCTUnwrap(first.avatars.last)
        let pictured = await app.setMyPicture(picture)
        XCTAssertTrue(pictured)
        XCTAssertEqual(first.me?.name, "Ada")
        XCTAssertEqual(first.me?.avatar, picture.avatar)
        XCTAssertEqual(first.me?.color, picture.color)
        XCTAssertEqual(app.deviceName, "This Mac")
        app.setDeviceName("Desk")

        // A new workspace starts with the same introduction. The first keeps its own.
        await app.create(name: "Second")
        XCTAssertEqual(app.workspace?.name, "Second")
        XCTAssertEqual(app.workspace?.me?.name, "Ada")
        XCTAssertEqual(app.workspace?.me?.avatar, picture.avatar)
        await app.setMyName("A. Lovelace")
        await app.setMyPicture(nil)

        // One that couldn't be made introduces nobody, and the open one stays.
        await app.create(name: String(repeating: "long ", count: 60))
        XCTAssertNotNil(app.notice)
        XCTAssertEqual(app.workspace?.name, "Second")
        await app.finish()

        let again = await launch()
        XCTAssertEqual(again.workspace?.me?.name, "A. Lovelace")
        XCTAssertNil(again.workspace?.me?.avatar)
        XCTAssertEqual(again.deviceName, "Desk")
        let registration = try XCTUnwrap(again.registrations.first { $0.name == "First" })
        await again.open(registration)
        XCTAssertEqual(again.workspace?.me?.name, "Ada")
        XCTAssertEqual(again.workspace?.me?.avatar, picture.avatar)

        // The sample's made-up person keeps their own name, and becomes nobody's introduction.
        await again.openSample()
        let someone = try XCTUnwrap(again.workspace?.me?.name)
        XCTAssertNotEqual(someone, "A. Lovelace")
        await again.setMyName("A sample person")
        XCTAssertEqual(again.introduction.values.name, "A. Lovelace")
        await again.finish()
    }

    func testDraftSurvivesRestartThenSaves() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-127")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Show who last changed the title, with the time"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(600))
        // Quit without committing, as a crash would.
        await app.workspace?.stop()

        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        let recovered = reopened.open(target.issue)
        await recovered.load()
        XCTAssertEqual(recovered.title, "Show who last changed the title, with the time")
        XCTAssertEqual(recovered.saveState, .unsaved)
        await recovered.commit(.title, .enter)
        XCTAssertEqual(recovered.saveState, .saved)
        XCTAssertEqual(recovered.detail?.title, "Show who last changed the title, with the time")
        await again.finish()

        let third = await launch()
        XCTAssertEqual(try row(try XCTUnwrap(third.workspace), "COR-127").title, "Show who last changed the title, with the time")
        await third.finish()
    }

    func testPauseCommitsTitle() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Restore focus after capture and search"
        document.edit(.title)
        for _ in 0..<60 where document.saveState != .saved || document.detail?.title != document.title {
            try await Task.sleep(for: .milliseconds(100))
        }
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Restore focus after capture and search")
        await app.finish()
    }

    func testOpeningACopyAlwaysUsesAFreshWorkspace() async throws {
        let registry = Installation(executable: helper, home: root.appendingPathComponent("data"))
        let source = try registry.create(name: "Source")
        let app = await launch()
        await app.closeToFirstRun()
        let bad = root.appendingPathComponent("invalid.archive")
        try Data("invalid".utf8).write(to: bad)
        await app.importCopy(from: bad, archive: true)
        XCTAssertEqual(app.phase, .firstRun)
        XCTAssertNotNil(app.notice)
        XCTAssertNil(app.workspace)
        var ids = Set([source.workspace])
        for archive in [false, true] {
            let file = root.appendingPathComponent(archive ? "selected.archive" : "saved.formola")
            try registry.saveCopy(archive ? .archive : .portable, workspace: source.workspace, to: file)
            let original = try Data(contentsOf: file)
            await app.importCopy(from: file, archive: archive)
            XCTAssertEqual(app.phase, .open)
            XCTAssertNil(app.notice)
            let opened = try XCTUnwrap(app.workspace)
            XCTAssertTrue(ids.insert(opened.engine.workspace).inserted)
            XCTAssertEqual(try Data(contentsOf: file), original)
            await app.importCopy(from: file, archive: archive)
            XCTAssertTrue(app.workspace === opened)
            XCTAssertEqual(app.registrations.count, ids.count)
            await app.closeToFirstRun()
        }
        let next = await launch()
        XCTAssertTrue(ids.contains(try XCTUnwrap(next.workspace).engine.workspace))
        XCTAssertNotEqual(next.workspace?.engine.workspace, source.workspace)
        await next.finish()
    }

    /// dev.25: a copy opens from inside an open workspace; a bad file brings the old one back.
    func testOpenCopyFromAnOpenWorkspace() async throws {
        let registry = Installation(executable: helper, home: root.appendingPathComponent("data"))
        let source = try registry.create(name: "Source")
        let file = root.appendingPathComponent("saved.formola")
        try registry.saveCopy(.portable, workspace: source.workspace, to: file)
        let (app, sample) = try await sample()
        let core = sample.engine.workspace
        let bad = root.appendingPathComponent("invalid.archive")
        try Data("invalid".utf8).write(to: bad)
        await app.openCopy(from: bad, archive: true)
        let back = try XCTUnwrap(app.workspace)
        XCTAssertEqual(back.engine.workspace, core, "The open workspace comes back")
        XCTAssertNotNil(back.toast, "and says why the copy didn't open")
        XCTAssertEqual(app.phase, .open)
        await app.openCopy(from: file, archive: false)
        let copy = try XCTUnwrap(app.workspace)
        XCTAssertNotEqual(copy.engine.workspace, core)
        XCTAssertNotEqual(copy.engine.workspace, source.workspace)
        XCTAssertEqual(copy.name, "Source")
        XCTAssertTrue(app.registrations.contains { $0.workspace == core }, "The sample is still in the list")
        await app.finish()
    }

    func testStatusReportsConfirmedChanges() async throws {
        let (app, workspace) = try await sample()
        let row = try XCTUnwrap(workspace.rows.first)
        let saved = await workspace.setStatus(.done, for: [row.issue])
        XCTAssertEqual(saved, 1)
        await app.finish()
    }

    func testAppearancePersistsAndResets() async throws {
        let app = await launch()
        XCTAssertNil(app.appearance.problem)
        app.appearance.update { $0.density = .compact; $0.scheme = .dark }
        XCTAssertNil(app.appearance.problem)
        let again = await launch()
        XCTAssertTrue(again.appearance.compact)
        XCTAssertEqual(again.appearance.values.scheme, .dark)
        again.appearance.reset()
        XCTAssertFalse(again.appearance.compact)
        let third = await launch()
        XCTAssertFalse(third.appearance.compact)
        XCTAssertNil(third.appearance.values.scheme)
    }

    func testPlusOneAndTabsSurviveRestart() async throws {
        let (app, workspace) = try await sample()
        let first = try row(workspace, "COR-128")
        let second = try row(workspace, "COR-127")
        let document = workspace.open(first.issue)
        await document.load()
        workspace.open(second.issue)
        workspace.activeDocument = first.issue
        let comment = try XCTUnwrap(document.discussion.compactMap { entry -> Comment? in
            if case let .comment(comment) = entry { comment } else { nil }
        }.first)
        await document.react(comment)
        let after = try XCTUnwrap(document.discussion.compactMap { entry -> Comment? in
            if case let .comment(found) = entry, found.comment == comment.comment { found } else { nil }
        }.first)
        XCTAssertEqual(after.plusOne.contains(try XCTUnwrap(workspace.me).person), !comment.plusOne.contains(workspace.me!.person))
        await app.finish()

        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(reopened.documents.map(\.id), [first.issue, second.issue])
        XCTAssertEqual(reopened.activeDocument, first.issue)
        await again.finish()
    }

    func testPlanEditing() async throws {
        let (app, workspace) = try await sample()
        let parent = try row(workspace, "COR-128")
        let document = workspace.open(parent.issue)
        await document.load()
        let before = document.plan.map(\.key)
        XCTAssertEqual(before.count, 3)

        await document.move(try XCTUnwrap(document.plan.last), by: -1)
        XCTAssertEqual(document.plan.map(\.key), [before[0], before[2], before[1]])

        let added = await document.addSubIssue(title: "Tests for stacked codes")
        XCTAssertTrue(added)
        XCTAssertEqual(document.plan.last?.title, "Tests for stacked codes")
        XCTAssertEqual(document.plan.count, 4)

        let first = try XCTUnwrap(document.plan.first)
        await document.removeFromPlan(first)
        XCTAssertFalse(document.plan.contains { $0.issue == first.issue })
        let detached = try await workspace.engine.call("issue.get", ["issue": .string(first.issue)], as: IssueDetail.self)
        XCTAssertNil(detached.parent, "Removing from the plan keeps the issue")
        await app.finish()
    }

    /// Opening a sub-issue from its parent names the parent, and Back returns to it.
    func testSubIssueLeadsBackToParent() async throws {
        let (app, workspace) = try await sample()
        let parent = try row(workspace, "COR-128")
        let parentDocument = workspace.open(parent.issue)
        await parentDocument.load()
        XCTAssertNil(parentDocument.parent)
        XCTAssertNil(workspace.backTarget, "Nothing to go back to yet")

        let child = try XCTUnwrap(parentDocument.plan.first)
        XCTAssertEqual(child.plan, Progress(done: 0, total: 0))
        XCTAssertNil(child.nestedPlan)
        let childDocument = workspace.open(child.issue)
        await childDocument.load()
        XCTAssertEqual(childDocument.parent?.issue, parent.issue)
        XCTAssertEqual(childDocument.parent?.key, "COR-128")
        XCTAssertEqual(workspace.backTarget?.id, parent.issue)

        workspace.goBack()
        XCTAssertEqual(workspace.activeDocument, parent.issue)
        XCTAssertNil(workspace.backTarget, "Back doesn't bounce between two issues")

        // A Done sub-issue isn't in the list; changing it reads it first instead of skipping it.
        XCTAssertFalse(workspace.rows.contains { $0.issue == child.issue })
        await workspace.close(child.issue)
        await workspace.setStatus(.review, for: [child.issue])
        let changed = try await workspace.engine.call("issue.get", ["issue": .string(child.issue)], as: IssueDetail.self)
        XCTAssertEqual(changed.state, .review)
        workspace.open(parent.issue)

        // Closing the active tab returns to the issue shown before it.
        workspace.open(child.issue)
        await workspace.close(child.issue)
        XCTAssertEqual(workspace.activeDocument, parent.issue)
        await app.finish()
    }

    /// Start work sends and promises only what changes. A +1 adds no change line. A plan
    /// item with its own plan says so.
    func testStartWorkReactionsAndNestedPlans() async throws {
        let (app, workspace) = try await sample()
        let me = try XCTUnwrap(workspace.me)
        let created = await workspace.create(title: "Fresh work")
        guard case .visible(let issue) = created else { return XCTFail("Created outside the list") }
        func current() throws -> IssueRow { try XCTUnwrap(workspace.rows.first { $0.issue == issue }) }
        XCTAssertEqual(workspace.startWorkChange(try current()), .moveAndAssign)
        await workspace.setStatus(.progress, for: [issue])
        XCTAssertEqual(workspace.startWorkChange(try current()), .assign)
        XCTAssertEqual(Words.startWork("X-1", .assign), "Assigns X-1 to you. It's already in progress.")
        await workspace.startWork(try current())
        XCTAssertEqual(try current().assignee, me.person)
        XCTAssertEqual(workspace.startWorkChange(try current()), .nothing)
        let revision = try current().revision
        await workspace.startWork(try current())
        XCTAssertEqual(try current().revision, revision, "Nothing to change sends nothing")
        XCTAssertEqual(workspace.toast?.message, "\(try current().key) is already in progress and assigned to you.")

        let document = workspace.open(issue)
        await document.load()
        document.reply = "Looks right."
        await document.send()
        let lines = document.timeline.count
        let comment = try XCTUnwrap(document.discussion.compactMap { if case .comment(let c) = $0 { c } else { nil } }.first)
        await document.react(comment)
        await document.refresh()
        XCTAssertEqual(document.timeline.count, lines, "A +1 shows on the comment, not as a change line")

        let added = await document.addSubIssue(title: "Child")
        XCTAssertTrue(added)
        let child = try XCTUnwrap(document.plan.first)
        let childDocument = workspace.open(child.issue)
        await childDocument.load()
        let grandchild = await childDocument.addSubIssue(title: "Grandchild")
        XCTAssertTrue(grandchild)
        await document.refresh()
        XCTAssertEqual(document.plan.first { $0.issue == child.issue }?.nestedPlan, Progress(done: 0, total: 1))
        let projected: Page<IssueRow> = try await workspace.engine.call("plan.list", ["issue": .string(issue)])
        XCTAssertEqual(projected.items.first?.plan, Progress(done: 0, total: 1))
        XCTAssertEqual(Words.childPlan(Progress(done: 0, total: 1)), "1 sub-issue, none done")
        await app.finish()
    }

    /// A sub-issue added under a plan item from another tab shows on the parent without
    /// reopening it; the item opens in place; a grandchild knows its whole path.
    func testPlanTreeFollowsChangesAndPathIsKnown() async throws {
        let (app, workspace) = try await sample()
        let root = try row(workspace, "COR-128")
        let rootDocument = workspace.open(root.issue)
        await rootDocument.load()
        let item = try XCTUnwrap(rootDocument.plan.first { $0.nestedPlan == nil })
        let itemDocument = workspace.open(item.issue)
        await itemDocument.load()
        let added = await itemDocument.addSubIssue(title: "Deeper")
        XCTAssertTrue(added)
        XCTAssertEqual(rootDocument.plan.first { $0.issue == item.issue }?.nestedPlan?.total, 1, "The parent tab learns of the new level")
        await workspace.setStatus(.review, for: [item.issue])
        XCTAssertEqual(rootDocument.plan.first { $0.issue == item.issue }?.state, .review, "Its plan row follows the item's status")
        await rootDocument.loadChildren(of: item.issue)
        let grandchild = try XCTUnwrap(rootDocument.children[item.issue]?.first)
        XCTAssertEqual(grandchild.title, "Deeper")
        let grandchildDocument = workspace.open(grandchild.issue)
        await grandchildDocument.load()
        XCTAssertEqual(grandchildDocument.ancestors.map(\.key), ["COR-128", item.key])
        XCTAssertEqual(grandchildDocument.parent?.issue, item.issue)
        await app.finish()
    }

    /// Several changes in a row read as one line in the Discussion, with each kept.
    func testAdjacentChangesShareOneLine() async throws {
        let (app, workspace) = try await sample()
        let created = await workspace.create(title: "Make the screen bigger")
        guard case .visible(let issue) = created else { return XCTFail("Created outside the list: \(created)") }
        for status in [IssueStatus.progress, .review, .progress] { await workspace.setStatus(status, for: [issue]) }
        await workspace.setPriority(.high, for: [issue])
        let document = workspace.open(issue)
        await document.load()
        XCTAssertEqual(document.history.count, 5, "Creation and four changes are all kept")
        guard document.timeline.count == 2, case let .changes(_, first) = document.timeline[0],
              case let .changes(_, rest) = document.timeline[1] else {
            return XCTFail("Expected creation and one line of changes: \(document.timeline.map(\.id))")
        }
        XCTAssertEqual(Words.changes(first), "created the issue")
        XCTAssertEqual(rest.count, 4)
        XCTAssertEqual(Words.changes(rest), "changed the status and the priority")

        document.reply = "Checked on a small screen."
        await document.send()
        await workspace.setStatus(.done, for: [issue])
        await document.refresh()
        XCTAssertEqual(document.timeline.count, 4, "A comment ends a run of changes")
        await app.finish()
    }

    func testOwnCommentEditDeleteAndRestore() async throws {
        let (app, workspace) = try await sample()
        let document = workspace.open(try row(workspace, "COR-128").issue)
        await document.load()
        func comments() -> [Comment] {
            document.discussion.compactMap { if case let .comment(comment) = $0 { comment } else { nil } }
        }
        let mine = try XCTUnwrap(comments().first(where: document.mine))
        let theirs = try XCTUnwrap(comments().first { !document.mine($0) })
        document.change(theirs)
        XCTAssertNil(document.edits[theirs.comment], "Only its author can change a comment")
        // The engine says so too, whatever a window offers.
        let op = newID()
        let refused = await workspace.send("comment.update", workspace.engine.write([
            "issue": .string(document.id), "expected": .string(theirs.revision), "comment": .string(theirs.comment),
            "issueRevision": .string(try XCTUnwrap(document.detail).revision), "body": .string("Not mine to change")], op: op),
            op: op, summary: "Edit a comment", issue: document.id)
        guard case .failed(let reason as Failure) = refused else { return XCTFail("\(refused)") }

        XCTAssertEqual(reason.kind, .denied)
        XCTAssertEqual(reason.outcome, "unchanged")
        XCTAssertEqual(reason.recovery, "review_access")
        XCTAssertFalse(reason.retryable)
        XCTAssertFalse(workspace.pending.contains { $0.op == op })
        XCTAssertEqual(Words.failure(reason), "You don't have permission to do that here.")

        document.change(mine)
        document.type("Checked: the recovered title is right.", in: mine)
        await document.save(mine)
        XCTAssertNil(document.edits[mine.comment], "It is saved, so nobody is changing it any more")
        let updated = try XCTUnwrap(comments().first { $0.comment == mine.comment })
        XCTAssertEqual(updated.body, "Checked: the recovered title is right.")

        await document.delete(updated)
        XCTAssertFalse(comments().contains { $0.comment == mine.comment }, "A deleted comment leaves the Discussion")
        XCTAssertTrue(comments().contains { $0.comment == theirs.comment }, "Other comments still load")
        guard case let .restoreComment(_, comment, revision)? = workspace.toast?.action else { return XCTFail("Delete offers Undo") }
        await document.restore(comment: comment, revision: revision)
        XCTAssertTrue(comments().contains { $0.comment == mine.comment })
        await app.finish()
    }

    /// Another writer changes the title while I type. The commit is stale, typing goes on
    /// being kept, and Keep my text saves my version on top of theirs.
    func testStaleDraftKeepMyText() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Restore focus after capture, mine"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(400))
        let fresh = try await workspace.engine.call("issue.get", ["issue": .string(target.issue)], as: IssueDetail.self)
        let _: WriteReceipt = try await workspace.engine.call("issue.update", workspace.engine.write([
            "issue": .string(target.issue), "expected": .string(fresh.revision),
            "patch": .object(["title": .string("Restore focus after capture, theirs")])], op: newID()))
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.detail?.title, "Restore focus after capture, theirs")

        document.title = "Restore focus after capture, mine and more"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(400))
        XCTAssertEqual(document.saveState, .stale, "Typing during review stays in the draft")

        await document.keepDraft()
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Restore focus after capture, mine and more")
        await app.finish()
    }

    /// Someone else's change to the open issue, as sync brings it.
    private func change(_ issue: String, in workspace: WorkspaceModel, _ patch: [String: Value]) async throws {
        let fresh = try await workspace.engine.call("issue.get", ["issue": .string(issue)], as: IssueDetail.self)
        let _: WriteReceipt = try await workspace.engine.call("issue.update", workspace.engine.write([
            "issue": .string(issue), "expected": .string(fresh.revision), "patch": .object(patch)], op: newID()))
    }

    /// Everything typed so far is saved, and the issue has moved on since. Typing again is
    /// no conflict with anybody.
    func testTypingAgainStartsFromWhatIsShown() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "A first title"
        document.edit(.title)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .saved)
        let moved = await workspace.setStatus(.review, for: [target.issue])
        XCTAssertEqual(moved, 1)
        document.title = "A second title"
        document.edit(.title)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .saved)

        try await change(target.issue, in: workspace, ["title": .string("Their title")])
        await document.refresh()
        XCTAssertEqual(document.title, "Their title")
        document.title = "Their title, and mine"
        document.edit(.title)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Their title, and mine")

        try await change(target.issue, in: workspace, ["title": .string("Their last title")])
        await app.finish()
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace).open(target.issue)
        await reopened.load()
        XCTAssertEqual(reopened.title, "Their last title", "A saved draft never hides a newer title")
        await again.finish()
    }

    /// My own other changes to the issue come between typing and saving. None of them is
    /// a change by someone else.
    func testMyOwnChangeDoesNotInterruptTyping() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Typed before the status changed"
        document.edit(.title)
        document.body = "Typed as well"
        document.edit(.body)
        try await Task.sleep(for: .milliseconds(400))
        await workspace.setStatus(.review, for: [target.issue])
        document.reply = "And a comment"
        await document.send()
        await document.commit(.title, .enter)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Typed before the status changed")
        XCTAssertEqual(document.detail?.body, "Typed as well")
        XCTAssertEqual(document.detail?.status, "review")
        await app.finish()
    }

    /// Quits, and opens the app and the issue again.
    private func reopen(_ app: AppModel, _ issue: String) async throws -> (AppModel, WorkspaceModel, IssueDocument) {
        await app.finish()
        let again = await launch()
        let workspace = try XCTUnwrap(again.workspace)
        let document = workspace.open(issue)
        await document.load()
        return (again, workspace, document)
    }

    private func type(_ text: String, in document: IssueDocument) {
        document.body = text
        document.edit(.body)
    }

    /// Whatever someone else does to the issue while I type, every letter is there after
    /// quitting right behind the last one. Only their own text for the same field needs a choice.
    func testEveryLetterIsThereAfterQuitting() async throws {
        var (app, workspace) = try await sample()
        let theirs = "Their description"
        let moments: [(String, String, (IssueDocument) async throws -> Void)] = [
            ("COR-123", "it shows", { await $0.refresh() }),
            ("COR-124", "it doesn't show yet", { _ in }),
            ("COR-125", "the choice is open", {
                await $0.commit(.body, .blur)
                XCTAssertEqual($0.saveState, .stale)
                XCTAssertEqual($0.detail?.body, theirs, "The card shows what stands there now")
            })]
        for (key, moment, wait) in moments {
            let target = try row(workspace, key)
            var document = workspace.open(target.issue)
            await document.load()
            type("Mine", in: document)
            try await Task.sleep(for: .milliseconds(100))
            try await change(target.issue, in: workspace, ["title": .string("Their title"), "body": .string(theirs)])
            try await wait(document)
            type("Mine, and more", in: document)
            try await Task.sleep(for: .milliseconds(400))
            type("Mine, and more, to the end", in: document)
            (app, workspace, document) = try await reopen(app, target.issue)
            XCTAssertEqual(document.body, "Mine, and more, to the end", moment)
            XCTAssertEqual(document.saveState, .stale, moment)
            XCTAssertEqual(document.staleFields, [.body], moment)
            XCTAssertEqual(document.title, "Their title", moment)
            XCTAssertEqual(document.detail?.body, theirs, moment)
            await document.keepDraft()
            XCTAssertEqual(document.saveState, .saved, moment)
            XCTAssertEqual(document.detail?.body, "Mine, and more, to the end", moment)
        }
        // With another title only, quitting saves it.
        let target = try row(workspace, "COR-127")
        var document = workspace.open(target.issue)
        await document.load()
        type("Mine", in: document)
        try await Task.sleep(for: .milliseconds(100))
        try await change(target.issue, in: workspace, ["title": .string("Their title")])
        type("Mine, and more", in: document)
        (app, workspace, document) = try await reopen(app, target.issue)
        XCTAssertEqual(document.detail?.title, "Their title")
        XCTAssertEqual(document.detail?.body, "Mine, and more")
        XCTAssertEqual(document.saveState, .saved)
        await app.finish()
    }

    /// A status or a priority is in nobody's way, neither someone else's that isn't on screen
    /// yet nor my own right before the first letter.
    func testAnotherFieldNeverInterruptsTheFirstLetter() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        let moving = Task { await workspace.setStatus(.review, for: [target.issue]) }
        await Task.yield()
        type("Mine", in: document)
        let moved = await moving.value
        XCTAssertEqual(moved, 1)
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(document.saveState, .unsaved)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.status, "review")
        try await change(target.issue, in: workspace, ["priority": .string("urgent")])
        document.title = "My title"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(document.saveState, .unsaved)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "My title")
        XCTAssertEqual(document.detail?.body, "Mine")
        XCTAssertEqual(document.detail?.priority, "urgent")
        await app.finish()
    }

    /// Their text came just before my first letter, so I never saw it. It is still there
    /// after I typed on, quit, came back and left the field.
    func testMineNeverReplacesATextIDidNotSee() async throws {
        var (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        var document = workspace.open(target.issue)
        await document.load()
        try await change(target.issue, in: workspace, ["body": .string("Their description")])
        type("Mine", in: document)
        try await Task.sleep(for: .milliseconds(100))
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.detail?.body, "Their description")
        type("Mine, and more", in: document)
        (app, workspace, document) = try await reopen(app, target.issue)
        XCTAssertEqual(document.body, "Mine, and more")
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.detail?.body, "Their description")
        // Two fields: only the one with their text in it is given up.
        document.title = "My title"
        document.edit(.title)
        await document.useLatest()
        XCTAssertEqual(document.body, "Their description")
        XCTAssertEqual(document.title, "My title")
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "My title")
        XCTAssertEqual(document.detail?.body, "Their description")
        await app.finish()
    }

    /// Another device moves the issue to Trash while I type. My text outlives that and a
    /// restart, and is saved as soon as the issue is back.
    func testTypingGoesOnWhileTheIssueIsInTrash() async throws {
        var (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        var document = workspace.open(target.issue)
        await document.load()
        type("Mine", in: document)
        try await Task.sleep(for: .milliseconds(100))
        let fresh = try await workspace.engine.call("issue.get", ["issue": .string(target.issue)], as: IssueDetail.self)
        let preview: DeletePreview = try await workspace.engine.call("issue.deletePreview", [
            "action": .string("delete"), "issue": .string(target.issue), "limit": .integer(100)])
        let _: WriteReceipt = try await workspace.engine.call("issue.delete", workspace.engine.write([
            "issue": .string(target.issue), "expected": .string(fresh.revision), "scopeDigest": .string(preview.scopeDigest),
            "viewSequence": .string(preview.viewSequence)], op: newID()))
        await document.commit(.body, .blur)
        XCTAssertTrue(document.isInTrash)
        XCTAssertEqual(document.saveState, .unsaved)
        XCTAssertEqual(document.body, "Mine")
        type("Mine, and more", in: document)
        (app, workspace, document) = try await reopen(app, target.issue)
        XCTAssertTrue(document.isInTrash)
        XCTAssertEqual(document.body, "Mine, and more")
        XCTAssertEqual(document.saveState, .unsaved)
        await document.putBack()
        XCTAssertFalse(document.isInTrash)
        XCTAssertEqual(document.body, "Mine, and more")
        let end = Date(timeIntervalSinceNow: 10)
        while document.saveState != .saved, Date() < end { try await Task.sleep(for: .milliseconds(50)) }
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.body, "Mine, and more")
        await app.finish()
    }

    /// The app went away with half a description. Meanwhile someone else named the issue
    /// anew. That name isn't mine to put back.
    func testARestoredDraftHoldsOnlyWhatWasTyped() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.body = "Half a description"
        document.edit(.body)
        try await Task.sleep(for: .milliseconds(400))
        try await change(target.issue, in: workspace, ["title": .string("Their title")])
        workspace.engine.close()

        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace).open(target.issue)
        await reopened.load()
        XCTAssertEqual(reopened.title, "Their title")
        XCTAssertEqual(reopened.body, "Half a description")
        XCTAssertEqual(reopened.saveState, .unsaved)
        await reopened.commit(.body, .blur)
        XCTAssertEqual(reopened.saveState, .saved)
        XCTAssertEqual(reopened.detail?.title, "Their title")
        XCTAssertEqual(reopened.detail?.body, "Half a description")
        await app.finish()
        await again.finish()
    }

    /// The other change isn't on screen yet when mine is saved. Rust says whether it was to
    /// the same text: only then is there anything to choose.
    func testOnlyTheSameTextNeedsAChoice() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.body = "My description"
        document.edit(.body)
        try await Task.sleep(for: .milliseconds(100))
        try await change(target.issue, in: workspace, ["priority": .string("urgent")])
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.body, "My description")
        XCTAssertEqual(document.detail?.priority, "urgent")

        document.body = "My description, longer"
        document.edit(.body)
        try await Task.sleep(for: .milliseconds(100))
        try await change(target.issue, in: workspace, ["body": .string("Their description")])
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.staleFields, [.body])
        XCTAssertEqual(document.body, "My description, longer")
        await document.keepDraft()
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.body, "My description, longer")
        await app.finish()
    }

    /// The first letters are still on their way to the engine when someone else's title
    /// arrives. They were typed over the old one, so there is something to choose.
    func testTheFirstLettersNeverReplaceATitleNobodySaw() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        try await change(target.issue, in: workspace, ["title": .string("Their title")])
        document.title = "Mine"
        document.edit(.title)
        await document.refresh()
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.detail?.title, "Their title")
        XCTAssertEqual(document.title, "Mine")
        document.title = "Mine, and more"
        document.edit(.title)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.saveState, .stale, "Typing on is no answer")
        await document.useLatest()
        XCTAssertEqual(document.title, "Their title")
        XCTAssertEqual(document.saveState, .saved)
        document.title = "Mine after all"
        document.edit(.title)
        await document.commit(.title, .enter)
        XCTAssertEqual(document.detail?.title, "Mine after all")
        await app.finish()
    }

    /// Once everything is saved and the issue is closed, no copy of its text stays behind.
    func testClosingAnIssueLeavesNoDraft() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.body = "Saved, and then closed"
        document.edit(.body)
        await document.commit(.body, .blur)
        XCTAssertEqual(try drafts(), [target.issue])
        await workspace.close(target.issue)
        XCTAssertEqual(try drafts(), [])
        XCTAssertTrue(workspace.documents.isEmpty)
        await app.finish()
    }

    /// The issues whose text the engine keeps apart from the workspace.
    private func drafts() throws -> [String] {
        let files = FileManager.default.enumerator(at: root.appendingPathComponent("data"), includingPropertiesForKeys: nil)
        let all = (files?.allObjects as? [URL] ?? []).filter { $0.deletingLastPathComponent().lastPathComponent.hasPrefix(".drafts-") }
        XCTAssertFalse(all.isEmpty, "The folder for them has another name")
        return all.map(\.lastPathComponent).filter { UUID(uuidString: $0) != nil }
    }

    func testStaleDraftUseLatest() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.body = "My description"
        document.edit(.body)
        try await Task.sleep(for: .milliseconds(400))
        let fresh = try await workspace.engine.call("issue.get", ["issue": .string(target.issue)], as: IssueDetail.self)
        let _: WriteReceipt = try await workspace.engine.call("issue.update", workspace.engine.write([
            "issue": .string(target.issue), "expected": .string(fresh.revision),
            "patch": .object(["body": .string("Their description")])], op: newID()))
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.staleFields, [.body])
        await document.useLatest()
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.body, "Their description")
        await app.finish()

        // The discarded draft does not come back.
        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace).open(target.issue)
        await reopened.load()
        XCTAssertEqual(reopened.body, "Their description")
        XCTAssertEqual(reopened.saveState, .saved)
        await again.finish()
    }

    /// A stopped helper refuses before sending: nothing is journaled, work stops and Reopen recovers.
    func testStoppedHelperAndReopen() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-124")
        workspace.engine.close()
        try await Task.sleep(for: .milliseconds(200))
        await workspace.setPriority(.urgent, for: [target.issue])
        XCTAssertTrue(workspace.disconnected)
        XCTAssertTrue(workspace.pending.isEmpty, "A refused write is not left pending")
        XCTAssertNotEqual(workspace.toast?.message, Words.lostReply)
        await app.reopen()
        let reopened = try XCTUnwrap(app.workspace)
        XCTAssertFalse(reopened.disconnected)
        await reopened.setPriority(.urgent, for: [target.issue])
        XCTAssertEqual(try row(reopened, "COR-124").priority, "urgent")
        await app.finish()
    }

    func testQuickCaptureSettingPersists() async throws {
        let app = await launch()
        XCTAssertFalse(app.general.quickCapture, "Quick capture starts off")
        XCTAssertTrue(app.general.update { $0.quickCapture = true })
        let again = await launch()
        XCTAssertTrue(again.general.quickCapture)
        again.general.reset()
        let third = await launch()
        XCTAssertFalse(third.general.quickCapture)
    }

    func testEscapeRestoresConfirmedTitle() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Something else"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(400))
        await document.escape(.title)
        XCTAssertEqual(document.title, target.title)
        XCTAssertEqual(document.saveState, .saved)
        await app.finish()
    }

    /// Typing straight after opening, while the first load is still running, keeps the text.
    func testTypingDuringOpenIsKept() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-123")
        let document = workspace.open(target.issue)
        document.title = "Typed before the load finished"
        document.edit(.title)
        await document.load()
        XCTAssertEqual(document.title, "Typed before the load finished")
        XCTAssertNotEqual(document.saveState, .saved)
        await document.escape(.title)
        XCTAssertEqual(document.title, target.title)
        XCTAssertEqual(document.saveState, .saved)
        await app.finish()
    }

    func testCommentAppearsInDiscussion() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-128")
        let document = workspace.open(target.issue)
        await document.load()
        let before = document.discussion.count
        document.reply = "The server recalculates now."
        await document.send()
        XCTAssertEqual(document.reply, "")
        XCTAssertTrue(document.discussion.contains { entry in
            if case let .comment(comment) = entry { return comment.body == "The server recalculates now." }
            return false
        })
        XCTAssertGreaterThan(document.discussion.count, before)
        await app.finish()
    }

    func testJournalChecksTheOriginalOperation() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-124")
        // A write whose reply was lost after it committed.
        let committed = newID()
        let params = workspace.engine.write(["issue": .string(target.issue), "expected": .string(target.revision),
                                             "patch": .object(["priority": .string("high")])], op: committed)
        let journal = Journal(directory: root.appendingPathComponent("profile"), workspace: workspace.engine.workspace)
        try journal.add(PendingWrite(op: committed, incarnation: workspace.engine.incarnation, method: "issue.update",
                                     params: params, summary: "Set priority of COR-124 to High"))
        let _: WriteReceipt = try await workspace.engine.call("issue.update", params)
        // A write that never reached the engine.
        let lost = newID()
        let fresh = try await workspace.engine.call("issue.get", ["issue": .string(target.issue)], as: IssueDetail.self)
        try journal.add(PendingWrite(op: lost, incarnation: workspace.engine.incarnation, method: "issue.update",
                                     params: workspace.engine.write(["issue": .string(target.issue),
                                                                     "expected": .string(fresh.revision),
                                                                     "patch": .object(["priority": .string("low")])], op: lost),
                                     summary: "Set priority of COR-124 to Low"))
        await app.finish()

        let again = await launch()
        let reopened = try XCTUnwrap(again.workspace)
        XCTAssertEqual(Set(reopened.pending.map(\.op)), [committed, lost])
        await reopened.check(committed)
        XCTAssertEqual(reopened.toast?.message, "The change was saved: Set priority of COR-124 to High.")
        await reopened.retry(lost)
        XCTAssertTrue(reopened.pending.contains { $0.op == lost }, "Send again does nothing before Check again")
        XCTAssertEqual(try row(reopened, "COR-124").priority, "high")
        await reopened.check(lost)
        XCTAssertEqual(reopened.pending.map(\.op), [lost], "An absent receipt keeps the intent for review")
        await reopened.retry(lost)
        XCTAssertTrue(reopened.pending.isEmpty)
        XCTAssertEqual(try row(reopened, "COR-124").priority, "low")
        await again.finish()
    }
}
