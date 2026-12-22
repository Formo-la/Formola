import Foundation
import FormolaProcess

/// Text someone wrote on this Mac about an issue or a comment that was deleted for good
/// before the text got there. Only this Mac has it. It waits in Trash until they use it or
/// throw it away.
public struct KeptIssue: Identifiable, Equatable, Sendable {
    public let issue, key, title: String
    /// What the description said, when the issue's own text was lost.
    public let body: String?
    public let comments: [String]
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
                                   comments: mine.filter { $0.comment != nil }.map(\.body), isHere: detail?.life == "live"))
        }
        return found
    }

    /// Writes it down again under this person's name: comments on the issue they were for,
    /// or a new issue with everything in it. The kept text goes only once all of it is saved.
    public func reuse(_ lost: KeptIssue) async {
        guard canWrite else { return show(Words.readOnly) }
        var (issue, key) = (lost.issue, lost.key)
        var revision = ""
        if lost.isHere, let detail: IssueDetail = try? await engine.call("issue.get", ["issue": .string(issue)]) {
            revision = detail.revision
        } else {
            issue = newID()
            let op = newID()
            var fields: [String: Value] = ["title": .string(lost.title)]
            if let body = lost.body, !body.isEmpty { fields["body"] = .string(body) }
            let params = engine.write(["issue": .string(issue), "fields": .object(fields)], op: op)
            switch await send("issue.create", params, op: op, summary: "Write \(lost.key) down again", issue: nil) {
            case .saved(let receipt): (revision, key) = (receipt.revision, receipt.key ?? "It")
            case .failed(let message): return show(message)
            case .uncertain: return
            }
        }
        for comment in lost.comments {
            let op = newID()
            let params = engine.write(["issue": .string(issue), "expected": .string(revision), "comment": .string(newID()),
                                       "body": .string(comment)], op: op)
            switch await send("comment.create", params, op: op, summary: "Comment on \(key)", issue: issue) {
            case .saved(let receipt): revision = receipt.revision
            case .failed(let message): return show(message)
            case .uncertain: return
            }
        }
        await discard(lost)
        await reload()
        present(lost.isHere ? "Your comments are on \(key) again." : "\(key) has your text now.", action: .open(issue))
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
