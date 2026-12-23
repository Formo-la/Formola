import Foundation
import FormolaProcess

/// Text someone wrote on this Mac about an issue or a comment that was deleted for good
/// before the text got there. Only this Mac has it. It waits in Trash until they use it or
/// throw it away.
public struct KeptIssue: Identifiable, Equatable, Sendable {
    public let issue, key, title: String
    /// What the description said, when the issue's own text was lost.
    public let body: String?
    /// The text of each comment that was lost, by the identity it had.
    public let notes: [Note]
    public struct Note: Equatable, Sendable {
        let comment, text: String
    }
    public var comments: [String] { notes.map(\.text) }
    /// The issue is still here, and only comments on it were lost.
    public let isHere: Bool
    public var id: String { issue }

    /// Everything in it, to paste somewhere else.
    public var text: String {
        ([body.map { "\(title)\n\n\($0)" } ?? title] + comments).filter { !$0.isEmpty }.joined(separator: "\n\n")
    }
}

extension WorkspaceModel {
    /// Reads what waits, and says so when something was just added to it.
    func loadKept(announcing: Bool = false) async {
        guard let rows = try? await engine.run({ try $0.kept() }) else { return }
        let earlier = kept
        kept = await grouped(rows)
        let new = kept.filter { one in !earlier.contains { $0.id == one.id && $0.text == one.text } }
        if announcing, !new.isEmpty { show(Words.lost(new)) }
    }

    private func grouped(_ rows: [KeptText]) async -> [KeptIssue] {
        var found: [KeptIssue] = []
        for row in rows where !found.contains(where: { $0.id == row.issue }) {
            let mine = rows.filter { $0.issue == row.issue }
            let own = mine.last { $0.comment == nil }
            let detail: IssueDetail? = try? await engine.call("issue.get", ["issue": .string(row.issue)])
            found.append(KeptIssue(issue: row.issue, key: row.key, title: (own ?? row).title, body: own?.body,
                                   notes: mine.compactMap { one in one.comment.map { KeptIssue.Note(comment: $0, text: one.body) } },
                                   isHere: detail?.life == "live"))
        }
        return found
    }

    /// Writes it down again under this person's name: comments on the issue they were for, or a
    /// new issue with everything in it. The kept text goes only once all of it is saved. Each
    /// part gets an identity that follows from the one it lost, so another try goes on where the
    /// last one stopped and makes nothing twice.
    public func reuse(_ lost: KeptIssue) async {
        guard canWrite else { return show(Words.readOnly) }
        let apart: UInt64 = 1 << 32
        do {
            var issue = lost.issue
            var there = lost.isHere ? try await find(issue) : nil
            if there == nil {
                issue = following(issue, by: apart)
                there = try await find(issue)
                // They have thrown away what an earlier try made.
                while let made = there, made.life != "live" {
                    issue = following(issue)
                    there = try await find(issue)
                }
            }
            if there == nil {
                let op = newID()
                var fields: [String: Value] = ["title": .string(lost.title)]
                if let body = lost.body, !body.isEmpty { fields["body"] = .string(body) }
                let params = engine.write(["issue": .string(issue), "fields": .object(fields)], op: op)
                switch await send("issue.create", params, op: op, summary: "Write \(lost.key) down again", issue: nil) {
                case .saved: there = try await find(issue)
                case .failed(let error): return show((error as? Failure)?.kind == .invalid ? Words.refusedKept : Words.failure(error))
                case .uncertain: return
                }
            }
            guard var detail = there else { return show(Words.gone) }
            let said: Paged<Comment> = try await pages("comment.list", ["issue": .string(issue)])
            var refused = false
            for note in lost.notes where !isBlank(note.text) {
                let comment = following(note.comment, by: apart)
                guard !said.items.contains(where: { $0.comment == comment }) else { continue }
                switch await add(note.text, as: comment, to: detail) {
                case .failed(let error as Failure) where error.kind == .invalid: refused = true
                // An earlier try got it there, further back than this list reaches.
                case .saved: break
                case .failed(let error as Failure) where error.kind == .conflict: break
                case .failed(let error): return show(Words.failure(error))
                case .uncertain: return
                }
                detail = try await find(issue) ?? detail
            }
            await reload()
            guard !refused else { return show("\(detail.key) has the rest. \(Words.refusedKept)") }
            await discard(lost)
            present(lost.isHere ? "Your comments are on \(detail.key) again." : "\(detail.key) has your text now.", action: .open(issue))
        } catch { show(Words.unread(error)) }
    }

    /// Nil when there is no such issue, or not any more.
    private func find(_ issue: String) async throws -> IssueDetail? {
        do { return try await engine.call("issue.get", ["issue": .string(issue)]) }
        catch let failure as Failure where failure.code == "absent" { return nil }
    }

    private func add(_ text: String, as comment: String, to detail: IssueDetail) async -> WriteOutcome {
        let op = newID()
        let params = engine.write(["issue": .string(detail.issue), "expected": .string(detail.revision),
                                   "comment": .string(comment), "body": .string(text)], op: op)
        return await send("comment.create", params, op: op, summary: "Comment on \(detail.key)", issue: detail.issue)
    }

    /// Throws the kept text of one issue away.
    public func discard(_ lost: KeptIssue) async {
        do {
            let left = try await engine.run { try $0.discardKept(issue: lost.issue) }
            kept = await grouped(left)
        } catch { show(Words.failure(error)) }
    }
}

extension Words {
    static func lost(_ issues: [KeptIssue]) -> String {
        guard issues.count == 1, let one = issues.first else {
            return "What you wrote in \(issues.count) issues was deleted for good. The last of it is in Trash."
        }
        guard one.isHere else { return "\(one.key) was deleted for good. What you wrote there last is in Trash." }
        let what = one.comments.count == 1 ? "Your comment on \(one.key) was" : "Your comments on \(one.key) were"
        return "\(what) deleted for good. What you wrote last is in Trash."
    }
}
