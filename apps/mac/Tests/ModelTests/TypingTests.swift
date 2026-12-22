import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Whatever someone types is still there afterwards: when a save fails or its answer is lost,
/// when the helper stops, when their tab, their window or the whole issue goes away, and when
/// something else changed the same text. The engine is the real one.
@MainActor
final class TypingTests: Journeys {
    private var folder: URL!
    private var keeper: Keeper!

    override func setUp() async throws {
        guard let tools = Mac.tools else { throw XCTSkip("Set TEST_HELPER, TEST_SYNC_WORKER and TEST_SYNC_RELAY") }
        folder = try privateFolder()
        keeper = try Keeper(tools.helper, in: folder)
    }

    override func tearDown() async throws {
        try await super.tearDown()
        if let folder { try? FileManager.default.removeItem(at: folder) }
    }

    /// Someone with one open issue.
    private func desk() async throws -> (Mac, AppModel, WorkspaceModel, IssueDocument) {
        let (mac, app) = try await mac("Desk", helper: keeper.helper)
        _ = try await create(app)
        let workspace = try XCTUnwrap(app.workspace)
        let document = workspace.open(try await issue(app, "Plan the trip"))
        await document.load()
        return (mac, app, workspace, document)
    }

    private func type(_ text: String, _ field: DraftField = .body, in document: IssueDocument, composing: Bool = false) {
        if field == .title { document.title = text } else { document.body = text }
        document.edit(field, composing: composing)
    }

    private func stored(_ document: IssueDocument) async throws -> IssueDetail {
        try await document.engine.call("issue.get", ["issue": .string(document.id)])
    }

    /// What the engine keeps of the text nobody saved.
    private func waiting(_ document: IssueDocument) async throws -> DraftCheckpoint.Text? {
        let id = document.id
        return try await document.engine.run { try $0.draft(issue: id) }.draft
    }

    /// The same issue after Formola was quit and opened again.
    private func reopened(_ app: AppModel, _ id: String) async throws -> (WorkspaceModel, IssueDocument) {
        let next = try await relaunch(app)
        let workspace = try XCTUnwrap(next.workspace)
        let document = workspace.open(id)
        await document.load()
        return (workspace, document)
    }

    private func change(_ document: IssueDocument, _ patch: [String: Value], in app: AppModel) async throws {
        try await edit(app, "issue.update", ["issue": .string(document.id), "expected": .string(try await stored(document).revision),
                                             "patch": .object(patch)])
    }

    // MARK: A save that fails

    func testASaveThatDidNotHappenIsTriedAgain() async throws {
        let (_, _, workspace, document) = try await desk()
        try keeper.next("commit", .refused("busy"))
        type("Plan the trip to Rome", .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .failed("Formola is busy with another change. Try again in a moment."))
        let before = try await stored(document)
        XCTAssertEqual(before.title, "Plan the trip")
        // Nothing is unclear about it, so it is just text that waits.
        let kept = try await waiting(document)
        XCTAssertNil(kept?.pending)
        XCTAssertEqual(kept?.title, "Plan the trip to Rome")
        try await until("it is saved a moment later") { document.saveState == .saved }
        let after = try await stored(document)
        XCTAssertEqual(after.title, "Plan the trip to Rome")
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty)
    }

    func testEscapeAfterASaveThatDidNotHappen() async throws {
        let (_, app, workspace, document) = try await desk()
        try keeper.next("commit", .refused("storage"))
        type("Plan the trip to Rome", .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .failed("Storage is full. Copy your draft before closing."))
        await document.escape(.title)
        XCTAssertEqual(document.title, "Plan the trip")
        XCTAssertEqual(document.saveState, .saved)
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty, "Nothing is left that the tab would have to stay for")
        let next = try await relaunch(app)
        XCTAssertEqual(next.workspace?.rows.map(\.title), ["Plan the trip"])
        XCTAssertEqual(next.workspace?.documents.count, 0)
    }

    /// The helper saved it and stopped before it could say so.
    func testASaveWhoseAnswerIsLostHappenedOnce() async throws {
        let (_, app, workspace, document) = try await desk()
        try keeper.next("commit", .unanswered)
        type("Plan the trip to Rome", .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .uncertain)
        XCTAssertTrue(workspace.disconnected)
        await app.reopen()
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Plan the trip to Rome")
        XCTAssertEqual(document.history.filter { $0.changed.contains("title") }.count, 2, "Creating it and one change")
    }

    // MARK: The helper stops

    func testTypingGoesOnAfterTheHelperStopped() async throws {
        let (_, app, workspace, document) = try await desk()
        type("The train leaves at nine.", in: document)
        await document.commit(.body, .blur)
        workspace.engine.close()
        type("The train leaves at nine. Then the museum.", in: document)
        try await until("Formola noticed") { workspace.disconnected }
        let stopped = "Formola's helper stopped. Reopen the workspace to continue."
        XCTAssertEqual(document.saveState, .failed(stopped))
        workspace.show(stopped)
        await app.reopen()
        XCTAssertNil(workspace.toast, "There is a helper again")
        try await until("it is saved") { document.saveState == .saved }
        // The next one stops in the middle of a command. Nobody can say what became of it.
        try keeper.next("draft", .stopped)
        type("The train leaves at nine. Then the museum, and", in: document)
        try await until("Formola noticed") { workspace.disconnected }
        type("The train leaves at nine. Then the museum, and a walk.", in: document)
        document.reply = "Who brings the tickets?"
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .uncertain)
        await app.reopen()
        XCTAssertTrue(app.workspace === workspace && workspace.documents.first === document, "Everything on screen stays")
        XCTAssertEqual(document.body, "The train leaves at nine. Then the museum, and a walk.")
        XCTAssertEqual(document.reply, "Who brings the tickets?")
        try await until("it is saved") { document.saveState == .saved }
        let now = try await stored(document), kept = try await waiting(document)
        XCTAssertEqual(now.body, "The train leaves at nine. Then the museum, and a walk.")
        XCTAssertEqual(kept?.notes.map(\.text), ["Who brings the tickets?"])
        // Opening the workspace that is already open changes nothing about it.
        let registration = try XCTUnwrap(app.registrations.first)
        let same = await app.open(registration)
        XCTAssertTrue(same && app.workspace === workspace)
    }

    /// Someone chooses another workspace, and only the window has their last letters.
    func testLeavingAfterTheHelperStopped() async throws {
        let (_, app, workspace, document) = try await desk()
        try keeper.next("draft", .stopped)
        type("A thought", in: document)
        try await until("Formola noticed") { workspace.disconnected }
        await app.closeToFirstRun()
        XCTAssertEqual(app.phase, .firstRun)
        let registration = try XCTUnwrap(app.registrations.first)
        let opened = await app.open(registration)
        XCTAssertTrue(opened)
        let again = try XCTUnwrap(app.workspace?.open(document.id))
        await again.load()
        XCTAssertEqual(again.body, "A thought")
    }

    // MARK: Text the engine can't take

    func testTextThatIsTooLongStaysUntilItsWriterDecides() async throws {
        let (_, app, workspace, document) = try await desk()
        // The engine keeps the first one and can't save it. The second doesn't even reach it.
        for (size, loose) in [(60_000, false), (300_000, true)] {
            type(String(repeating: "x", count: size), in: document)
            await document.commit(.body, .blur)
            XCTAssertEqual(document.saveState, .failed("Formola can't save this text. It may be too long."), "\(size)")
            await workspace.close(document.id)
            XCTAssertEqual(workspace.documents.count, 1)
            XCTAssertNotNil(workspace.toast)
            let end = await app.looseEnd()
            XCTAssertEqual(end?.id, loose ? document.id : nil)
        }
        // Nobody leaves the workspace over its head either.
        await app.closeToFirstRun()
        XCTAssertEqual(app.phase, .open)
        type("Short enough", in: document)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty)
        XCTAssertNil(workspace.toast, "What was said about it is over")
    }

    func testABlankTitleSaysSo() async throws {
        let (_, _, _, document) = try await desk()
        type("   ", .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .failed(Words.blankTitle))
    }

    // MARK: Closing

    func testAReplyOutlivesItsTab() async throws {
        let (_, app, workspace, document) = try await desk()
        document.reply = "Three paragraphs I was about to send"
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty)
        let (next, again) = try await reopened(app, document.id)
        XCTAssertEqual(again.reply, "Three paragraphs I was about to send")
        await again.send()
        XCTAssertEqual(again.reply, "")
        XCTAssertEqual(again.comments.map(\.body), ["Three paragraphs I was about to send"])
        await next.close(document.id)
        let kept = try await waiting(again)
        XCTAssertNil(kept, "Nothing is kept of what was sent")
    }

    func testWhatIsWrittenForADeletedIssueIsKept() async throws {
        let (_, app, workspace, document) = try await desk()
        document.reply = "Three paragraphs I was about to send"
        type("A thought", in: document)
        try keeper.lose([document.id])
        _ = try await issue(app, "Anything else that changes")
        XCTAssertTrue(workspace.documents.isEmpty)
        let kept = try await waiting(document)
        XCTAssertEqual(kept?.notes.map(\.text), ["Three paragraphs I was about to send"])
        XCTAssertEqual(kept?.body, "A thought")
    }

    /// The issue was deleted for good while Formola was closed.
    func testTheStartSaysWhereTheTextWent() async throws {
        let (_, app, _, document) = try await desk()
        type("A thought", in: document, composing: true)
        await document.store()
        try keeper.lose([document.id])
        try keeper.keep([["issue": .string(document.id), "key": .string("COR-1"), "title": .string("Plan the trip"),
                          "body": .string("A thought")]])
        let next = try await relaunch(app)
        XCTAssertEqual(next.workspace?.documents.count, 0)
        XCTAssertEqual(next.workspace?.toast?.message, "COR-1 was deleted for good. What you wrote there last is in Trash.")
    }

    // MARK: Input methods

    func testNothingHalfComposedIsSaved() async throws {
        let (_, app, workspace, document) = try await desk()
        type("Plan the trip to ky", .title, in: document, composing: true)
        await workspace.close(document.id)
        let row = try await stored(document)
        XCTAssertEqual(row.title, "Plan the trip")
        XCTAssertEqual(workspace.documents.count, 1, "It isn't finished, so its tab stays")
        // No input method composes there any more after Formola was closed.
        let (next, again) = try await reopened(app, document.id)
        XCTAssertEqual(again.title, "Plan the trip to ky")
        await again.commit(.title, .blur)
        XCTAssertEqual(again.saveState, .saved)
        await next.close(document.id)
        XCTAssertTrue(next.documents.isEmpty)
    }

    // MARK: Letters typed while something runs

    func testLettersTypedMeanwhileStay() async throws {
        let (_, app, _, document) = try await desk()
        type("Wrong", in: document)
        let escaping = Task { await document.escape(.body) }
        try await until("Escape showed the stored text") { document.body.isEmpty }
        type("Right this time", in: document)
        await escaping.value
        await document.commit(.body, .blur)
        let first = try await stored(document)
        XCTAssertEqual(first.body, "Right this time")

        type("Mine", in: document)
        await document.store()
        try await change(document, ["body": .string("Theirs")], in: app)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        let using = Task { await document.useLatest() }
        try await until("theirs is shown") { document.body == "Theirs" }
        type("Theirs, and one more thought", in: document)
        await using.value
        await document.commit(.body, .blur)
        let second = try await stored(document)
        XCTAssertEqual(second.body, "Theirs, and one more thought")

        document.reply = "The train leaves at nine."
        let sending = Task { await document.send() }
        try await until("it is on its way") { document.sending }
        document.reply += " And bring the tickets"
        await sending.value
        XCTAssertEqual(document.comments.compactMap(\.body), ["The train leaves at nine."])
        XCTAssertEqual(document.reply, "And bring the tickets")
    }

    // MARK: A comment

    func testACommentThatChangedMeanwhileIsNeverReplacedUnseen() async throws {
        let (_, app, _, document) = try await desk()
        document.reply = "First thoughts"
        await document.send()
        func comment() throws -> Comment { try XCTUnwrap(document.comments.first) }
        /// The same person changes it on another device.
        func elsewhere(_ text: String) async throws {
            let now = try await stored(document)
            try await edit(app, "comment.update", ["issue": .string(document.id), "issueRevision": .string(now.revision),
                "comment": .string(try comment().comment), "expected": .string(try comment().revision), "body": .string(text)])
        }
        document.change(try comment())
        document.type("First thoughts, and one more", in: try comment())
        try await elsewhere("From the laptop")
        XCTAssertEqual(document.latest(try comment()), "From the laptop")
        await document.save(try comment())
        XCTAssertEqual(try comment().body, "From the laptop", "They choose first")
        XCTAssertEqual(document.edits.values.map(\.text), ["First thoughts, and one more"])
        // It outlives a restart, and so does the question.
        let (_, again) = try await reopened(app, document.id)
        let shown = try XCTUnwrap(again.comments.first)
        XCTAssertEqual(again.edits[shown.comment]?.text, "First thoughts, and one more")
        XCTAssertEqual(again.latest(shown), "From the laptop")
        again.useLatest(shown)
        XCTAssertEqual(again.edits[shown.comment]?.text, "From the laptop")
        XCTAssertNil(again.latest(shown))
        again.type("From both", in: shown)
        await again.save(shown)
        XCTAssertEqual(again.comments.first?.body, "From both")
        XCTAssertTrue(again.edits.isEmpty)
    }

    func testMyCommentGoesOverOneISaw() async throws {
        let (_, app, _, document) = try await desk()
        document.reply = "First thoughts"
        await document.send()
        let first = try XCTUnwrap(document.comments.first)
        document.change(first)
        document.type("Mine", in: first)
        let now = try await stored(document)
        try await edit(app, "comment.update", ["issue": .string(document.id), "issueRevision": .string(now.revision),
            "comment": .string(first.comment), "expected": .string(first.revision), "body": .string("From the laptop")])
        await document.keepMine(try XCTUnwrap(document.comments.first))
        XCTAssertEqual(document.comments.first?.body, "Mine")
        XCTAssertTrue(document.edits.isEmpty)
        await document.store()
        let kept = try await waiting(document)
        XCTAssertEqual(kept?.notes ?? [], [])
    }

    // MARK: More than one window

    func testAWindowOfItsOwnSharesEveryLetterWithTheTab() async throws {
        let (_, app, workspace, document) = try await desk()
        let id = document.id
        XCTAssertTrue(workspace.hold(id) === document)
        await workspace.close(id)
        XCTAssertTrue(workspace.documents.isEmpty)
        XCTAssertTrue(workspace.held(id) === document, "Its own window stays")
        // Changes from elsewhere still reach it.
        try await change(document, ["title": .string("Plan the trip to Rome")], in: app)
        XCTAssertEqual(document.title, "Plan the trip to Rome")
        XCTAssertTrue(workspace.open(id) === document, "The tab shows the very same text")
        type("Day one", in: document)
        await workspace.release(id)
        XCTAssertNil(workspace.held(id))
        let kept = try await stored(document)
        XCTAssertEqual(kept.body, "Day one", "Closing a window saves like leaving the field")
        // A window that comes back while it closes is there.
        workspace.hold(id)
        let closing = Task { await workspace.release(id) }
        await Task.yield()
        workspace.hold(id)
        await closing.value
        XCTAssertTrue(workspace.held(id) === document)
        // Quitting saves what is typed in a window without a tab too, also with a new helper.
        await workspace.close(id)
        workspace.engine.close()
        await workspace.catchUp()
        await app.reopen()
        XCTAssertTrue(workspace.held(id) === document)
        type("Day one, and day two", in: document)
        let next = try await relaunch(app)
        let row = try XCTUnwrap(next.workspace?.rows.first)
        let after: IssueDetail = try await XCTUnwrap(next.workspace).engine.call("issue.get", ["issue": .string(row.issue)])
        XCTAssertEqual(after.body, "Day one, and day two")
    }

    /// Two running copies of Formola on one Mac.
    func testTwoCopiesNeverReplaceEachOthersText() async throws {
        let (mac, _, _, one) = try await desk()
        let profile = folder.appendingPathComponent("second")
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let second = AppModel(installation: mac.installation, profile: profile, computer: "Desk", sync: mac.worker)
        await second.start()
        let two = try XCTUnwrap(second.workspace?.open(one.id))
        await two.load()
        type("Typed in the first copy", in: one)
        await one.store()
        type("Typed in the second copy", in: two)
        await two.commit(.body, .blur)
        XCTAssertEqual(two.saveState, .stale)
        XCTAssertEqual(two.latest(.body), "Typed in the first copy")
        XCTAssertEqual(two.body, "Typed in the second copy")
        await two.keepDraft()
        XCTAssertEqual(two.saveState, .saved)
        // After its pause the first one asks as well. From the first moment on it shows what
        // stands there now.
        let end = Date(timeIntervalSinceNow: 20)
        while one.saveState != .stale, Date() < end { await Task.yield() }
        XCTAssertEqual(one.saveState, .stale)
        XCTAssertEqual(one.latest(.body), "Typed in the second copy")
        await one.useLatest()
        XCTAssertEqual(one.body, "Typed in the second copy")
        XCTAssertEqual(one.saveState, .saved)
        await second.finish()
    }
}
