import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// What someone sends, or saves in a comment, happens once and as it stood at that press.
/// What they type afterwards is theirs, whatever fails on the way.
@MainActor
final class SendingTests: TypingDesk {
    func testUnansweredSecondWriteKeepsItsCheckActionAndStopsTheBatch() async throws {
        let (_, app, workspace, document) = try await desk()
        let second = try await issue(app, "Book tickets")
        let third = try await issue(app, "Pack")
        var sent: [String] = []
        let saved = await workspace.update([document.id, second, third], ["priority": .string("high")]) { row in
            if row.issue == second {
                do { try self.keeper.next("issue.update", .unanswered) } catch { XCTFail("Cannot set up peer") }
            }
            sent.append(row.issue)
            return row.key
        }
        XCTAssertEqual(saved, 1)
        XCTAssertEqual(sent, [document.id, second])
        let write = try XCTUnwrap(workspace.pending.first)
        XCTAssertEqual(write.params["issue"], .string(second))
        await workspace.catchUp()
        XCTAssertEqual(workspace.toast?.action, .check(write.op))
        await app.reopen()
        await workspace.check(write.op)
        XCTAssertTrue(workspace.pending.isEmpty)
        guard case .undo(let intents) = workspace.toast?.action else { return XCTFail("Missing Undo") }
        XCTAssertEqual(intents.map(\.issue), [document.id, second])
        await workspace.undo(intents)
        for id in [document.id, second, third] {
            let row: IssueDetail = try await workspace.engine.call("issue.get", ["issue": .string(id)])
            XCTAssertNotEqual(row.priority, "high")
        }
    }

    func testUnansweredCreationStaysInTheJournal() async throws {
        let (_, app, workspace, document) = try await desk()
        try keeper.next("issue.create", .unanswered)
        let result = await workspace.create(title: "Check the map")
        guard case .uncertain(let op) = result else { return XCTFail("Expected an operation to check") }
        XCTAssertEqual(workspace.pending.first?.op, op)
        await app.reopen()
        await workspace.check(op)
        XCTAssertTrue(workspace.pending.isEmpty)
        XCTAssertEqual(workspace.rows.filter { $0.title == "Check the map" }.count, 1)

        try keeper.next("issue.create", .unanswered)
        document.subIssue = "Plan a stop"
        await document.addSubIssue()
        XCTAssertEqual(document.subIssue, "")
        let child = try XCTUnwrap(workspace.pending.first)
        await app.reopen()
        await workspace.check(child.op)
        XCTAssertTrue(workspace.pending.isEmpty)
        await document.refresh()
        XCTAssertEqual(document.plan.filter { $0.title == "Plan a stop" }.count, 1)
    }

    func testStaleReplyRetriesExactlyOnce() async throws {
        let (_, _, workspace, document) = try await desk()
        try keeper.next("comment.create", .refused("stale"))
        document.reply = "One ticket"
        await document.send()
        let sent = try await said(document)
        XCTAssertEqual(sent, ["One ticket"])
        XCTAssertEqual(document.reply, "")
        try keeper.next("comment.create", .refused("stale"), times: 2)
        document.reply = "Another ticket"
        await document.send()
        let after = try await said(document)
        XCTAssertEqual(after, sent)
        XCTAssertEqual(document.reply, "Another ticket")
        XCTAssertTrue(workspace.pending.isEmpty)
    }

    private func said(_ document: IssueDocument) async throws -> [String] {
        let page: Page<Comment> = try await document.engine.call("comment.list", ["issue": .string(document.id)])
        return page.items.compactMap(\.body)
    }

    /// The comment gets there, and this window doesn't hear of it.
    private func post(_ text: String, for document: IssueDocument) async throws {
        document.reply = text
        await document.store()
        try await put(text, as: try XCTUnwrap(document.replyID), on: document)
    }

    /// Does something while they type on, before it has its turn.
    private func press(_ press: @escaping @MainActor () async -> Void, on document: IssueDocument, then type: () async throws -> Void) async throws {
        let (busy, pressed) = (await Busy(document), Mark())
        let doing = Task {
            pressed.set()
            await press()
        }
        try await until("they pressed it") { pressed.isSet }
        await Task.yield()
        try await type()
        busy.release()
        await doing.value
    }

    // MARK: A reply

    /// An earlier try got there. What stood there at the press goes, as far as it is new.
    func testOnlyWhatIsNewAtThePressGoes() async throws {
        for (added, there) in [("", ["Who brings the tickets?"]), (" I do.", ["Who brings the tickets?", "I do."])] {
            let (_, _, _, document) = try await desk()
            try await post("Who brings the tickets?", for: document)
            document.reply += added
            try await press({ await document.send() }, on: document) {
                document.reply += "\nAnd who dri"
                await document.refresh()
                XCTAssertTrue(document.sending)
            }
            let all = try await said(document)
            XCTAssertEqual(all, there)
            // The field can have been empty already when they typed that.
            XCTAssertEqual(trimmed(document.reply), "And who dri")
            await document.store()
            let kept = try await notes(document)
            XCTAssertEqual(kept.map(trimmed), ["And who dri"])
        }
    }

    /// The window doesn't know yet that an earlier try got there. One press still sends the rest.
    func testTheRestGoesWithTheSamePress() async throws {
        let (_, _, _, document) = try await desk()
        document.reply = "Who brings the tickets?"
        await document.store()
        let (revision, comment) = (try await stored(document).revision, try XCTUnwrap(document.replyID))
        // The engine does one thing after another, and that comment is the first.
        let hold = await Hold(document.engine)
        let posting = Task { try await self.put("Who brings the tickets?", as: comment, on: document, expecting: revision) }
        await Task.yield()
        document.reply += " I do."
        let sending = Task { await document.send() }
        await Task.yield()
        hold.release()
        try await posting.value
        await sending.value
        let all = try await said(document)
        XCTAssertEqual(all, ["Who brings the tickets?", "I do."])
        XCTAssertEqual(document.reply, "")
    }

    /// The same when the window knows of a change, and couldn't read which.
    func testTheRestGoesAlthoughTheDiscussionWasUnread() async throws {
        let (_, _, _, document) = try await desk()
        document.reply = "Who brings the tickets?"
        await document.store()
        try keeper.next("comment.list", .refused("busy"), times: 99)
        try await put("Who brings the tickets?", as: try XCTUnwrap(document.replyID), on: document)
        await document.refresh()
        XCTAssertTrue(document.discussionUnread)
        document.reply += " I do."
        try keeper.next("", .stopped)
        await document.send()
        let all = try await said(document)
        XCTAssertEqual(all, ["Who brings the tickets?", "I do."])
        XCTAssertEqual(document.reply, "")
    }

    /// The rest of a reply is stored under its new name first. Formola stopped before the engine
    /// let go of the old one.
    func testTheRestComesBackOnce() async throws {
        let (_, _, workspace, document) = try await desk()
        await workspace.close(document.id)
        let (issue, first) = (document.id, newID())
        try await put("Who brings the tickets?", as: first, on: document)
        try await document.engine.run {
            let all = try $0.draft(issue: issue, .note(generation: nil, DraftNote(comment: first, text: "Who brings the tickets? I do.")))
            _ = try $0.draft(issue: issue, .note(generation: all.generation, DraftNote(comment: following(first), text: "I do.")))
        }
        let again = workspace.open(issue)
        await again.ready()
        XCTAssertEqual(again.reply, "I do.")
        XCTAssertEqual(again.replyID, following(first))
        await again.store()
        let kept = try await notes(again)
        XCTAssertEqual(kept, ["I do."])
    }

    /// The same with a change of a comment that was deleted meanwhile.
    func testTheTextOfADeletedCommentComesBackOnce() async throws {
        let (_, _, workspace, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        await document.delete(comment)
        await workspace.close(document.id)
        let (issue, gone) = (document.id, comment.comment)
        for isMoved in [false, true] {
            try await document.engine.run {
                let now = try $0.draft(issue: issue)
                let one = try $0.draft(issue: issue, .note(generation: now.generation, DraftNote(comment: gone, text: "Second thoughts", over: "First thoughts")))
                guard isMoved else { return }
                _ = try $0.draft(issue: issue, .note(generation: one.generation, DraftNote(comment: following(gone), text: "Second thoughts")))
            }
            let again = workspace.open(issue)
            await again.ready()
            XCTAssertEqual(again.reply, "Second thoughts")
            XCTAssertEqual(again.replyID, following(gone), "Every window names it alike")
            await again.store()
            let kept = try await notes(again)
            XCTAssertEqual(kept, ["Second thoughts"])
            again.reply = ""
            await again.store()
            await workspace.close(issue)
        }
    }

    /// Two parts of a reply got there, and nobody heard of either. Every window names what is
    /// left alike.
    func testTwoPartsThatAreThereUnseen() async throws {
        let (_, _, workspace, document) = try await desk()
        let (all, first) = ("Who brings the tickets? I do. And who drives?", newID())
        (document.reply, document.replyID) = (all, first)
        await document.store()
        await workspace.close(document.id)
        try await put("Who brings the tickets?", as: first, on: document)
        try await put("I do.", as: following(first), on: document)
        let again = workspace.open(document.id)
        await again.ready()
        XCTAssertEqual(again.reply, "And who drives?")
        XCTAssertEqual(again.replyID, following(first, by: 2))
        // The same in a window where someone typed all of that.
        let found: Paged<Comment> = try await workspace.pages("comment.list", ["issue": .string(document.id)])
        (again.reply, again.replyID) = (all, first)
        again.compare(found)
        XCTAssertEqual(again.reply, "And who drives?")
        XCTAssertEqual(again.replyID, following(first, by: 2))
    }

    /// The answer gets lost, and so does the first look after Reopen. The text still stands
    /// there, so they add to it or press Send again.
    func testSendingAgainAfterALostAnswer() async throws {
        for (added, there) in [("", ["Who brings the tickets?"]), (" Not me.", ["Who brings the tickets?", "Not me."])] {
            let (_, app, workspace, document) = try await desk()
            try keeper.next("comment.create", .unanswered)
            document.reply = "Who brings the tickets?"
            await document.send()
            XCTAssertTrue(workspace.disconnected)
            try keeper.next("issue.get", .refused("busy"))
            await app.reopen()
            XCTAssertEqual(document.reply, "Who brings the tickets?", "The window doesn't know yet")
            document.reply += added
            await document.send()
            let all = try await said(document)
            XCTAssertEqual(all, there)
            XCTAssertEqual(document.reply, "")
        }
    }

    /// This very comment is there, and the discussion can't be read at that moment. Nobody
    /// guesses what of it is missing.
    func testAReplyThatIsThereUnseen() async throws {
        let (_, _, workspace, document) = try await desk()
        try await post("Who brings the tickets?", for: document)
        let first = document.replyID
        try keeper.next("comment.list", .refused("busy"), times: 99)
        await document.refresh()
        XCTAssertTrue(document.discussionUnread)
        await document.send()
        XCTAssertEqual(workspace.toast?.message, "Part of this may be there already. Look before you send it again.")
        XCTAssertEqual(document.reply, "Who brings the tickets?")
        XCTAssertNotEqual(document.replyID, first)
        // They see that it is there, and write the next one.
        try keeper.next("", .stopped)
        await document.refresh()
        XCTAssertFalse(document.discussionUnread)
        XCTAssertEqual(document.comments.map(\.body), ["Who brings the tickets?"])
        document.reply = "I do."
        await document.send()
        let later = try await said(document)
        XCTAssertEqual(later, ["Who brings the tickets?", "I do."])
    }

    /// They open an issue where a reply waits, and send another one before its discussion shows.
    func testSendingBeforeTheDiscussionShows() async throws {
        let (_, _, workspace, document) = try await desk()
        document.reply = "I can bring them."
        await workspace.close(document.id)
        let again = workspace.open(document.id)
        let loading = Task { await again.load() }
        await moment("the issue shows") { again.detail != nil }
        again.reply = "Who brings the tickets?"
        await again.send()
        await loading.value
        XCTAssertEqual(again.reply, "I can bring them.")
        await again.send()
        let all = try await said(again)
        XCTAssertEqual(all, ["Who brings the tickets?", "I can bring them."])
        XCTAssertEqual(again.reply, "")
    }

    func testTheNextReplyKeepsItsSpaces() async throws {
        let (_, _, _, document) = try await desk()
        document.reply = "The train leaves at nine."
        try await press({ await document.send() }, on: document) { document.reply += " And " }
        XCTAssertEqual(document.reply, "And ")
        document.reply += "bring the tickets"
        await document.send()
        // The first line is as far in as the others.
        document.reply = "\n  \n    let a = 1\n    let b = 2\n\n"
        await document.send()
        let all = try await said(document)
        XCTAssertEqual(all, ["The train leaves at nine.", "And bring the tickets", "    let a = 1\n    let b = 2"])
        let comment = try XCTUnwrap(document.comments.last)
        document.change(comment)
        document.type("  - bags\n  - tickets\n", in: comment)
        await document.save(comment)
        XCTAssertEqual(document.comments.last?.body, "  - bags\n  - tickets")
        XCTAssertTrue(document.edits.isEmpty)
        // What counts as sent, and what is left of it.
        XCTAssertEqual([sendable(" a \n"), sendable("\n\n"), sendable("")], [" a", "", ""])
        XCTAssertEqual(rest(of: "One\n\n  two ", after: "One"), "  two ")
        XCTAssertEqual(rest(of: "One   ", after: "One"), "")
        XCTAssertEqual(rest(of: "Something else", after: "One"), "Something else")
        XCTAssertEqual(rest(of: "\nOne\r\ntwo", after: "One\ntwo"), "")
    }

    func testSendingInTrashSaysWhereTheIssueIs() async throws {
        let (_, _, workspace, document) = try await desk()
        document.reply = "The train leaves at nine."
        let row = try XCTUnwrap(document.detail?.row)
        let preview = try await workspace.previewDelete(row)
        let params = document.engine.write(["issue": .string(document.id), "expected": .string(row.revision),
            "scopeDigest": .string(preview.scopeDigest), "viewSequence": .string(preview.viewSequence)], op: newID())
        let _: Receipt = try await document.engine.call("issue.delete", params)
        await workspace.catchUp()
        XCTAssertTrue(document.isInTrash)
        await document.send()
        XCTAssertEqual(workspace.toast?.message, "This issue is in Trash. Restore it, then send your comment.")
        XCTAssertEqual(document.reply, "The train leaves at nine.")
        await document.putBack()
        await document.send()
        let all = try await said(document)
        XCTAssertEqual(all, ["The train leaves at nine."])
    }

    // MARK: A comment under change

    func testCancelTakesASaveBack() async throws {
        let (_, _, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Something they regret", in: comment)
        try await press({ await document.save(comment) }, on: document) {
            document.cancel(comment)
            document.change(comment)
        }
        let all = try await said(document)
        XCTAssertEqual(all, ["First thoughts"])
        XCTAssertEqual(document.edits[comment.comment]?.text, "First thoughts")
    }

    /// Nobody else touches the comment, so nobody is asked to choose, not even for a moment.
    func testTheirOwnSaveIsNoChangeToChooseFrom() async throws {
        let (_, app, workspace, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        for number in 1...3 { await workspace.open(try await issue(app, "Another \(number)")).ready() }
        document.change(comment)
        document.type("First thoughts, and a second", in: comment)
        let witness = Witness { document.comments.first.flatMap { document.latest($0) } ?? "-" }
        try await press({ await document.save(comment) }, on: document) {
            document.type("First thoughts, and a second, and a third", in: comment)
        }
        XCTAssertEqual(witness.seen, ["-"])
        XCTAssertEqual(document.comments.first?.body, "First thoughts, and a second")

        // The save works, and the look right after it doesn't.
        try keeper.next("comment.list", .refused("busy"))
        try await press({ await document.save(comment) }, on: document) {
            document.type("First thoughts, a third, and a fourth", in: comment)
        }
        XCTAssertNil(document.latest(try XCTUnwrap(document.comments.first)))

        // They go back to the words before while it is being saved. That is a change as well.
        try await press({ await document.save(comment) }, on: document) {
            document.type("First thoughts, and a second, and a third", in: comment)
        }
        XCTAssertEqual(document.comments.first?.body, "First thoughts, a third, and a fourth")
        XCTAssertEqual(document.edits[comment.comment]?.text, "First thoughts, and a second, and a third")
        await document.save(comment)
        XCTAssertEqual(document.comments.first?.body, "First thoughts, and a second, and a third")
        XCTAssertTrue(document.edits.isEmpty)
    }

    /// The answer to Save gets lost, and it worked. They type on, and go on after Reopen or
    /// after Formola was quit.
    func testNobodyIsAskedAboutTheirOwnTextAfterALostAnswer() async throws {
        for quits in [false, true] {
            var (_, app, workspace, document) = try await desk()
            let comment = try await say("First thoughts", on: document)
            document.change(comment)
            document.type("First thoughts, and a second", in: comment)
            try keeper.next("comment.update", .unanswered)
            await document.save(comment)
            XCTAssertTrue(workspace.disconnected)
            document.type("First thoughts, and a second, and a third", in: comment)
            if quits {
                let loose = await app.looseEnd()
                XCTAssertNil(loose)
                (app, document) = try await reopened(app, document.id)
                workspace = try XCTUnwrap(app.workspace)
            } else { await app.reopen() }
            let now = try XCTUnwrap(document.comments.first)
            XCTAssertEqual(now.body, "First thoughts, and a second")
            XCTAssertNil(document.latest(now))
            XCTAssertEqual(document.edits[now.comment]?.text, "First thoughts, and a second, and a third")
            await document.save(now)
            XCTAssertEqual(document.comments.first?.body, "First thoughts, and a second, and a third")
            XCTAssertFalse(workspace.disconnected)
        }
        // With nothing typed since, the comment is simply there.
        let (_, app, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Second thoughts", in: comment)
        try keeper.next("comment.update", .unanswered)
        await document.save(comment)
        await app.reopen()
        XCTAssertTrue(document.edits.isEmpty)
        XCTAssertEqual(document.comments.first?.body, "Second thoughts")
        await document.store()
        let kept = try await notes(document)
        XCTAssertTrue(kept.isEmpty)
    }

    /// They save and type on, the answer gets lost, and Formola starts again.
    func testNobodyIsAskedAboutTheirOwnTextAfterANewStart() async throws {
        let (_, app, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Second thoughts", in: comment)
        try keeper.next("comment.update", .unanswered)
        try await press({ await document.save(comment) }, on: document) {
            document.type("Second thoughts, and a third", in: comment)
        }
        let (_, again) = try await reopened(app, document.id)
        let now = try XCTUnwrap(again.comments.first)
        XCTAssertEqual(now.body, "Second thoughts")
        XCTAssertEqual(again.edits[now.comment]?.text, "Second thoughts, and a third")
        XCTAssertNil(again.latest(now))
    }

    /// They save, type on and take that back again. Then nothing waits any more.
    func testNothingWaitsOnceItSaysTheSame() async throws {
        let (_, _, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Second thoughts", in: comment)
        try await press({ await document.save(comment) }, on: document) {
            document.type("Second thoughts, and a third", in: comment)
        }
        XCTAssertEqual(document.comments.first?.body, "Second thoughts")
        document.type("Second thoughts", in: comment)
        XCTAssertNil(document.typed(.comment(comment.comment)))
        await document.store()
        let kept = try await notes(document)
        XCTAssertEqual(kept, [])
    }

    /// The save works, and then nothing can be read. The list on screen is older than that save.
    func testAnOlderListAsksNobody() async throws {
        let (_, _, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Second thoughts", in: comment)
        try keeper.next("comment.list", .refused("busy"), times: 99)
        try await press({ await document.save(comment) }, on: document) {
            document.type("Second thoughts, and a third", in: comment)
        }
        XCTAssertEqual(document.comments.first?.body, "First thoughts")
        XCTAssertNil(document.latest(try XCTUnwrap(document.comments.first)))
        try keeper.next("", .stopped)
        await document.refresh()
        XCTAssertEqual(document.comments.first?.body, "Second thoughts")
        XCTAssertNil(document.latest(try XCTUnwrap(document.comments.first)))
        await document.save(comment)
        XCTAssertEqual(document.comments.first?.body, "Second thoughts, and a third")
    }

    /// They save, and begin again from what the window still shows. So does a Cancel that came
    /// too late.
    func testBeginningAgainBeforeTheListIsBack() async throws {
        let (_, _, _, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type("Second thoughts", in: comment)
        try keeper.next("comment.list", .refused("busy"), times: 99)
        await document.save(comment)
        XCTAssertTrue(document.edits.isEmpty)
        let old = try XCTUnwrap(document.comments.first)
        XCTAssertEqual(old.body, "First thoughts")
        document.change(old)
        document.type("First thoughts, and more", in: old)
        try keeper.next("", .stopped)
        await document.refresh()
        let now = try XCTUnwrap(document.comments.first)
        XCTAssertEqual(now.body, "Second thoughts")
        XCTAssertNil(document.latest(now))
        await document.store()
        let kept = try await document.engine.run { [id = document.id] in try $0.draft(issue: id) }
        XCTAssertEqual(kept.draft?.notes.map(\.over), ["Second thoughts"])
        await document.save(now)
        XCTAssertEqual(document.comments.first?.body, "First thoughts, and more")
    }

    /// What Formola refused was never there, so nothing about it is remembered.
    func testARefusedCommentIsNotTheirs() async throws {
        let (_, _, workspace, document) = try await desk()
        let comment = try await say("First thoughts", on: document)
        document.change(comment)
        document.type(String(repeating: "a", count: 9000), in: comment)
        await document.save(comment)
        XCTAssertEqual(workspace.toast?.message, "Formola can't save this text. It may be too long.")
        document.type("One\u{7}two", in: comment)
        await document.save(comment)
        XCTAssertEqual(workspace.toast?.message, "Formola can't save this text. It holds characters nobody can see, such as from a terminal.")
        XCTAssertEqual(document.edits[comment.comment]?.asked, [])
        document.type("First thoughts", in: comment)
        await document.store()
        let kept = try await notes(document)
        XCTAssertTrue(kept.isEmpty, "It says the same as before")
    }

    // MARK: Text whose issue is gone for good

    private func titles(_ workspace: WorkspaceModel) async throws -> [String] {
        let page: ListPage = try await workspace.engine.call("issue.list", ["groupBy": .string("none"), "sortBy": .string("latestChange"),
                                                                             "showDone": .bool(true), "limit": .integer(100)])
        return page.items.map(\.title).filter { $0 != "Plan the trip" }
    }

    /// Something fails halfway. The next try goes on from there, and makes nothing twice.
    func testKeptTextIsWrittenDownOnce() async throws {
        let (_, _, workspace, _) = try await desk()
        let gone = newID()
        func row(_ body: String, comment: Bool = true) -> [String: Value] {
            ["issue": .string(gone), "key": .string("COR-9"), "title": .string("Book the hotel"), "body": .string(body)]
                .merging(comment ? ["comment": .string(newID())] : [:]) { $1 }
        }
        try keeper.keep([row("With a view", comment: false), row("Near the station"), row(""), row("Not too loud")])
        await workspace.loadKept()
        let lost = try XCTUnwrap(workspace.kept.first)
        for fate in [Keeper.Fate.refused("busy"), .refused("busy")] {
            try keeper.next("comment.create", fate)
            await workspace.reuse(lost)
            XCTAssertEqual(workspace.kept.count, 1)
        }
        let one = try await titles(workspace)
        XCTAssertEqual(one, ["Book the hotel"])
        await workspace.reuse(lost)
        XCTAssertEqual(workspace.toast?.message, "COR-2 has your text now.")
        XCTAssertTrue(workspace.kept.isEmpty)
        let row = try XCTUnwrap(workspace.rows.first { $0.title == "Book the hotel" })
        let comments: Page<Comment> = try await workspace.engine.call("comment.list", ["issue": .string(row.issue)])
        XCTAssertEqual(comments.items.map(\.body), ["Near the station", "Not too loud"])
    }

    /// One text is too long for a comment. The rest gets there once, and the message says so.
    func testKeptTextThatIsTooLongStays() async throws {
        let (_, _, workspace, _) = try await desk()
        let gone = newID(), long = String(repeating: "a", count: 9000)
        try keeper.keep([["issue": .string(gone), "key": .string("COR-9"), "title": .string("Book the hotel"), "body": .string("With a view")],
                         ["issue": .string(gone), "key": .string("COR-9"), "title": .string("Book the hotel"),
                          "comment": .string(newID()), "body": .string(long)],
                         ["issue": .string(gone), "key": .string("COR-9"), "title": .string("Book the hotel"),
                          "comment": .string(newID()), "body": .string("Near the station")]])
        await workspace.loadKept()
        for _ in 1...3 {
            await workspace.reuse(try XCTUnwrap(workspace.kept.first))
            XCTAssertEqual(workspace.toast?.message, "COR-2 has the rest. Formola can't use this text as it is. It may be too long. Copy it, then throw it away here.")
        }
        let all = try await titles(workspace)
        XCTAssertEqual(all, ["Book the hotel"])
        let row = try XCTUnwrap(workspace.rows.first { $0.title == "Book the hotel" })
        let comments: Page<Comment> = try await workspace.engine.call("comment.list", ["issue": .string(row.issue)])
        XCTAssertEqual(comments.items.map(\.body), ["Near the station"])
        // They threw the new one away meanwhile, and want it after all.
        await workspace.delete(row, preview: try await workspace.previewDelete(row))
        await workspace.reuse(try XCTUnwrap(workspace.kept.first))
        XCTAssertEqual(workspace.rows.first { $0.title == "Book the hotel" }?.key, "COR-3")
    }
}
