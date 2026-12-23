import Foundation
import XCTest
@testable import FormolaModel
@testable import FormolaProcess
@testable import SyncFixtures

/// Someone types on an issue, with a helper that can fail. Otherwise the engine is the real one.
@MainActor
class TypingDesk: Journeys {
    /// Gone after the test.
    private(set) var folder: URL!
    private(set) var keeper: Keeper!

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
    func desk() async throws -> (Mac, AppModel, WorkspaceModel, IssueDocument) {
        let (mac, app) = try await mac("Desk", helper: keeper.helper)
        _ = try await create(app)
        let workspace = try XCTUnwrap(app.workspace)
        let document = workspace.open(try await issue(app, "Plan the trip"))
        await document.ready()
        return (mac, app, workspace, document)
    }

    /// The same issue after Formola was quit and opened again.
    func reopened(_ app: AppModel, _ id: String) async throws -> (AppModel, IssueDocument) {
        let next = try await relaunch(app)
        let document = try XCTUnwrap(next.workspace).open(id)
        await document.ready()
        return (next, document)
    }

    func type(_ text: String, _ field: DraftField = .body, in document: IssueDocument, composing: Bool = false) {
        if field == .title { document.title = text } else { document.body = text }
        document.edit(field, composing: composing)
    }

    /// Types and gives it to the engine, without resting long enough for it to be saved.
    func leave(_ text: String, _ field: DraftField = .body, in document: IssueDocument) async {
        type(text, field, in: document)
        document.pausing[field]?.cancel()
        document.storing?.cancel()
        await document.store()
        await document.storing?.value
    }

    /// Writes the first comment on the issue.
    func say(_ text: String, on document: IssueDocument) async throws -> Comment {
        document.reply = text
        await document.send()
        return try XCTUnwrap(document.comments.first)
    }

    /// Puts a comment there, and no window knows of it yet.
    func put(_ text: String, as comment: String, on document: IssueDocument, expecting revision: String? = nil) async throws {
        var expected = revision
        if expected == nil { expected = try await stored(document).revision }
        let params = document.engine.write([
            "issue": .string(document.id), "expected": .string(expected ?? ""),
            "comment": .string(comment), "body": .string(text)], op: newID())
        let _: Receipt = try await document.engine.call("comment.create", params)
    }

    func stored(_ document: IssueDocument) async throws -> IssueDetail {
        try await document.engine.call("issue.get", ["issue": .string(document.id)])
    }

    /// What the engine keeps of the text nobody saved.
    func waiting(_ document: IssueDocument) async throws -> DraftCheckpoint.Text? {
        let id = document.id
        return try await document.engine.run { try $0.draft(issue: id) }.draft
    }

    /// The texts that wait for the discussion.
    func notes(_ document: IssueDocument) async throws -> Set<String> {
        Set(try await waiting(document)?.notes.map(\.text) ?? [])
    }

    /// Something else changes the issue. This window hasn't heard of it yet.
    func change(_ document: IssueDocument, _ patch: [String: Value]) async throws {
        let engine = document.engine
        let _: Receipt = try await engine.call("issue.update", engine.write([
            "issue": .string(document.id), "expected": .string(try await stored(document).revision),
            "patch": .object(patch)], op: newID()))
    }

    /// The same person does something about a comment on another device.
    func change(_ comment: Comment, _ method: String, _ fields: [String: Value] = [:],
                on document: IssueDocument, in app: AppModel) async throws {
        try await edit(app, method, ["issue": .string(document.id), "comment": .string(comment.comment),
            "issueRevision": .string(try await stored(document).revision), "expected": .string(comment.revision)]
            .merging(fields) { new, _ in new })
    }

    /// Waits for something that can be over again a moment later.
    @nonobjc func moment(_ what: String, _ there: () -> Bool, file: StaticString = #filePath, line: UInt = #line) async {
        let end = Date(timeIntervalSinceNow: 20)
        while !there() {
            guard Date() < end else { return XCTFail("It never happened: \(what)", file: file, line: line) }
            await Task.yield()
        }
    }
}

/// Keeps an engine from answering until it may go on, so that things can happen meanwhile.
@MainActor struct Hold {
    private let gate = DispatchSemaphore(value: 0)

    init(_ engine: Engine) async {
        let gate = gate
        await withCheckedContinuation { begun in
            Task {
                try? await engine.run { _ in
                    begun.resume()
                    gate.wait()
                }
            }
        }
    }

    func release() { gate.signal() }
}

extension IssueDocument {
    /// Reads it, and waits for the look that opening an issue takes by itself. A test that
    /// doesn't would meet that one later, at any moment.
    func ready() async {
        await load()
        await turns.take {}
    }
}

/// Keeps a document busy, so that whatever is asked of it waits for its turn.
@MainActor final class Busy {
    private var goOn: CheckedContinuation<Void, Never>?

    init(_ document: IssueDocument) async {
        await withCheckedContinuation { begun in
            Task {
                await document.turns.take {
                    await withCheckedContinuation {
                        self.goOn = $0
                        begun.resume()
                    }
                }
            }
        }
    }

    func release() {
        goOn?.resume()
        goOn = nil
    }
}

/// Writes down what a window shows, every time it changes.
@MainActor final class Witness {
    private let look: () -> String
    private var shown: [String] = []

    init(_ look: @escaping () -> String) {
        self.look = look
        Task { [weak self] in
            while let self {
                note()
                await Task.yield()
            }
        }
    }

    private func note() {
        let now = look()
        if shown.last != now { shown.append(now) }
    }

    /// Everything so far, in order.
    var seen: [String] {
        note()
        return shown
    }
}
