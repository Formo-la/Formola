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
        // Under home: macOS temporary paths sit behind /private, which the helper and the
        // preference store resolve differently.
        root = URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(".formola-tests/\(newID())")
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
        XCTAssertEqual(workspace.openCount, workspace.groups.reduce(0) { $0 + $1.count })
        XCTAssertNotNil(workspace.me)
        await app.finish()

        let again = await launch()
        XCTAssertEqual(again.phase, .open)
        XCTAssertEqual(again.workspace?.name, "Core")
        await again.finish()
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

    func testDraftSurvivesRestartThenSaves() async throws {
        let (app, workspace) = try await sample()
        let target = try row(workspace, "COR-127")
        let document = workspace.open(target.issue)
        await document.load()
        document.title = "Show who last changed the title, with the time"
        document.edit(.title)
        try await Task.sleep(for: .milliseconds(600))
        // Quit without committing, as a crash would.
        app.workspace?.stop()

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

    func testAppearancePersistsAndResets() async throws {
        let app = await launch()
        XCTAssertNil(app.appearance.problem)
        app.appearance.update { $0.density = .compact }
        XCTAssertNil(app.appearance.problem)
        let again = await launch()
        XCTAssertTrue(again.appearance.compact)
        again.appearance.reset()
        XCTAssertFalse(again.appearance.compact)
        let third = await launch()
        XCTAssertFalse(third.appearance.compact)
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
        await reopened.check(lost)
        XCTAssertEqual(reopened.pending.map(\.op), [lost], "An absent receipt keeps the intent for review")
        await reopened.retry(lost)
        XCTAssertTrue(reopened.pending.isEmpty)
        XCTAssertEqual(try row(reopened, "COR-124").priority, "low")
        await again.finish()
    }
}
