import AppKit
import SwiftUI
import XCTest
@testable import FormolaInterface
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Someone in front of the question before quitting.
@MainActor private final class Reader {
    var asked: [NSAlert] = []
    var answer = NSApplication.ModalResponse.alertFirstButtonReturn
    func read(_ alert: NSAlert) -> NSApplication.ModalResponse {
        asked.append(alert)
        return answer
    }
}

/// Typing in the real windows: with an input method, in a comment that changes meanwhile, in
/// a window of its own, without a helper, and when Formola quits.
@MainActor
final class TypingWindowTests: WindowJourneys {
    /// Someone with one open issue.
    private func start(helper: String? = nil) async throws -> (AppModel, WorkspaceModel, IssueDocument) {
        let app = try await desk("Desk", service: nil, helper: helper).app
        await app.create(name: "Core")
        let workspace = try XCTUnwrap(app.workspace)
        let document = workspace.open(try await issue(app, "Plan the trip"))
        await document.load()
        return (app, workspace, document)
    }

    private func stored(_ document: IssueDocument) async throws -> IssueDetail {
        try await document.engine.call("issue.get", ["issue": .string(document.id)])
    }

    /// Letters an input method still puts together, at the cursor.
    private func compose(_ window: NSWindow, _ text: String) throws -> NSTextView {
        let field = try XCTUnwrap(window.firstResponder as? NSTextView, "A field has the keyboard")
        field.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0),
                            replacementRange: NSRange(location: NSNotFound, length: 0))
        return field
    }

    func testAnInputMethodEndsWithTheField() async throws {
        let (app, workspace, document) = try await start()
        let window = try await open(IssueWindow(app: app, ui: ListUI()), WindowSize.issue, "160-typing")
        try await fill(window, "Description", "To ")
        let field = try compose(window, "ky")
        XCTAssertTrue(field.hasMarkedText())
        XCTAssertEqual(document.body, "To ky")
        // Nothing half composed is saved, however long its writer rests.
        await settle(2.6)
        let before = try await stored(document)
        XCTAssertEqual(before.body, "")
        XCTAssertEqual(document.saveState, .unsaved)
        // The next field has the keyboard, so what stands there is what they meant.
        try await fill(window, "Title", "Plan the trip to Kyoto")
        let left = await wait { document.saveState == .saved && document.detail?.body == "To ky" }
        XCTAssertTrue(left, "\(document.saveState), \(document.detail?.body ?? "")")
        // Closing the tab ends it as well. A click on its button leaves the cursor in the text.
        try await fill(window, "Description", "To ")
        _ = try compose(window, "kyoto")
        try await activate(window, "Close COR-1")
        let closed = await wait { workspace.documents.isEmpty }
        XCTAssertTrue(closed, workspace.toast?.message ?? "")
        let after = try await stored(document)
        XCTAssertEqual(after.body, "To kyoto")
    }

    /// Another tab comes in front while an input method composes in this one.
    func testAnotherTabEndsTypingToo() async throws {
        let (app, workspace, document) = try await start()
        let other = workspace.open(try await issue(app, "Another one"))
        await other.load()
        workspace.activeDocument = document.id
        let window = try await open(IssueWindow(app: app, ui: ListUI()), WindowSize.issue, "160-typing-two-tabs")
        try await fill(window, "Description", "To ")
        _ = try compose(window, "kyoto")
        try await activate(window, "COR-2, Another one")
        let left = await wait { document.saveState == .saved && document.detail?.body == "To kyoto" }
        XCTAssertTrue(left, "\(document.saveState), \(document.detail?.body ?? "")")
        XCTAssertEqual(other.body, "")
    }

    func testACommentThatChangesWhileItIsEdited() async throws {
        let (app, workspace, document) = try await start()
        document.reply = "First thoughts"
        await document.send()
        let window = try await open(IssueWindow(app: app, ui: ListUI()), WindowSize.issue, "161-comment")
        let comment = try XCTUnwrap(document.comments.first)
        document.change(comment)
        try await fill(window, "Edit comment", "First thoughts, and one more")
        // The same person changes it on their other device.
        let now = try await stored(document)
        let _: Receipt = try await workspace.engine.call("comment.update", workspace.engine.write([
            "issue": .string(document.id), "issueRevision": .string(now.revision), "comment": .string(comment.comment),
            "expected": .string(comment.revision), "body": .string("From the laptop")], op: newID()))
        await workspace.catchUp()
        try await says(window, "This comment changed while you were editing.")
        await hears("This comment changed while you were editing.")
        try await says(window, "Latest: From the laptop")
        try await take(window, "162-comment-changed")
        try await activate(window, "Keep my text")
        let kept = await wait { document.comments.first?.body == "First thoughts, and one more" }
        XCTAssertTrue(kept)
        try await hides(window, "This comment changed while you were editing.")
        XCTAssertTrue(document.edits.isEmpty)
    }

    func testAWindowOfItsOwnWithoutAHelper() async throws {
        let (app, workspace, document) = try await start()
        let window = try await open(SingleIssueWindow(app: app, issue: document.id), WindowSize.single, "163-own-window")
        XCTAssertTrue(workspace.held(document.id) === document, "It shares every letter with the tab")
        await workspace.close(document.id)
        try await says(window, "COR-1")
        workspace.engine.close()
        try await fill(window, "Description", "Written without a helper")
        let stopped = "Formola's helper stopped. Reopen the workspace to continue."
        try await says(window, stopped)
        await hears(stopped)
        try await take(window, "164-own-window-stopped")
        try await activate(window, "Reopen")
        try await hides(window, stopped)
        let saved = await wait { document.saveState == .saved && document.detail?.body == "Written without a helper" }
        XCTAssertTrue(saved, "\(document.saveState)")
        await shut(window)
        let released = await wait { workspace.held(document.id) == nil }
        XCTAssertTrue(released)
    }

    func testQuittingAsksOnlyWhenTextWouldBeLost() async throws {
        let (app, workspace, document) = try await start()
        let delegate = Delegate(), reader = Reader()
        delegate.app = app
        delegate.ask = { reader.read($0) }
        document.body = "Formola keeps this by itself"
        document.edit(.body)
        let quiet = await delegate.mayQuit(app)
        XCTAssertTrue(quiet && reader.asked.isEmpty)
        // Longer than anything the helper takes.
        document.body = String(repeating: "x", count: 300_000)
        document.edit(.body)
        let first = await delegate.mayQuit(app)
        XCTAssertFalse(first)
        let alert = try XCTUnwrap(reader.asked.first)
        XCTAssertEqual(alert.messageText, "Quit and lose what you typed in COR-1?")
        XCTAssertEqual(alert.informativeText, "Formola can't save this text. It may be too long. "
                       + "Only its window has the text, so copy it somewhere else first.")
        XCTAssertEqual(alert.buttons.map(\.title), ["Cancel", "Quit Anyway"])
        alert.layout()
        try snapshot(alert.window, "165-quit")
        XCTAssertEqual(workspace.documents.count, 1, "Nothing closed")
        reader.answer = .alertSecondButtonReturn
        let second = await delegate.mayQuit(app)
        XCTAssertTrue(second)
    }
}
