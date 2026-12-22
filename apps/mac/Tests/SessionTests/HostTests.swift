import Foundation
import XCTest
@testable import FormolaProcess

private func uuid() -> String { UUID().uuidString.lowercased() }

private struct Fixture {
    let home: URL
    let workspace: String
    let installation: Installation

    init() throws {
        let env = ProcessInfo.processInfo.environment
        guard let helper = env["TEST_HELPER"], let root = env["TEST_HOME"], let id = env["TEST_WORKSPACE"]
        else { throw XCTSkip("Run tests/native.py for host integration.") }
        home = URL(fileURLWithPath: root)
        workspace = id
        installation = Installation(executable: URL(fileURLWithPath: helper), home: home)
    }

    func peer(_ mode: String) -> Installation {
        Installation(executable: home.appendingPathComponent(mode), home: home)
    }

    func create(_ session: Session, _ issue: String) throws -> Receipt {
        let caps = try XCTUnwrap(session.capabilities)
        return try session.request("issue.create", ["op": .string(uuid()), "incarnation": .string(caps.incarnation),
            "issue": .string(issue), "fields": .object(["title": .string("Initial")])], as: Receipt.self)
    }
}

final class HostTests: XCTestCase {
    func testSetupAndIdentity() throws {
        let f = try Fixture()
        let registry = f.installation
        XCTAssertThrowsError(try registry.create(name: ""))
        let created = try registry.create(name: "Field notes")
        let sample = try registry.syntheticSample()
        XCTAssertNotEqual(created.workspace, sample.workspace)
        XCTAssertEqual(try registry.select(workspace: created.workspace).incarnation, created.incarnation)
        var ids: Set<String> = []
        var cursor: String?
        repeat {
            let page = try registry.list(cursor: cursor, limit: 1)
            XCTAssertEqual(page.selected, created.workspace)
            guard case let .ready(item) = page.items.first else { return XCTFail("Expected a registration") }
            guard ids.insert(item.workspace).inserted else { return XCTFail("Repeated registration") }
            cursor = page.next
        } while cursor != nil
        XCTAssertTrue(ids.isSuperset(of: [created.workspace, sample.workspace, f.workspace]))
        XCTAssertThrowsError(try registry.list(limit: 101))
        XCTAssertThrowsError(try registry.connect(workspace: created.workspace, expectedIncarnation: uuid()))
        let session = try registry.connect(workspace: created.workspace, expectedIncarnation: created.incarnation)
        XCTAssertEqual(try session.status().mode, .writable)
        XCTAssertEqual(try session.status().sync, .off)
        session.close()
        try registry.verifyStore(workspace: created.workspace)

        let opened = try registry.connect(workspace: sample.workspace)
        let initial = try opened.status()
        XCTAssertThrowsError(try registry.removeSample(reviewed: initial)) {
            XCTAssertEqual(($0 as? Failure)?.code, "busy")
        }
        _ = try f.create(opened, uuid())
        let changed = try opened.status()
        opened.close()
        XCTAssertThrowsError(try registry.removeSample(reviewed: initial)) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
        try registry.removeSample(reviewed: changed)
        XCTAssertThrowsError(try registry.connect(workspace: sample.workspace))
    }

    func testViewsAcrossHelperRestart() throws {
        let f = try Fixture()
        let ws = try f.installation.create(name: "Views")
        let session = try f.installation.connect(workspace: ws.workspace)
        defer { session.close() }
        XCTAssertTrue(try XCTUnwrap(session.capabilities).supportsViews)
        let issue = uuid(), key = uuid(), op = uuid()
        _ = try f.create(session, issue)
        let catalog = try session.request("view.list", [:], as: Value.self)
        let saved = try session.request("view.put", [
            "op": .string(op), "incarnation": .string(ws.incarnation),
            "scope": .string("personal"), "id": .string(key),
            "expected": try XCTUnwrap(catalog["personalRevision"]),
            "definition": .object(["name": .string("Review"),
                "query": try XCTUnwrap(catalog["builtin"]?["all"]?["query"]),
                "presentation": .object(["density": .string("compact")])])
        ], as: Receipt.self)
        session.close()
        let reopened = try f.installation.connect(workspace: ws.workspace, expectedIncarnation: ws.incarnation)
        defer { reopened.close() }
        XCTAssertEqual(try reopened.receipt(for: op, incarnation: ws.incarnation).revision, saved.revision)
        let params: [String: Value] = ["query": .string("personal/" + key)]
        let page = try reopened.request("issue.list", params, as: Value.self)
        let count = try reopened.request("issue.count", params, as: Value.self)
        XCTAssertEqual(count["counts"], page["counts"])
        guard case let .array(items) = page["items"] else { return XCTFail("Missing page") }
        XCTAssertEqual(items.count, 1)
        XCTAssertEqual(items.first?["issue"], .string(issue))
    }

    func testViewNegotiationPreservesLegacyLists() throws {
        let f = try Fixture()
        for mode in ["legacy-views", "unknown-views"] {
            let session = try f.peer(mode).connect(workspace: f.workspace)
            defer { session.close() }
            XCTAssertFalse(try XCTUnwrap(session.capabilities).supportsViews)
            XCTAssertThrowsError(try session.request("issue.list", ["query": .string("mine")], as: Value.self)) {
                guard case ProcessFailure.incompatible = $0 else { return XCTFail("Unnegotiated query") }
            }
            let page = try session.request("issue.list", [:], as: Value.self)
            XCTAssertEqual(page["items"], .array([]))
        }
    }

    func testTransferAndRecovery() throws {
        let f = try Fixture()
        let registry = f.installation
        let session = try registry.connect(workspace: f.workspace)
        let caps = try XCTUnwrap(session.capabilities)
        let issue = uuid()
        let receipt = try f.create(session, issue)
        session.close()
        let (recovered, known) = try registry.reconcile(previous: caps, operation: receipt.op)
        XCTAssertEqual(known?.revision, receipt.revision)
        recovered.close()
        let (reopened, absent) = try registry.reconcile(previous: caps, operation: uuid())
        XCTAssertNil(absent)
        reopened.close()
        for kind in [Installation.CopyKind.portable, .backup, .archive] {
            let file = f.home.appendingPathComponent(uuid())
            try registry.saveCopy(kind, workspace: f.workspace, to: file)
            XCTAssertThrowsError(try registry.saveCopy(kind, workspace: f.workspace, to: file))
            let alias = f.home.appendingPathComponent(uuid())
            try FileManager.default.createSymbolicLink(at: alias, withDestinationURL: file)
            XCTAssertThrowsError(try registry.openCopy(kind, from: alias)) { error in
                guard case ProcessFailure.invalid = error else { return XCTFail("Accepted file alias") }
            }
            let directory = f.home.appendingPathComponent(uuid())
            try FileManager.default.createSymbolicLink(at: directory, withDestinationURL: f.home)
            let throughAlias = directory.appendingPathComponent(uuid())
            XCTAssertThrowsError(try registry.saveCopy(kind, workspace: f.workspace, to: throughAlias)) { error in
                guard case ProcessFailure.invalid = error else { return XCTFail("Accepted directory alias") }
            }
            XCTAssertFalse(FileManager.default.fileExists(atPath: throughAlias.path))
            let registration = try registry.openCopy(kind, from: file)
            XCTAssertNotEqual(registration.workspace, caps.workspace)
            XCTAssertNotEqual(registration.incarnation, caps.incarnation)
            let copy = try registry.connect(workspace: registration.workspace)
            defer { copy.close() }
            XCTAssertEqual(try copy.request("issue.get", ["issue": .string(issue)], as: Value.self)["title"],
                           .string("Initial"))
            XCTAssertNil(try copy.draft(issue: issue).draft)
        }
    }

    func testCopyOutcomesSurviveTheHelperBoundary() throws {
        let fixture = try Fixture()
        let destination = fixture.home.appendingPathComponent(uuid())
        XCTAssertEqual(Installation.transferTimeout, .seconds(600))
        let uncertain = fixture.peer("uncertain-copy")
        XCTAssertThrowsError(try uncertain.saveCopy(.archive, workspace: fixture.workspace, to: destination)) {
            guard let failure = $0 as? Failure else { return XCTFail("Lost the helper outcome") }
            XCTAssertEqual(failure.code, "storage")
            XCTAssertEqual(failure.outcome, "unknown")
            XCTAssertFalse(failure.retryable)
        }
        XCTAssertThrowsError(try fixture.peer("trailing").saveCopy(
            .archive, workspace: fixture.workspace, to: destination)) {
            guard case ProcessFailure.unknown(operation: nil) = $0 else { return XCTFail("Lost copy outcome") }
        }
    }

    func testPastedPrivateLinkRequiresTheSelectedLocalRecord() throws {
        let f = try Fixture()
        let record = try f.installation.create(name: "Private")
        let session = try f.installation.connect(workspace: record.workspace)
        defer { session.close() }
        let issue = uuid()
        let link = "https://app.formo.la/open#\(record.workspace)/\(issue)"
        XCTAssertNil(session.resolvePrivateLink(link))
        _ = try f.create(session, issue)
        let head = try session.status().head
        XCTAssertEqual(session.resolvePrivateLink(link)?.issue, issue)
        for invalid in [link + "?q=1", link + "/", link.uppercased(),
                        link.replacingOccurrences(of: "app.", with: "user@app."),
                        link.replacingOccurrences(of: record.workspace, with: uuid())] {
            XCTAssertNil(session.resolvePrivateLink(invalid))
        }
        XCTAssertEqual(try session.status().head, head)
    }

    func testCopyAndUndoRequireReview() throws {
        let f = try Fixture()
        let record = try f.installation.create(name: "Review")
        let session = try f.peer("session-only").connect(workspace: record.workspace)
        defer { session.close() }
        let issue = uuid()
        let first = try f.create(session, issue)
        let params: [String: Value] = ["issue": .string(issue), "op": .string(uuid()),
            "incarnation": .string(record.incarnation), "expected": .string(first.revision),
            "patch": .object(["title": .string("# [Edit]"), "labels": .array([.string("Unselected")])])]
        let edited = try session.request("issue.update", params, as: Receipt.self)
        let head = try session.status().head
        let plain = try session.copyPreview(issue: issue, expected: edited.revision, viewSequence: head)
        XCTAssertTrue(plain.text.hasPrefix(##"# \# \[Edit\]"##))
        XCTAssertFalse(plain.provisional)
        XCTAssertFalse(plain.historyTruncated)
        let extra = try session.copyPreview(issue: issue, expected: edited.revision, viewSequence: head, historyLimit: 1)
        XCTAssertTrue(extra.text.hasPrefix(plain.text))
        XCTAssertTrue(extra.historyTruncated)
        XCTAssertFalse(extra.text.contains("Unselected"))
        XCTAssertFalse(extra.text.contains(issue))
        let other = uuid()
        _ = try f.create(session, other)
        XCTAssertThrowsError(try session.copyPreview(issue: issue, expected: edited.revision, viewSequence: head)) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
        let current = try session.status().head
        let undo = UndoIntent(issue: issue, original: edited.op, op: uuid())
        let missing = UndoIntent(issue: other, original: uuid(), op: uuid())
        let proposals = try session.prepareUndo([undo, missing])
        XCTAssertEqual(current, try session.status().head)
        guard case let .command(matched, method, inverse) = proposals[0], matched == undo,
              case let .unavailable(unresolved, code) = proposals[1], unresolved == missing
        else { return XCTFail("Lost partial Undo result") }
        XCTAssertEqual(code, "unknown")
        XCTAssertEqual(method, "issue.update")
        XCTAssertEqual(inverse["patch"]?["title"], .string("Initial"))
        let receipt = try session.request(method, inverse, as: Receipt.self)
        XCTAssertEqual(receipt.op, undo.op)
        XCTAssertEqual(try session.request(method, inverse, as: Receipt.self).revision, receipt.revision)
        XCTAssertEqual(try session.request("issue.get", ["issue": .string(issue)], as: Value.self)["title"],
                       .string("Initial"))
        XCTAssertThrowsError(try session.prepareUndo([missing, missing]))
    }

    func testAdversarialChildren() throws {
        let f = try Fixture()
        for name in ["missing", "limits"] {
            XCTAssertThrowsError(try f.peer(name).connect(workspace: f.workspace))
        }
        XCTAssertThrowsError(try f.peer("trailing").create(name: "Test")) {
            guard case ProcessFailure.unknown(operation: nil) = $0 else { return XCTFail("Lost setup outcome") }
        }
        let badPage = try f.peer("cursor").connect(workspace: f.workspace)
        XCTAssertThrowsError(try badPage.changes(after: "start"))
        XCTAssertNil(badPage.capabilities)
        let replay = try f.peer("replay").connect(workspace: f.workspace)
        var feed = try ChangeFeed(session: replay)
        XCTAssertThrowsError(try feed.catchUp(using: replay) { _ in })
        XCTAssertEqual(feed.cursor, "a")
        XCTAssertNil(replay.capabilities)
        let lost = try f.peer("eof").connect(workspace: f.workspace)
        let op = uuid()
        let caps = try XCTUnwrap(lost.capabilities)
        XCTAssertThrowsError(try lost.request("issue.create", ["op": .string(op),
            "incarnation": .string(caps.incarnation)], as: Receipt.self)) {
            guard case let ProcessFailure.unknown(operation: missing) = $0 else { return XCTFail("No operation") }
            XCTAssertEqual(missing, op)
        }
        XCTAssertNil(lost.capabilities)
        let stalled = try f.peer("stalled").connect(workspace: f.workspace)
        XCTAssertThrowsError(try stalled.request("issue.list", [:], as: Value.self, timeout: 100))
        XCTAssertNil(stalled.capabilities)
    }

    func testInFlightCancellation() throws {
        let f = try Fixture()
        for mode in ["cancel", "committed", "write-blocked"] {
            let session = try f.peer(mode).connect(workspace: f.workspace)
            defer { session.close() }
            let marker = f.home.appendingPathComponent(mode + ".ready").path
            let cancelled: @Sendable () -> Bool = { FileManager.default.fileExists(atPath: marker) }
            let op = uuid()
            let caps = try XCTUnwrap(session.capabilities)
            let params: [String: Value] = ["op": .string(op), "incarnation": .string(caps.incarnation),
                "issue": .string(uuid()), "fields": .object(["title": .string("One")])]
            switch mode {
            case "committed":
                let receipt = try session.request("issue.create", params, as: Receipt.self, cancelled: cancelled)
                XCTAssertEqual(receipt.op, op)
            case "cancel":
                XCTAssertThrowsError(try session.request("issue.create", params, as: Receipt.self, cancelled: cancelled)) {
                    XCTAssertEqual(($0 as? Failure)?.code, "cancelled")
                }
            default:
                let large = ["body": Value.string(String(repeating: "x", count: 240_000))]
                XCTAssertThrowsError(try session.request("issue.list", large, as: Value.self, cancelled: cancelled)) {
                    XCTAssertTrue($0 is CancellationError)
                }
                XCTAssertNil(session.capabilities)
            }
            XCTAssertTrue(cancelled())
        }
    }

    func testFeedCommitAndReconnect() throws {
        let f = try Fixture()
        let registry = f.installation
        let record = try registry.create(name: "Feed")
        let session = try registry.connect(workspace: record.workspace)
        let other = try registry.connect(workspace: record.workspace)
        defer { other.close() }
        var feed = try ChangeFeed(session: session)
        let initial = feed.cursor
        let first = try f.create(session, uuid())
        _ = try f.create(session, uuid())
        let third = try f.create(other, uuid())
        XCTAssertThrowsError(try feed.catchUp(using: session, limit: 1) { _ in throw CancellationError() })
        XCTAssertEqual(initial, feed.cursor)
        XCTAssertFalse(try feed.catchUp(using: session, maxPages: 1, limit: 1) { page in
            XCTAssertEqual(page.items[0]["op"], .string(first.op))
        })
        XCTAssertNotEqual(initial, feed.cursor)
        let accepted = feed.cursor
        XCTAssertThrowsError(try feed.catchUp(using: session, cancelled: { true }) { _ in XCTFail() })
        XCTAssertEqual(feed.cursor, accepted)
        session.close()
        let signals = session.invalidations.stream
        let exhausted = expectation(description: "Exactly one coalesced invalidation before close")
        Task {
            var n = 0
            for await _ in signals { n += 1 }
            XCTAssertEqual(n, 1)
            exhausted.fulfill()
        }
        wait(for: [exhausted], timeout: 5)
        let wrong = try registry.connect(workspace: f.workspace)
        XCTAssertThrowsError(try feed.catchUp(using: wrong) { _ in XCTFail() })
        wrong.close()
        var remaining: [Value] = []
        XCTAssertTrue(try feed.catchUp(using: other, limit: 1) { remaining += $0.items })
        XCTAssertEqual(remaining.count, 2)
        XCTAssertEqual(remaining.last?["op"], .string(third.op))
        XCTAssertEqual(feed.cursor, try other.status().changeCursor)
        XCTAssertTrue(try feed.catchUp(using: other) { XCTAssertTrue($0.items.isEmpty) })
        XCTAssertThrowsError(try other.changes(after: feed.cursor + "0")) {
            XCTAssertEqual(($0 as? Failure)?.code, "cursor_reset")
        }
    }

    func testUnknownDeviceWritePreservesGeneratedOperation() throws {
        let f = try Fixture()
        for mode in ["unknown-draft", "unknown-commit"] {
            let session = try f.peer(mode).connect(workspace: f.workspace)
            do {
                _ = try session.commitDraft(issue: uuid(), generation: uuid(), field: .title, trigger: .enter, now: 1)
                XCTFail("Expected unknown device outcome")
            } catch ProcessFailure.unknown(let pending) {
                let operation = try XCTUnwrap(pending)
                XCTAssertTrue(canonicalUUID(operation))
                let observed = try String(contentsOf: f.home.appendingPathComponent(mode + ".op"), encoding: .utf8)
                XCTAssertEqual(operation, observed)
            }
            XCTAssertNil(session.capabilities)
        }
        let local = try f.peer("unknown-v2").connect(workspace: f.workspace)
        let caps = try XCTUnwrap(local.capabilities)
        let input: [String: Value] = ["op": .string(uuid()), "incarnation": .string(caps.incarnation),
            "issue": .string(uuid()), "expected": .string(uuid()), "patch": .object(["title": .string("Test")])]
        XCTAssertThrowsError(try local.request("issue.update", input, as: Receipt.self)) {
            XCTAssertEqual(($0 as? Failure)?.outcome, "unknown")
        }
        XCTAssertNil(local.capabilities)
    }

    func testMismatchedDraftReceiptIsUnknown() throws {
        let f = try Fixture()
        let session = try f.peer("mismatched-commit").connect(workspace: f.workspace)
        let op = uuid()
        XCTAssertThrowsError(try session.commit(issue: uuid(), generation: uuid(), operation: op)) {
            guard case let ProcessFailure.unknown(actual) = $0 else { return XCTFail("Lost uncertain receipt") }
            XCTAssertEqual(actual, op)
        }
        XCTAssertNil(session.capabilities)
    }

    func testDraftRejectionKeepsLocalText() throws {
        let f = try Fixture()
        let session = try f.installation.connect(workspace: f.workspace)
        defer { session.close() }
        let caps = try XCTUnwrap(session.capabilities)
        let issue = uuid()
        let first = try f.create(session, issue)
        let edited = try session.draft(issue: issue, .input(generation: nil, over: DraftSeen("Initial"),
            field: .body, text: "Unsent", composing: false, editedAt: 1))
        let params: [String: Value] = ["issue": .string(issue), "op": .string(uuid()),
            "incarnation": .string(caps.incarnation), "expected": .string(first.revision),
            "patch": .object(["title": .string("Later"), "body": .string("Theirs")])]
        let theirs = try session.request("issue.update", params, as: Receipt.self)
        let refused = try session.commitDraft(issue: issue, generation: XCTUnwrap(edited.generation),
                                              field: .body, trigger: .blur, now: 2)
        let after = try session.draft(issue: issue)
        XCTAssertEqual(after.generation, refused.generation)
        for reply in [refused, after] {
            XCTAssertEqual(reply.draft?.body, "Unsent")
            XCTAssertEqual(reply.draft?.unsaved, [.body])
            XCTAssertEqual(reply.draft?.stale, [.body])
            XCTAssertEqual(reply.draft?.base, theirs.revision)
            XCTAssertNil(reply.draft?.pending)
        }
        // They have seen the other text by now, and keep theirs. The title is none of it.
        let shown = try session.request("issue.get", ["issue": .string(issue)], as: Value.self)
        let kept = try session.draft(issue: issue, .input(generation: after.generation,
            over: DraftSeen("Theirs", observed: shown["observed"]?["body"]?.string),
            field: .body, text: "Unsent", composing: false, editedAt: 3))
        XCTAssertEqual(kept.draft?.stale, [])
        let saved = try session.commitDraft(issue: issue, generation: XCTUnwrap(kept.generation),
                                            field: .body, trigger: .blur, now: 4)
        XCTAssertEqual(saved.draft?.settled, true)
        let row = try session.request("issue.get", ["issue": .string(issue)], as: Value.self)
        XCTAssertEqual(row["title"], .string("Later"))
        XCTAssertEqual(row["body"], .string("Unsent"))
    }

    func testDraftCrashAndConfirmation() throws {
        let f = try Fixture()
        let session = try f.peer("session-only").connect(workspace: f.workspace)
        let caps = try XCTUnwrap(session.capabilities)
        let issue = uuid()
        _ = try f.create(session, issue)
        let key = uuid()
        XCTAssertNil(try session.draft(issue: issue).draft)
        let composing = try session.draft(issue: issue, .input(generation: nil, over: DraftSeen("Initial"),
            field: .title, text: "新", composing: true, editedAt: 1, session: key))
        let interim = try session.commitDraft(issue: issue, generation: XCTUnwrap(composing.generation),
            field: .title, trigger: .close, now: 2)
        XCTAssertEqual(interim.draft?.composing, [.title])
        XCTAssertNil(interim.draft?.pending)
        let edited = try session.draft(issue: issue, .input(generation: interim.generation, over: nil,
            field: .title, text: "新しい", composing: false, editedAt: 3, session: key))
        XCTAssertThrowsError(try session.draft(issue: issue, .discard(generation: XCTUnwrap(interim.generation)))) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
        let op = uuid()
        let submitted = try session.draft(issue: issue, .submit(generation: XCTUnwrap(edited.generation),
            field: .title, trigger: .enter, now: 4, op: op))
        let token = try XCTUnwrap(submitted.generation)
        let pending = try XCTUnwrap(submitted.draft?.pending)
        XCTAssertThrowsError(try session.draft(issue: issue, .discard(generation: token)))
        let existing = try session.commitDraft(issue: issue, generation: token, field: .title, trigger: .blur, now: 6)
        XCTAssertEqual(existing.draft?.pending, pending)
        XCTAssertThrowsError(try session.draft(issue: issue, .acknowledge(generation: token, op: op))) {
            XCTAssertEqual(($0 as? Failure)?.code, "absent")
        }
        XCTAssertThrowsError(try session.receipt(for: op, incarnation: caps.incarnation))
        XCTAssertThrowsError(try session.commit(issue: issue, generation: token, operation: uuid()))
        // Simulate loss of the writer between receipt and checkpoint confirmation.
        let written = try session.request("issue.update", pending, as: Receipt.self)
        session.close()
        let reopened = try f.installation.connect(workspace: f.workspace, expectedIncarnation: caps.incarnation)
        defer { reopened.close() }
        XCTAssertEqual(try reopened.draft(issue: issue).draft?.pending, pending)
        XCTAssertEqual(try reopened.receipt(for: op, incarnation: caps.incarnation).revision, written.revision)
        let later = try reopened.draft(issue: issue, .input(generation: token, over: nil,
            field: .title, text: "Updated", composing: false, editedAt: 7, session: key))
        XCTAssertNotEqual(later.generation, token)
        XCTAssertThrowsError(try reopened.commit(issue: issue, generation: token, operation: op))
        let acknowledged = try reopened.settledDraft(issue: issue)
        XCTAssertEqual(acknowledged.draft?.title, "Updated")
        XCTAssertEqual(acknowledged.draft?.base, written.revision)
        let last = try reopened.commitDraft(issue: issue, generation: XCTUnwrap(acknowledged.generation),
            field: .title, trigger: .pause, now: 2007)
        XCTAssertEqual(last.draft?.settled, true)
        XCTAssertEqual(last.draft?.group?.before, "Initial")
        XCTAssertEqual(last.draft?.group?.after, "Updated")
        XCTAssertEqual(try reopened.request("issue.get", ["issue": .string(issue)], as: Value.self)["title"],
                       .string("Updated"))
        XCTAssertNil(try reopened.draft(issue: issue, .discard(generation: XCTUnwrap(last.generation))).draft)
        let history = try XCTUnwrap(reopened.draft(issue: issue, .history()).history)
        XCTAssertEqual(history.items.count, 2)
        XCTAssertEqual(history.items.first?["group"]?["before"], .string("Initial"))
        XCTAssertEqual(history.items.first?["group"]?["after"], .string("Updated"))
    }
}

extension HostTests {
    func testDifferentReceiptRejectsIntentWithoutLosingLocalText() throws {
        let fixture = try Fixture()
        let owner = try fixture.installation.connect(workspace: fixture.workspace)
        let other = try fixture.installation.connect(workspace: fixture.workspace)
        defer { owner.close(); other.close() }
        let issue = uuid(), op = uuid()
        let first = try fixture.create(owner, issue)
        let edit = try owner.draft(issue: issue, .input(generation: nil, over: DraftSeen("Initial"),
            field: .title, text: "Local", composing: false, editedAt: 1))
        let armed = try owner.draft(issue: issue, .submit(generation: XCTUnwrap(edit.generation),
            field: .title, trigger: .enter, now: 2, op: op))
        var rival = try XCTUnwrap(armed.draft?.pending)
        rival["patch"] = .object(["title": .string("Rival")])
        _ = try other.request("issue.update", rival, as: Receipt.self)
        let head = try other.status().head
        XCTAssertThrowsError(try owner.commit(issue: issue, generation: XCTUnwrap(armed.generation),
                                              operation: op)) {
            XCTAssertEqual(($0 as? Failure)?.code, "op_reused")
        }
        let after = try owner.draft(issue: issue)
        XCTAssertNil(after.draft?.pending)
        XCTAssertEqual(after.draft?.title, "Local")
        // The other title stands there now, so this one waits for a choice.
        XCTAssertEqual(after.draft?.stale, [.title])
        XCTAssertNotEqual(after.draft?.base, first.revision)
        XCTAssertEqual(try owner.status().head, head)
    }

    func testDraftRetryRacesExactCommitWithoutAnotherEffect() throws {
        let fixture = try Fixture()
        let owner = try fixture.installation.connect(workspace: fixture.workspace)
        let issue = uuid()
        _ = try fixture.create(owner, issue)
        let edit = try owner.draft(issue: issue, .input(generation: nil, over: DraftSeen("Initial"),
            field: .title, text: "Recorded once", composing: false, editedAt: 1))
        let op = uuid()
        let submitted = try owner.draft(issue: issue, .submit(generation: XCTUnwrap(edit.generation),
            field: .title, trigger: .enter, now: 2, op: op))
        let token = try XCTUnwrap(submitted.generation)
        let pending = try XCTUnwrap(submitted.draft?.pending)
        owner.close()
        let reopened = try fixture.installation.connect(workspace: fixture.workspace)
        defer { reopened.close() }
        let original = try reopened.status().head
        XCTAssertThrowsError(try reopened.commit(issue: issue, generation: uuid(), operation: op)) {
            XCTAssertEqual(($0 as? Failure)?.code, "stale")
        }
        XCTAssertEqual(try reopened.status().head, original)
        XCTAssertEqual(try reopened.draft(issue: issue).draft?.pending, pending)
        let other = try fixture.installation.connect(workspace: fixture.workspace)
        defer { other.close() }
        let winner = try other.request("issue.update", pending, as: Receipt.self)
        let head = try other.status().head
        let settled = try reopened.commit(issue: issue, generation: token, operation: op)
        XCTAssertTrue(settled.draft?.settled == true)
        XCTAssertEqual(settled.draft?.base, winner.revision)
        XCTAssertNil(settled.draft?.pending)
        XCTAssertEqual(try reopened.status().head, head)
        XCTAssertThrowsError(try reopened.commit(issue: issue, generation: token, operation: op))
    }

    /// Nobody can ask again for a save that was given up, and one that happened stays one.
    func testALostSaveIsSettledForGood() throws {
        let fixture = try Fixture()
        for happened in [true, false] {
            let writer = try fixture.installation.connect(workspace: fixture.workspace)
            let other = try fixture.installation.connect(workspace: fixture.workspace)
            defer { writer.close(); other.close() }
            let issue = uuid(), op = uuid()
            _ = try fixture.create(writer, issue)
            let edit = try writer.draft(issue: issue, .input(generation: nil, over: DraftSeen("Initial"),
                field: .title, text: "Written", composing: false, editedAt: 1))
            let sent = try writer.draft(issue: issue, .submit(generation: XCTUnwrap(edit.generation),
                field: .title, trigger: .enter, now: 2, op: op))
            if happened { _ = try other.request("issue.update", XCTUnwrap(sent.draft?.pending), as: Receipt.self) }
            let settled = try other.settledDraft(issue: issue)
            XCTAssertNil(settled.draft?.pending)
            XCTAssertEqual(settled.draft?.title, "Written")
            XCTAssertEqual(settled.draft?.unsaved, happened ? [] : [.title])
            XCTAssertThrowsError(try writer.commit(issue: issue, generation: XCTUnwrap(sent.generation),
                                                   operation: op)) {
                XCTAssertEqual(($0 as? Failure)?.code, "stale")
            }
            let row = try other.request("issue.get", ["issue": .string(issue)], as: Value.self)
            XCTAssertEqual(row["title"], .string(happened ? "Written" : "Initial"))
        }
    }
}
