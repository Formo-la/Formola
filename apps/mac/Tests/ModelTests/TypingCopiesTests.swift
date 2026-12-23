import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// The same issue in two running copies of Formola on one Mac. The engine keeps one text per
/// field and comment for both, so each has to notice what the other one types.
@MainActor
final class TypingCopiesTests: TypingDesk {
    private var copies: [AppModel] = []

    override func tearDown() async throws {
        for copy in copies { await copy.finish() }
        copies = []
        try await super.tearDown()
    }

    /// Another copy of Formola on this Mac. It isn't running yet.
    private func copy(on mac: Mac) throws -> AppModel {
        let profile = folder.appendingPathComponent(newID())
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let copy = formola(on: mac, profile: profile, computer: "Desk")
        copies.append(copy)
        return copy
    }

    /// Opens the issue in another running copy.
    private func copy(of document: IssueDocument, on mac: Mac) async throws -> IssueDocument {
        let copy = try copy(on: mac)
        await copy.start()
        let other = try XCTUnwrap(copy.workspace?.open(document.id))
        await other.ready()
        return other
    }

    func testNeitherReplacesTheOthersText() async throws {
        let (mac, _, _, one) = try await desk()
        let two = try await copy(of: one, on: mac)
        await leave("Typed in the first copy", in: one)
        type("Typed in the second copy", in: two)
        await two.commit(.body, .blur)
        XCTAssertEqual(two.saveState, .stale)
        XCTAssertEqual(two.latest(.body), "Typed in the first copy")
        XCTAssertEqual(two.body, "Typed in the second copy")
        await two.keepDraft()
        XCTAssertEqual(two.saveState, .saved)
        // The first one asks as well.
        await one.commit(.body, .blur)
        XCTAssertEqual(one.saveState, .stale)
        XCTAssertEqual(one.latest(.body), "Typed in the second copy")
        await one.useLatest()
        XCTAssertEqual(one.body, "Typed in the second copy")
        XCTAssertEqual(one.saveState, .saved)
        // The latest can also be a text nobody saved. It still belongs to whoever types it.
        await leave("Typed in the first copy again", in: one)
        await leave("Typed in the second copy again", in: two)
        XCTAssertEqual(two.saveState, .stale)
        await two.useLatest()
        XCTAssertEqual(two.body, "Typed in the first copy again")
        let kept = try await waiting(one)
        XCTAssertEqual(kept?.body, "Typed in the first copy again")
    }

    func testTheyWriteInDifferentPlaces() async throws {
        let (mac, _, _, one) = try await desk()
        let two = try await copy(of: one, on: mac)
        await leave("From the first", in: one)
        await leave("From the second", .title, in: two)
        XCTAssertEqual(two.saveState, .unsaved, "Nothing is wrong with that")
        await one.commit(.body, .blur)
        XCTAssertEqual(one.saveState, .saved)
        await two.commit(.title, .blur)
        XCTAssertEqual(two.saveState, .saved)
        let now = try await stored(one)
        XCTAssertEqual([now.title, now.body], ["From the second", "From the first"])
    }

    /// Text that was only found in a window goes on with whoever types it, and ends with them.
    func testFoundTextFollowsItsWriter() async throws {
        let (mac, _, _, one) = try await desk()
        await leave("A thought", in: one)
        let two = try await copy(of: one, on: mac)
        XCTAssertEqual(two.body, "A thought")
        XCTAssertEqual(two.saveState, .unsaved)
        XCTAssertTrue(two.pausing.isEmpty, "Nobody else saves it")
        await leave("A thought, and another", in: one)
        await two.refresh()
        XCTAssertEqual(two.body, "A thought, and another")
        // The second one lets go of what it shows, not of what was typed since.
        await leave("A thought, another, and a third", in: one)
        await two.escape(.body)
        XCTAssertEqual(two.body, "")
        XCTAssertEqual(two.saveState, .saved)
        let kept = try await waiting(one)
        XCTAssertEqual(kept?.body, "A thought, another, and a third")
        await two.load()
        XCTAssertEqual(two.body, "A thought, another, and a third")
        await one.escape(.body)
        await two.refresh()
        XCTAssertEqual(two.body, "")
        XCTAssertEqual(two.saveState, .saved)
        await two.store()
        let left = try await waiting(one)
        XCTAssertEqual(left?.unsaved ?? [], [])
    }

    /// The second copy drops everything while the first one goes on in one place.
    func testWhatTheOtherCopyDroppedIsStoredAgain() async throws {
        let (mac, _, _, one) = try await desk()
        await leave("Plan the trip to Rome", .title, in: one)
        await leave("Day one", in: one)
        let two = try await copy(of: one, on: mac)
        await two.escape(.title)
        await two.escape(.body)
        type("Day one, and day two", in: one)
        one.pausing[.body]?.cancel()
        let stored = await one.store()
        XCTAssertTrue(stored)
        let kept = try await waiting(one)
        XCTAssertEqual([kept?.title, kept?.body], ["Plan the trip to Rome", "Day one, and day two"])
    }

    func testBothGoOnWithTheSameReply() async throws {
        let (mac, _, _, one) = try await desk()
        let early = try await copy(of: one, on: mac)
        one.reply = "Who brings the tickets?"
        await one.store()
        await leave("Plan the trip to Rome", .title, in: early)
        XCTAssertEqual(early.kept?.draft?.notes.map(\.text), ["Who brings the tickets?"])
        await early.commit(.title, .blur)
        XCTAssertEqual(early.reply, "", "It is being written somewhere else")
        let two = try await copy(of: one, on: mac)
        XCTAssertEqual(two.reply, "Who brings the tickets?")
        one.reply = "Who brings the tickets? I could."
        await one.store()
        two.reply = "Who brings the tickets? Not me."
        await two.store()
        let kept = try await notes(one)
        XCTAssertEqual(kept, ["Who brings the tickets? I could.", "Who brings the tickets? Not me."])
        await one.send()
        await two.send()
        XCTAssertEqual(two.comments.map(\.body), ["Who brings the tickets? I could.", "Who brings the tickets? Not me."])
        for document in [one, two] {
            try await until("nothing is kept of it") { document.own.isEmpty }
        }
        let left = try await notes(one)
        XCTAssertEqual(left, [])
    }

    /// The other copy went on with this very reply, and this window has just heard of it.
    func testEachSendsItsOwnReply() async throws {
        let (mac, _, _, one) = try await desk()
        one.reply = "Who brings the tickets?"
        await one.store()
        let two = try await copy(of: one, on: mac)
        two.reply = "Who brings the tickets? Not me."
        await two.store()
        one.adopt(try XCTUnwrap(two.kept))
        await one.send()
        XCTAssertEqual(one.reply, "")
        XCTAssertEqual(one.comments.map(\.body), ["Who brings the tickets?"])
        try await until("nothing is kept of it") { one.own.isEmpty }
        let left = try await notes(one)
        XCTAssertEqual(left, ["Who brings the tickets? Not me."])
        await two.send()
        XCTAssertEqual(two.comments.map(\.body), ["Who brings the tickets?", "Who brings the tickets? Not me."])
    }

    /// Both show the same waiting reply, and one has sent it. The other one adds to it before it
    /// hears of that, and types on once Send is pressed.
    func testOnlyTheRestOfAReplyIsPosted() async throws {
        let (mac, _, _, one) = try await desk()
        one.reply = "Who brings the tickets?"
        await one.store()
        let two = try await copy(of: one, on: mac)
        let deaf = await Hold(two.engine)
        await one.send()
        XCTAssertEqual(two.reply, "Who brings the tickets?", "It hasn't heard of it")
        two.reply += " Not me."
        deaf.release()
        let busy = await Busy(two)
        let sending = Task { await two.send() }
        try await until("it is on its way") { two.sending }
        two.reply += " And who dri"
        busy.release()
        await sending.value
        XCTAssertEqual(two.comments.map(\.body), ["Who brings the tickets?", "Not me."])
        XCTAssertEqual(two.reply, "And who dri")

        // This time the other one goes on with it, and this window learns that during Send.
        two.reply = "Ada brings food."
        await two.store()
        let three = try await copy(of: two, on: mac)
        three.reply += " And drinks."
        await three.store()
        two.adopt(try XCTUnwrap(three.kept))
        two.reply += " "
        let held = await Busy(two)
        let again = Task { await two.send() }
        try await until("it is on its way") { two.sending }
        two.reply += "And who dri"
        held.release()
        await again.value
        XCTAssertEqual(two.comments.map(\.body), ["Who brings the tickets?", "Not me.", "Ada brings food."])
        XCTAssertEqual(two.reply, "And who dri")
    }

    /// A part of a reply is there. Whoever writes it goes on with the rest, and nobody else.
    func testTheRestStaysWithItsWriter() async throws {
        let (mac, _, _, one) = try await desk()
        one.reply = "Who brings the tickets? Not me."
        await one.store()
        let two = try await copy(of: one, on: mac)
        XCTAssertEqual(two.reply, "Who brings the tickets? Not me.")
        let deaf = await Hold(one.engine)
        try await put("Who brings the tickets?", as: try XCTUnwrap(one.replyID), on: two)
        await two.refresh()
        XCTAssertEqual(two.reply, "")
        deaf.release()
        await one.refresh()
        XCTAssertEqual(one.reply, "Not me.")
        await one.store()
        await two.refresh()
        XCTAssertEqual(two.reply, "")
    }

    /// Nobody replaces what someone types in a comment that this window had only found.
    func testAFoundCommentIsTheirsOnceTheyType() async throws {
        let (mac, _, _, one) = try await desk()
        let comment = try await say("First thoughts", on: one)
        one.change(comment)
        one.type("Second thoughts", in: comment)
        await one.store()
        let two = try await copy(of: one, on: mac)
        XCTAssertEqual(two.edits[comment.comment]?.text, "Second thoughts")
        two.type("Second thoughts, by the second", in: comment)
        two.storing?.cancel()
        one.type("Second thoughts, by the first", in: comment)
        await one.store()
        await two.refresh()
        XCTAssertEqual(two.edits[comment.comment]?.text, "Second thoughts, by the second")
        await two.store()
        XCTAssertEqual(two.latest(comment), "Second thoughts, by the first")
    }

    /// Nobody types in the second copy. So it shows what became of the text in the first one,
    /// and offers no earlier version of it.
    func testFoundRepliesAndCommentsFollowTheirWriter() async throws {
        let (mac, _, _, one) = try await desk()
        let comment = try await say("First thoughts", on: one)
        one.reply = "Who brings the tickets?"
        one.change(comment)
        one.type("Second thoughts", in: comment)
        await one.store()
        let two = try await copy(of: one, on: mac)
        XCTAssertEqual(two.reply, "Who brings the tickets?")
        XCTAssertEqual(two.edits[comment.comment]?.text, "Second thoughts")
        one.reply += " Not me."
        one.type("Second thoughts, and a third", in: comment)
        await one.store()
        try await change(one, ["priority": .string("high")])
        await two.workspace.catchUp()
        XCTAssertEqual(two.reply, "Who brings the tickets? Not me.")
        XCTAssertEqual(two.edits[comment.comment]?.text, "Second thoughts, and a third")
        // Again and again, as long as nobody types there.
        one.reply += " Or maybe me."
        one.type("Second thoughts, a third and a fourth", in: comment)
        await one.store()
        try await change(one, ["priority": .string("medium")])
        await two.workspace.catchUp()
        XCTAssertEqual(two.reply, "Who brings the tickets? Not me. Or maybe me.")
        XCTAssertEqual(two.edits[comment.comment]?.text, "Second thoughts, a third and a fourth")

        let witness = Witness { two.comments.first.flatMap { two.latest($0) } ?? "-" }
        await one.save(comment)
        await one.send()
        await two.workspace.catchUp()
        XCTAssertEqual(two.reply, "")
        XCTAssertTrue(two.edits.isEmpty)
        XCTAssertEqual(witness.seen, ["-"], "Nobody is asked about a text of their own")
        XCTAssertEqual(two.comments.map(\.body), ["Second thoughts, a third and a fourth", "Who brings the tickets? Not me. Or maybe me."])
        for document in [two, one] { await document.workspace.close(document.id) }
        let left = try await notes(one)
        XCTAssertEqual(left, [])

        // What the first one drops is dropped in both.
        let again = one.workspace.open(one.id)
        await again.ready()
        again.reply = "Never mind"
        await again.store()
        let other = try await copy(of: again, on: mac)
        again.reply = ""
        await again.store()
        try await change(again, ["priority": .string("low")])
        await other.workspace.catchUp()
        XCTAssertEqual(other.reply, "")
        // Once someone types in it, it is theirs.
        again.reply = "Who drives?"
        await again.store()
        let third = try await copy(of: again, on: mac)
        third.reply = "Who drives? Ada?"
        await third.store()
        again.reply = ""
        await again.store()
        try await change(again, ["priority": .string("none")])
        await third.workspace.catchUp()
        XCTAssertEqual(third.reply, "Who drives? Ada?")
        let kept = try await notes(third)
        XCTAssertEqual(kept, ["Who drives? Ada?"])
    }

    /// Formola brings its tabs back while someone opens one of these issues from the list.
    func testAnIssueHasOneTab() async throws {
        let (mac, app, workspace, document) = try await desk()
        let name = "tabs-\(workspace.engine.workspace).json"
        let copy = try copy(on: mac)
        try FileManager.default.copyItem(at: app.profile.appendingPathComponent(name), to: copy.profile.appendingPathComponent(name))
        let starting = Task { await copy.start() }
        await moment("the list is there") { copy.workspace?.rows.isEmpty == false }
        let model = try XCTUnwrap(copy.workspace)
        let mine = model.open(document.id)
        await starting.value
        await mine.ready()
        XCTAssertEqual(model.documents.count, 1)
        XCTAssertTrue(model.documents.first === mine)
    }

    func testBothChangeTheSameComment() async throws {
        let (mac, _, _, one) = try await desk()
        let comment = try await say("First thoughts", on: one)
        let two = try await copy(of: one, on: mac)
        for document in [one, two] { document.change(comment) }
        one.type("First thoughts, by the first", in: comment)
        await one.store()
        two.type("First thoughts, by the second", in: comment)
        await two.save(comment)
        XCTAssertEqual(two.latest(comment), "First thoughts, by the first")
        let before: Paged<Comment> = try await one.workspace.pages("comment.list", ["issue": .string(one.id)])
        XCTAssertEqual(before.items.map(\.body), ["First thoughts"], "They choose first")
        await two.keepMine(comment)
        XCTAssertEqual(two.comments.first?.body, "First thoughts, by the second")
        try await until("nothing is kept of it") { two.own.isEmpty }
        // Now the first one has to choose. The engine has their text, so nothing gets lost
        // when the tab closes, and they are asked again when it is back.
        await one.save(comment)
        XCTAssertEqual(one.latest(try XCTUnwrap(one.comments.first)), "First thoughts, by the second")
        XCTAssertEqual(one.edits[comment.comment]?.text, "First thoughts, by the first")
        await one.workspace.close(one.id)
        XCTAssertEqual(one.workspace.documents.count, 0)
        let back = one.workspace.open(one.id)
        await back.ready()
        XCTAssertEqual(back.latest(try XCTUnwrap(back.comments.first)), "First thoughts, by the second")
        XCTAssertEqual(back.edits[comment.comment]?.text, "First thoughts, by the first")
        // What the second one types over that is in this window alone. It can't close.
        two.change(try XCTUnwrap(two.comments.first))
        two.type("First thoughts, by both", in: comment)
        await two.workspace.close(two.id)
        XCTAssertEqual(two.workspace.toast?.message, "COR-1 can't close yet. A comment you are changing says something else by now. Choose which text to keep.")
        XCTAssertEqual(two.workspace.documents.count, 1)
        two.useLatest(try XCTUnwrap(two.comments.first))
        XCTAssertEqual(two.edits[comment.comment]?.text, "First thoughts, by the first")
    }
}
