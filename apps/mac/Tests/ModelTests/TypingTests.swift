import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Whatever someone types is still there afterwards: when a save fails or its answer is lost,
/// when the helper stops, when their tab, their window or the whole issue goes away, and when
/// something else changed the same text. The engine is the real one.
@MainActor
final class TypingTests: TypingDesk {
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

    /// Leaving the field after Escape doesn't bring the text back, even if the engine still has it.
    func testWhatWasDroppedIsNeverSaved() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Wrong", in: document)
        try keeper.next("escape", .refused("busy"))
        await document.escape(.body)
        await document.commit(.body, .blur)
        let now = try await stored(document), kept = try await waiting(document)
        XCTAssertEqual([document.body, now.body, kept?.body], ["", "", "Wrong"])
        XCTAssertEqual(document.saveState, .saved)
        try await until("the engine forgets it too") { document.kept?.draft?.unsaved.isEmpty != false }
    }

    /// Another running copy of Formola had begun to save it and never ended.
    func testASaveThatWasLeftOpenIsSettledFirst() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Day one", in: document)
        let id = document.id, generation = try XCTUnwrap(document.kept?.generation)
        document.adopt(try await document.engine.run {
            try $0.draft(issue: id, .submit(generation: generation, field: .body, trigger: .blur, now: nowMilliseconds(), op: newID()))
        })
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        let now = try await stored(document)
        XCTAssertEqual(now.body, "Day one")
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

    /// The same, and the next helper is busy at the first look. Whatever they do then goes on
    /// from what was saved.
    func testASaveNobodyHeardOfIsNoticedLater() async throws {
        for next in ["leaves", "types", "escapes", "waits"] {
            let (_, app, workspace, document) = try await desk()
            await leave("Saved anyway", in: document)
            try keeper.next("commit", .unanswered)
            await document.commit(.body, .blur)
            try keeper.next("issue.get", .refused("busy"))
            await app.reopen()
            XCTAssertEqual(document.saveState, .uncertain, next)
            switch next {
            case "leaves": await document.commit(.body, .blur)
            case "types":
                type("Saved anyway, and more", in: document)
                await document.commit(.body, .blur)
            case "escapes": await document.escape(.body)
            default:
                try await change(document, ["title": .string("Something else")])
                await workspace.catchUp()
            }
            let text = next == "types" ? "Saved anyway, and more" : "Saved anyway"
            XCTAssertEqual(document.saveState, .saved, next)
            XCTAssertEqual([document.body, document.detail?.body], [text, text], next)
            let kept = try await waiting(document)
            XCTAssertEqual(kept?.unsaved ?? [], [], next)
        }
    }

    // MARK: The helper stops

    func testTypingGoesOnAfterTheHelperStopped() async throws {
        let (_, app, workspace, document) = try await desk()
        type("The train leaves at nine.", in: document)
        await document.commit(.body, .blur)
        workspace.engine.close()
        type("The train leaves at nine. Then the museum.", in: document)
        let stopped = "Formola's helper stopped. Reopen the workspace to continue."
        try await until("Formola noticed") { workspace.disconnected && document.saveState == .failed(stopped) }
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

    /// Nobody can tell the engine at that moment, or knows what it has. The text is gone all
    /// the same.
    func testEscapeWithoutAHelperStaysDone() async throws {
        let (_, app, workspace, document) = try await desk()
        await leave("Wrong", in: document)
        workspace.engine.close()
        await document.escape(.body)
        XCTAssertEqual(document.body, "")
        await app.reopen()
        XCTAssertEqual(document.body, "")
        let first = try await waiting(document)
        XCTAssertEqual(first?.unsaved ?? [], [])
        try keeper.next("draft", .unanswered)
        await leave("Wrong again", in: document)
        XCTAssertEqual(document.saveState, .uncertain)
        await document.escape(.body)
        await app.reopen()
        XCTAssertEqual(document.body, "")
        XCTAssertEqual(document.saveState, .saved)
        let second = try await waiting(document)
        XCTAssertEqual(second?.unsaved ?? [], [])
    }

    func testANewHelperGoesOnWithEverything() async throws {
        let (_, app, workspace, document) = try await desk()
        let stopped = IssueDocument.SaveState.failed("Formola's helper stopped. Reopen the workspace to continue.")
        await leave("Mine", in: document)
        workspace.engine.close()
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, stopped)
        await app.reopen()
        XCTAssertEqual(document.saveState, .unsaved, "What was wrong is over")
        // It is busy at the first look. What was typed meanwhile gets there all the same.
        workspace.engine.close()
        await leave("Mine, and more", in: document)
        try keeper.next("issue.get", .refused("busy"))
        await app.reopen()
        let kept = try await waiting(document)
        XCTAssertEqual(kept?.body, "Mine, and more")
        // Someone decides while there is none. Nobody asks them again.
        try await change(document, ["body": .string("Theirs")])
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        workspace.engine.close()
        await document.keepDraft()
        XCTAssertEqual(document.saveState, stopped)
        await app.reopen()
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        let now = try await stored(document)
        XCTAssertEqual(now.body, "Mine, and more")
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
        await again.ready()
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
        // A reply keeps its tab for the same reason.
        document.reply = String(repeating: "x", count: 300_000)
        await workspace.close(document.id)
        XCTAssertEqual(workspace.documents.count, 1)
        XCTAssertEqual(document.saveState, .failed(Words.refusedText))
        document.reply = ""
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty)
        XCTAssertNil(workspace.toast, "What was said about it is over")
    }

    /// The engine is busy just when a pause is over, and they type on. The next pause saves it.
    func testAPauseSavesWhatWasTypedLast() async throws {
        let (_, _, _, document) = try await desk()
        type("First", in: document)
        document.pausing[.body]?.cancel()
        let busy = await Busy(document)
        let pausing = Task { await document.commit(.body, .pause) }
        try await Task.sleep(for: .milliseconds(50))
        type("First, and more", in: document)
        busy.release()
        await pausing.value
        XCTAssertEqual(document.saveState, .unsaved, "The last letter is too recent")
        try await until("a pause of its own saves it") { document.saveState == .saved }
        let now = try await stored(document)
        XCTAssertEqual(now.body, "First, and more")
    }

    /// Everything typed on an issue shares one place. The text that is in the way is named.
    func testALongReplyIsNamedAsTheReason() async throws {
        let (_, _, _, document) = try await desk()
        document.reply = String(repeating: "2026-12-23 02:00:00 all is well\n", count: 6250)
        await document.store()
        type("Plan the trip north", .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .failed("Formola can't keep this, because your reply is too long. Shorten the reply first."))
        // Nothing else stores the shorter one first.
        await document.turns.take {}
        document.storing?.cancel()
        document.reply = "All is well"
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.detail?.title, "Plan the trip north")
    }

    /// Characters nobody sees keep a text from being saved. The reason isn't its length.
    func testCharactersNobodySeesAreNamed() async throws {
        let (_, _, _, document) = try await desk()
        let title = "A title can't hold line breaks, tabs or characters nobody can see. Remove them to save it."
        for text in ["One\ttwo", "One\n", "One\u{2028}two", "One\u{7}two"] {
            type(text, .title, in: document)
            await document.commit(.title, .blur)
            XCTAssertEqual(document.saveState, .failed(title))
        }
        type(String(repeating: "a", count: 300), .title, in: document)
        await document.commit(.title, .blur)
        XCTAssertEqual(document.saveState, .failed("Formola can't save this text. It may be too long."))
        await document.escape(.title)
        type("One\u{1b}[31mtwo", in: document)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .failed("Formola can't save this text. It holds characters nobody can see, such as from a terminal."))

        // What is pasted loses them on the way in.
        XCTAssertEqual(pasted("One\u{1b}[31m two\u{85}three\tfour\r\nfive\u{0}", oneLine: false), "One[31m two\nthree\tfour\nfive")
        XCTAssertEqual(pasted("\nOne\ttwo\r\n\r\nthree\u{2028}four\u{7}\n", oneLine: true), "One two three four")
        XCTAssertEqual([pasted(" and more", oneLine: true), pasted("e\u{301}\u{200d}", oneLine: true)], [" and more", "e\u{301}\u{200d}"])
        type(pasted("One\u{1b}[31mtwo", oneLine: false), in: document)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
    }

    func testPastedLineEndingsAreNoChange() async throws {
        let (_, _, _, document) = try await desk()
        type("Day one\r\nDay two", in: document)
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertEqual(document.body, "Day one\nDay two")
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
        await next.workspace?.close(document.id)
        let kept = try await waiting(again)
        XCTAssertNil(kept, "Nothing is kept of what was sent")
    }

    /// Pasted and sent at once, and the helper stops before it hears of it or can answer.
    func testAReplyWhoseAnswerIsLostIsThereOnce() async throws {
        let (_, app, _, document) = try await desk()
        try keeper.next("comment.create", .stopped)
        document.reply = "Who brings the tickets?"
        await document.send()
        let (next, again) = try await reopened(app, document.id)
        XCTAssertEqual(again.reply, "Who brings the tickets?")
        XCTAssertEqual(again.comments, [])
        try keeper.next("comment.create", .unanswered)
        await again.send()
        XCTAssertEqual(again.reply, "Who brings the tickets?", "Nobody knows yet")
        await next.reopen()
        XCTAssertEqual(again.reply, "")
        XCTAssertEqual(again.comments.map(\.body), ["Who brings the tickets?"])
        try keeper.next("comment.create", .unanswered)
        again.reply = "I do."
        await again.send()
        let (third, last) = try await reopened(next, document.id)
        XCTAssertEqual(last.reply, "")
        XCTAssertEqual(last.comments.map(\.body), ["Who brings the tickets?", "I do."])
        try await until("nothing is kept of it") { last.kept?.draft?.notes.isEmpty != false }
        // The engine had more by then than what they sent.
        try keeper.next("comment.create", .unanswered)
        last.reply = "At nine?"
        let busy = await Busy(last)
        let sending = Task { await last.send() }
        try await until("it is on its way") { last.sending }
        last.reply += " Or at ten?"
        busy.release()
        await sending.value
        let (_, rest) = try await reopened(third, document.id)
        XCTAssertEqual(rest.reply, "Or at ten?")
        XCTAssertEqual(rest.comments.map(\.body), ["Who brings the tickets?", "I do.", "At nine?"])
    }

    /// An earlier try got there after all. The window hears of it after they pressed Send again.
    func testWhatIsThereAlreadyIsNotSentAgain() async throws {
        let (_, _, _, document) = try await desk()
        document.reply = "Who brings the tickets?"
        await document.store()
        let engine = document.engine
        let _: Receipt = try await engine.call("comment.create", engine.write([
            "issue": .string(document.id), "expected": .string(try await stored(document).revision),
            "comment": .string(try XCTUnwrap(document.replyID)), "body": .string(document.reply)], op: newID()))
        document.reply += " I do."
        let busy = await Busy(document)
        let sending = Task { await document.send() }
        try await until("it is on its way") { document.sending }
        await document.refresh()
        XCTAssertEqual(document.reply, "I do.")
        busy.release()
        await sending.value
        XCTAssertEqual(document.reply, "")
        XCTAssertEqual(document.comments.map(\.body), ["Who brings the tickets?", "I do."])
    }

    /// Someone goes on writing before Formola shows what they wrote the last time. That joins
    /// below, so what they are typing stays where it is.
    func testAReplyThatWaitedJoinsWhatIsTyped() async throws {
        let (_, app, workspace, document) = try await desk()
        document.reply = "Written before"
        await workspace.close(document.id)
        let next = try await relaunch(app)
        let again = try XCTUnwrap(next.workspace).open(document.id)
        XCTAssertNil(again.detail)
        again.reply = "Written at once"
        await again.ready()
        XCTAssertEqual(again.reply, "Written at once\n\nWritten before")
        await again.store()
        let kept = try await notes(again)
        XCTAssertEqual(kept, ["Written at once\n\nWritten before"])
    }

    /// The issue can be read, but not its discussion. What showed before stays, and it says so.
    func testAFailedLookHidesNothing() async throws {
        let (_, app, workspace, document) = try await desk()
        _ = try await say("I have the tickets.", on: document)
        let added = await document.addSubIssue(title: "Pack the bags")
        XCTAssertTrue(added)
        document.reply = "Who brings the food?"
        await document.store()
        for command in ["comment.list", "issue.history", "plan.list"] {
            try keeper.next(command, .refused("busy"), times: 99)
            await document.refresh()
            XCTAssertEqual(document.discussionUnread, command != "plan.list")
            XCTAssertEqual(document.discussion.count { if case .comment = $0 { true } else { false } }, 1)
            XCTAssertEqual(document.plan.map(\.title), ["Pack the bags"])
        }
        try keeper.next("comment.list", .refused("busy"), times: 99)
        await workspace.close(document.id)
        let again = workspace.open(document.id)
        await again.load()
        XCTAssertEqual(again.reply, "")
        XCTAssertTrue(again.discussionUnread)
        try keeper.next("", .stopped)
        await again.load()
        XCTAssertFalse(again.discussionUnread)
        XCTAssertEqual(again.reply, "Who brings the food?")
        _ = app
    }

    /// Formola starts while the engine is busy for a moment, or its helper stops. No tab goes
    /// for that, and every reply in them is still there.
    func testTabsThatCannotBeReadComeBack() async throws {
        for fate in [Keeper.Fate.refused("busy"), .stopped] {
            let (_, app, workspace, first) = try await desk()
            for number in 2...3 { await workspace.open(try await issue(app, "Issue \(number)")).ready() }
            first.reply = "Who brings the food?"
            await first.store()
            let tabs = workspace.documents.map(\.id)
            for document in workspace.documents { await document.turns.take {} }
            // The first look at an issue asks for its text.
            try keeper.next("resume", fate)
            let next = try await relaunch(app)
            let there = try XCTUnwrap(next.workspace)
            XCTAssertEqual(there.documents.map(\.id), tabs)
            let unread = try XCTUnwrap(there.documents.first)
            XCTAssertNotNil(unread.failure)
            if there.disconnected { await next.reopen() } else { await unread.load() }
            XCTAssertNil(unread.failure)
            XCTAssertEqual(unread.reply, "Who brings the food?")
            XCTAssertEqual(there.documents.map(\.title), ["Plan the trip", "Issue 2", "Issue 3"])
        }
    }

    /// The answer to Send got lost, and they typed on. They press Reopen and close the tab
    /// before that is through. The rest of the reply is there once, whoever opens it next.
    func testAClosedTabBringsNothingBack() async throws {
        let (_, app, workspace, _) = try await desk()
        for wait in [0, 40, 60, 80, 100] {
            var document = workspace.open(try await issue(app, "After \(wait) ms"))
            await document.ready()
            try keeper.next("comment.create", .unanswered)
            document.reply = "Who brings the tickets?"
            await document.send()
            document.reply += " Not me."
            let reopening = Task { await app.reopen() }
            try await Task.sleep(for: .milliseconds(wait))
            await workspace.close(document.id)
            document = workspace.open(document.id)
            await document.load()
            document.reply += " Ada does."
            await reopening.value
            await document.store()
            try await until("nothing is kept of the rest") { document.own.count == 1 }
            let kept = try await notes(document)
            XCTAssertEqual(kept, ["Not me. Ada does."])
            await workspace.close(document.id)
        }
    }

    /// Something still runs for a closed tab when the same issue is open again. It stores nothing.
    func testAClosedTabStoresNothing() async throws {
        let (_, _, workspace, closed) = try await desk()
        closed.reply = "Who brings the tickets? Not me."
        await closed.store()
        let comment = try XCTUnwrap(closed.replyID)
        await workspace.close(closed.id)
        let open = workspace.open(closed.id)
        await open.ready()
        open.reply += " Ada does."
        await open.store()
        try await put("Who brings the tickets?", as: comment, on: open)
        await open.refresh()
        await open.store()
        let found: Paged<Comment> = try await workspace.pages("comment.list", ["issue": .string(open.id)])
        closed.compare(found)
        XCTAssertEqual(closed.reply, "Not me.")
        await closed.store()
        let kept = try await notes(open)
        XCTAssertEqual(kept, ["Not me. Ada does."])
    }

    // MARK: The helper

    /// It stops while nobody types. Whatever reads next finds that out, and says how to go on.
    func testReadingFindsAStoppedHelperToo() async throws {
        let (_, app, workspace, _) = try await desk()
        let other = try await issue(app, "Another")
        let stopped = "Formola's helper stopped. Reopen the workspace to continue."
        try keeper.next("issue.get", .stopped)
        let document = workspace.open(other)
        await document.load()
        XCTAssertEqual(document.failure, stopped)
        XCTAssertTrue(workspace.disconnected)
        await app.reopen()
        XCTAssertNil(document.failure)
        XCTAssertEqual(document.title, "Another")

        try keeper.next("issue.list", .stopped)
        await workspace.reload()
        XCTAssertEqual(workspace.toast?.message, stopped)
        XCTAssertTrue(workspace.disconnected)
        // Choosing the same workspace in the menu opens it again as well.
        let registration = try XCTUnwrap(app.registrations.first)
        let opened = await app.open(registration)
        XCTAssertTrue(opened)
        let now = try XCTUnwrap(app.workspace)
        XCTAssertFalse(now === workspace || now.disconnected)
        XCTAssertEqual(Set(now.documents.map(\.title)), ["Plan the trip", "Another"])
    }

    /// A session takes only so many requests. Another one goes on in its place, and nobody
    /// notices, with a letter typed at that moment or without.
    func testAnotherSessionGoesOnUnnoticed() async throws {
        let (_, _, workspace, document) = try await desk()
        await leave("Ada brings", in: document)
        let requests: @Sendable (Session) -> Int = { $0.frames }
        let notices: @Sendable (Session) -> ObjectIdentifier = { ObjectIdentifier($0.invalidations) }
        let first = try await workspace.engine.run(notices)
        try await workspace.engine.run { $0.frames = 59_999 }
        type("Ada brings the tickets", in: document)
        await document.commit(.body, .blur)
        let after = try await workspace.engine.run(requests)
        XCTAssertLessThan(after, 100)
        XCTAssertEqual(document.saveState, .saved)
        XCTAssertFalse(workspace.disconnected)
        XCTAssertNil(workspace.toast)
        // Changes are still noticed, by the same list and the same window.
        let last = try await workspace.engine.run(notices)
        XCTAssertEqual(first, last)
        try await change(document, ["title": .string("Plan the trip north")])
        try await until("the list hears of it") { workspace.rows.map(\.title) == ["Plan the trip north"] }
        try await until("the window hears of it") { document.title == "Plan the trip north" }
    }

    /// Return twice, or Return and straight on with the next title.
    func testSubIssuesOneAfterAnother() async throws {
        let (_, _, _, document) = try await desk()
        document.subIssue = "Buy the tickets"
        let (one, two) = (Task { await document.addSubIssue() }, Task { await document.addSubIssue() })
        await one.value
        await two.value
        XCTAssertEqual(document.plan.map(\.title), ["Buy the tickets"])
        document.subIssue = "Rent a car"
        let three = Task { await document.addSubIssue() }
        try await until("the field is empty") { document.subIssue.isEmpty }
        document.subIssue = "Pack the bags"
        await three.value
        XCTAssertEqual(document.subIssue, "Pack the bags")
        // It comes back when it isn't there, but never over the next one.
        for typed in ["", "Lock the door"] {
            document.subIssue = "Pack the bags"
            try keeper.next("issue.create", .refused("storage"))
            let hold = await Hold(document.engine)
            let adding = Task { await document.addSubIssue() }
            try await until("the field is empty") { document.subIssue.isEmpty }
            document.subIssue = typed
            hold.release()
            await adding.value
            XCTAssertEqual(document.subIssue, typed.isEmpty ? "Pack the bags" : typed)
        }
        XCTAssertEqual(document.plan.map(\.title), ["Buy the tickets", "Rent a car"])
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
        // Whoever leaves the field is done composing.
        type("Plan the trip to Kyoto", .title, in: again, composing: true)
        await again.commit(.title, .blur)
        XCTAssertEqual(again.saveState, .saved)
        await next.workspace?.close(document.id)
        XCTAssertEqual(next.workspace?.documents.count, 0)
    }

    // MARK: Letters typed while something runs

    func testLettersTypedMeanwhileStay() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Wrong", in: document)
        var hold = await Hold(document.engine)
        let escaping = Task { await document.escape(.body) }
        try await until("Escape shows the stored text at once") { document.body.isEmpty }
        type("Right this time", in: document)
        hold.release()
        await escaping.value
        await document.commit(.body, .blur)
        let first = try await stored(document)
        XCTAssertEqual(first.body, "Right this time")

        await leave("Right this time, and", in: document)
        hold = await Hold(document.engine)
        let saving = Task { await document.commit(.body, .blur) }
        await moment("it is being saved") { document.saveState == .saving }
        type("Right this time, and once more", in: document)
        hold.release()
        await saving.value
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .saved, "It goes on from what was saved")
        let more = try await stored(document)
        XCTAssertEqual(more.body, "Right this time, and once more")

        await leave("Mine", in: document)
        try await change(document, ["body": .string("Theirs")])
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
        let busy = await Busy(document)
        let sending = Task { await document.send() }
        try await until("it is on its way") { document.sending }
        document.reply += " And bring the tickets"
        busy.release()
        await sending.value
        XCTAssertEqual(document.comments.compactMap(\.body), ["The train leaves at nine."])
        XCTAssertEqual(document.reply, "And bring the tickets")
    }

    /// Escape comes too late for a save. What it saved is what stands there now.
    func testEscapeDuringASave() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Saved anyway", in: document)
        let hold = await Hold(document.engine)
        let saving = Task { await document.commit(.body, .blur) }
        await moment("it is being saved") { document.saveState == .saving }
        let escaping = Task { await document.escape(.body) }
        hold.release()
        await saving.value
        await escaping.value
        XCTAssertEqual(document.body, "Saved anyway")
        XCTAssertEqual(document.saveState, .saved)
        let kept = try await waiting(document)
        XCTAssertEqual(kept?.unsaved ?? [], [])
    }

    // MARK: Something else stands there by now

    /// Whoever has to choose sees what stands there now, and stays asked while they go on typing.
    func testTheQuestionNeverShowsAnEarlierText() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Mine", in: document)
        let witness = Witness { document.saveState == .stale ? document.latest(.body) : "" }
        try await change(document, ["body": .string("Theirs")])
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        await leave("Mine, and more", in: document)
        XCTAssertEqual(witness.seen, ["", "Theirs"])
        // It changes once more just before they decide.
        try await change(document, ["body": .string("Theirs again")])
        await document.keepDraft()
        XCTAssertEqual(witness.seen, ["", "Theirs", "", "Theirs again"])
        await document.keepDraft()
        XCTAssertEqual(document.saveState, .saved)
        let now = try await stored(document)
        XCTAssertEqual(now.body, "Mine, and more")
        // And once before their next letter, when this window hasn't heard of it yet.
        try await change(document, ["body": .string("Theirs at last")])
        await leave("Mine, and even more", in: document)
        XCTAssertEqual(witness.seen, ["", "Theirs", "", "Theirs again", "", "Theirs at last"])
    }

    /// The same while an issue opens: it changes after the engine said what waits there.
    /// Text that was only found makes every look at the issue ask for it. Such a look and the
    /// first letters of a reply cross on their way.
    func testALookFromBeforeTheFirstLetters() async throws {
        let (_, _, workspace, first) = try await desk()
        let comment = try await say("First thoughts", on: first)
        first.change(comment)
        first.type("Second thoughts", in: comment)
        await workspace.close(first.id)
        let document = workspace.open(first.id)
        await document.ready()
        XCTAssertEqual(document.edits[comment.comment]?.isFound, true)
        let (engine, gate) = (document.engine, DispatchSemaphore(value: 0))
        func queued() async throws { try await Task.sleep(for: .milliseconds(30)) }
        // The engine does one thing after another: it reads the issue, waits, says what it has
        // of the text, and gets the first letters.
        let hold = await Hold(engine)
        let look = Task { await document.refresh() }
        try await queued()
        let waiting = Task { try? await engine.run { _ in gate.wait() } }
        try await queued()
        hold.release()
        try await queued()
        document.reply = "Who brings"
        let storing = Task { await document.store() }
        try await queued()
        gate.signal()
        await look.value
        _ = await (waiting.value, storing.value)
        document.reply += " the tickets?"
        await document.store()
        let kept = try await notes(document)
        XCTAssertEqual(kept, ["Second thoughts", "Who brings the tickets?"])
    }

    /// A look and a save cross on their way back. What the look says is older by then.
    func testOnlyTheLastWordOfTheEngineCounts() async throws {
        let (_, _, _, document) = try await desk()
        let issue = document.id
        let early = try await document.requestDraft { try $0.draft(issue: issue) }
        document.reply = "Who brings"
        await document.store()
        document.adopt(early)
        XCTAssertEqual(document.waiting(.comment(try XCTUnwrap(document.replyID))), "Who brings")
        document.reply = "Who brings the tickets?"
        await document.store()
        let kept = try await notes(document)
        XCTAssertEqual(kept, ["Who brings the tickets?"], "It is still the same reply")
        let late = try await document.requestDraft { try $0.draft(issue: issue) }
        document.adopt(late)
        XCTAssertEqual(document.kept?.generation, late.checkpoint.generation)
    }

    func testAChangeWhileAnIssueOpens() async throws {
        let (_, _, _, document) = try await desk()
        await leave("Mine", in: document)
        let revision = try await stored(document).revision, engine = document.engine
        let theirs = engine.write(["issue": .string(document.id), "expected": .string(revision),
                                   "patch": .object(["body": .string("Theirs")])], op: newID())
        let hold = await Hold(engine)
        let opening = Task { await document.load() }
        for _ in 0..<50 { await Task.yield() }
        let changing = Task { try await engine.run { try $0.request("issue.update", theirs, as: Receipt.self) } }
        for _ in 0..<50 { await Task.yield() }
        hold.release()
        await opening.value
        _ = try await changing.value
        XCTAssertEqual(document.detail?.body, "Theirs")
        XCTAssertEqual(document.body, "Mine")
        await document.commit(.body, .blur)
        XCTAssertEqual(document.saveState, .stale)
        XCTAssertEqual(document.latest(.body), "Theirs")
    }

    // MARK: A comment

    /// What someone says goes with whatever changed on the issue meanwhile.
    func testCommentsDoNotWaitForOtherChanges() async throws {
        let (_, _, _, document) = try await desk()
        try await change(document, ["title": .string("Plan the trip to Rome")])
        let comment = try await say("Who brings the tickets?", on: document)
        XCTAssertEqual(document.reply, "")
        XCTAssertEqual(document.title, "Plan the trip to Rome")
        document.change(comment)
        document.type("Who brings the tickets, and the map?", in: comment)
        try await change(document, ["title": .string("Plan the trip to Rome and back")])
        await document.save(comment)
        XCTAssertEqual(document.comments.map(\.body), ["Who brings the tickets, and the map?"])
        XCTAssertTrue(document.edits.isEmpty)
    }

    /// Someone opened a comment to change it and typed nothing yet.
    func testAnUnchangedCommentIsNothingToKeep() async throws {
        let (_, app, workspace, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        try await change(comment, "comment.update", ["body": .string("From the laptop")], on: document, in: app)
        XCTAssertEqual(document.edits[comment.comment]?.text, "From the laptop")
        XCTAssertNil(document.latest(try XCTUnwrap(document.comments.first)))
        await workspace.close(document.id)
        XCTAssertTrue(workspace.documents.isEmpty)
    }

    /// They press Save and go on typing before its turn comes.
    func testACommentIsSavedAsItStood() async throws {
        let (_, _, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        for (typed, more) in [("First thoughts", "First thoughts, and a second"),
                              ("First thoughts, and a third", "First thoughts, a third, and a fourth")] {
            document.type(typed, in: comment)
            let (busy, pressed) = (await Busy(document), Mark())
            let saving = Task {
                pressed.set()
                await document.save(comment)
            }
            try await until("they pressed Save") { pressed.isSet }
            document.type(more, in: comment)
            busy.release()
            await saving.value
            let saved = try XCTUnwrap(document.comments.first)
            XCTAssertEqual(saved.body, typed)
            XCTAssertEqual(document.edits[comment.comment]?.text, more)
            XCTAssertNil(document.latest(saved), "It goes on from what was saved")
        }
    }

    func testWhatIsTypedInACommentMeanwhileStays() async throws {
        let (_, app, workspace, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("First thoughts, and one more", in: comment)
        await document.store()
        let hold = await Hold(document.engine)
        let saving = Task { await document.save(comment) }
        await moment("it is being saved") { document.edits[comment.comment]?.asked.isEmpty == false }
        document.type("First thoughts, one more, and a third", in: comment)
        hold.release()
        await saving.value
        let saved = try XCTUnwrap(document.comments.first)
        XCTAssertEqual(saved.body, "First thoughts, and one more")
        XCTAssertEqual(document.edits[comment.comment]?.text, "First thoughts, one more, and a third")
        XCTAssertNil(document.latest(saved), "It goes on from what was saved")
        // Someone deletes the comment on their other device. What they typed here is still there.
        try await change(saved, "comment.delete", on: document, in: app)
        XCTAssertTrue(document.edits.isEmpty)
        XCTAssertEqual(document.reply, "First thoughts, one more, and a third")
        XCTAssertEqual(workspace.toast?.message, "A comment you were changing was deleted. Your text is in the reply.")
        await document.store()
        let kept = try await notes(document)
        XCTAssertEqual(kept, ["First thoughts, one more, and a third"])
    }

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
        try await change(document, ["title": .string("Plan the trip to Rome")])
        await workspace.catchUp()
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
}
