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

    /// Opens the issue in another running copy.
    private func copy(of document: IssueDocument, on mac: Mac) async throws -> IssueDocument {
        let profile = folder.appendingPathComponent(newID())
        try FileManager.default.createDirectory(at: profile, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let copy = AppModel(installation: mac.installation, profile: profile, computer: "Desk", sync: mac.worker)
        copies.append(copy)
        await copy.start()
        let other = try XCTUnwrap(copy.workspace?.open(document.id))
        await other.load()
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
        await two.follow()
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
        await two.follow()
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
        // Now the first one has to choose.
        await one.save(comment)
        XCTAssertEqual(one.latest(try XCTUnwrap(one.comments.first)), "First thoughts, by the second")
        XCTAssertEqual(one.edits[comment.comment]?.text, "First thoughts, by the first")
        one.useLatest(try XCTUnwrap(one.comments.first))
        XCTAssertEqual(one.edits[comment.comment]?.text, "First thoughts, by the second")
    }
}
