import Foundation
import FormolaProcess

/// One field that two devices changed without knowing of each other. The engine keeps
/// every version and shows one for now. Keeping any of them, or writing another, settles
/// it on every device.
public struct Conflict: Identifiable, Equatable, Sendable {
    public struct Version: Identifiable, Equatable, Sendable {
        public let id: Int
        public let value: Value
        /// The value as a person reads it.
        public let words: String
        /// Shown until someone picks. Never the newest or the better one.
        public let shown: Bool
        /// Who wrote it, while this device's history still says.
        public let author: String?
    }
    public let field: String
    public let versions: [Version]
    /// Stands for exactly these versions. One that arrives later needs another look.
    let observed: String
    public var id: String { field }
    /// Every version reads the same, such as two places in one plan.
    public var looksAlike: Bool { Set(versions.map(\.words)).count == 1 }
}

private struct Alternatives: Decodable, Sendable {
    struct Item: Decodable, Sendable {
        let value: Value
        let tags: [String]
        let displayed: Bool
    }
    let items: [Item]
    let next: String?
    let observed: String
}

extension WorkspaceModel {
    /// Every version of one disputed field. `authors` maps an operation to a person.
    func conflict(_ method: String, _ subject: [String: Value], revision: String, field: String,
                  authors: [String: String] = [:]) async -> Conflict? {
        // Long texts come a few at a time so one reply stays within its limit.
        var params = subject.merging(["revision": .string(revision), "field": .string(field),
                                      "limit": .integer(field == "body" ? 3 : 20)]) { current, _ in current }
        var found: [Conflict.Version] = []
        for _ in 0..<40 {
            guard let page: Alternatives = try? await engine.call(method, params) else { return nil }
            for item in page.items {
                found.append(Conflict.Version(id: found.count, value: item.value, words: await words(item.value, field),
                                              shown: item.displayed,
                                              author: item.tags.lazy.compactMap { authors[$0] }.first.flatMap { person($0)?.name }))
            }
            guard let next = page.next else {
                guard found.count > 1 else { return nil }
                return Conflict(field: field, versions: found.filter(\.shown) + found.filter { !$0.shown }, observed: page.observed)
            }
            params["cursor"] = .string(next)
        }
        return nil
    }

    private func words(_ value: Value, _ field: String) async -> String {
        switch field {
        case "status": return Words.status(value.string ?? "")
        case "priority": return Words.priority(value.string ?? "")
        case "assignee": return value.string.map { person($0)?.name ?? "Someone else" } ?? "Unassigned"
        case "due": return value.string.map(Words.shortDate) ?? "No due date"
        case "cycle":
            guard case .integer(let number) = value else { return "No cycle" }
            return window(Int(number)).map(Words.cycle) ?? "Cycle \(number)"
        case "labels":
            guard case .array(let items) = value, !items.isEmpty else { return "No labels" }
            return items.compactMap(\.string).joined(separator: ", ")
        case "placement":
            guard let parent = value["parent"]?.string else { return "Not under another issue" }
            let above: IssueDetail? = try? await engine.call("issue.get", ["issue": .string(parent)])
            return above.map { "Under \($0.key) \($0.title)" } ?? "Under an issue that isn't here"
        case "life": return value.string == "deleted" ? "Move it to Trash" : "Keep it"
        case "avatar": return avatars.first { $0.avatar == value.string }.map { Words.tone($0.color) } ?? "Initials"
        case "content": return value["body"]?.string ?? ""
        case "body": return value.string.flatMap { $0.isEmpty ? nil : $0 } ?? "No description"
        default: return value.string ?? ""
        }
    }
}

extension IssueDocument {
    private static let order = ["title", "body", "status", "priority", "assignee", "due", "labels", "cycle",
                                "placement", "life"]

    /// Reads every version of what is in dispute here, after the history that names who wrote each.
    func loadConflicts(_ comments: [Comment], _ history: [HistoryEvent]) async {
        guard let detail else { return }
        let authors = Dictionary(history.map { ($0.op, $0.actor) }) { first, _ in first }
        let disputed = detail.conflicts.compactMap(\.string)
        var found: [Conflict] = []
        for field in Self.order where disputed.contains(field) {
            if let conflict = await workspace.conflict("issue.alternatives", ["issue": .string(id)], revision: detail.revision,
                                                       field: field, authors: authors) { found.append(conflict) }
        }
        guard self.detail?.revision == detail.revision else { return }
        conflicts = found
        var replies: [String: Conflict] = [:]
        for comment in comments {
            for field in ["content", "life"] where comment.conflicts.contains(field) && replies[comment.comment] == nil {
                replies[comment.comment] = await workspace.conflict(
                    "comment.alternatives", ["comment": .string(comment.comment)], revision: comment.revision,
                    field: field, authors: authors)
            }
        }
        if self.detail?.revision == detail.revision { commentConflicts = replies }
    }

    /// Keeps one version on every device. Text still being typed there gives way to it.
    @discardableResult
    public func settle(_ conflict: Conflict, with value: Value) async -> Bool {
        guard let field = DraftField(rawValue: conflict.field), let text = value.string else { return await decide(conflict, value) }
        return await settle(conflict, in: field, with: text)
    }

    /// Any value can settle it, not only one of the versions. The engine refuses if
    /// another version arrived since these were shown.
    func decide(_ conflict: Conflict, _ value: Value) async -> Bool {
        guard let detail else { return false }
        let op = newID()
        let observed: Value = .object([conflict.field: .string(conflict.observed)])
        var params: [String: Value] = ["issue": .string(id), "expected": .string(detail.revision), "observed": observed]
        let method: String
        switch conflict.field {
        case "life":
            let action = value.string == "deleted" ? "delete" : "restore"
            method = "issue.\(action)"
            guard let preview: DeletePreview = try? await workspace.engine.call("issue.deletePreview", [
                "action": .string(action), "issue": .string(id), "limit": .integer(100)])
            else { workspace.show(Words.needsReview); return false }
            params["scopeDigest"] = .string(preview.scopeDigest)
            params["viewSequence"] = .string(preview.viewSequence)
        case "placement":
            method = "plan.move"
            guard let page: ListPage = try? await workspace.engine.call("issue.list", ["limit": .integer(1)])
            else { workspace.show(Words.needsReview); return false }
            params["parent"] = value["parent"] ?? .null
            params["rank"] = value["rank"] ?? .null
            params["viewSequence"] = .string(page.viewSequence)
        default:
            method = "issue.resolve"
            params["patch"] = .object([conflict.field: value])
        }
        return await settled(method, params, op: op, conflict: conflict, key: detail.key)
    }

    /// The same for a comment. Only its author can choose.
    @discardableResult
    public func settle(_ comment: Comment, _ conflict: Conflict, with value: Value) async -> Bool {
        guard let detail else { return false }
        let op = newID()
        var params: [String: Value] = [
            "issue": .string(id), "issueRevision": .string(detail.revision), "comment": .string(comment.comment),
            "expected": .string(comment.revision), "observed": .object([conflict.field: .string(conflict.observed)])]
        let method: String
        if conflict.field == "life" {
            method = value.string == "deleted" ? "comment.delete" : "comment.restore"
        } else {
            method = "comment.update"
            params["body"] = value["body"] ?? value
            params["mentions"] = value["mentions"]
        }
        return await settled(method, params, op: op, conflict: conflict, key: detail.key)
    }

    private func settled(_ method: String, _ params: [String: Value], op: String, conflict: Conflict, key: String) async -> Bool {
        let summary = "Choose \(Words.disputed(conflict.field)) of \(key)"
        switch await workspace.send(method, workspace.engine.write(params, op: op), op: op, summary: summary, issue: id) {
        case .saved:
            workspace.show("Kept. Every device gets this.")
            await workspace.reload()
            await workspace.sync.recount()
            return true
        case .failed(let error):
            await refresh()
            workspace.show((error as? Failure)?.kind == .stale ? "Another version arrived. Look at them again." : Words.failure(error))
            return false
        case .uncertain: return false
        }
    }
}

extension Words {
    /// "the title", for a sentence about two versions of it.
    public static func disputed(_ field: String) -> String {
        switch field {
        case "body": "the description"
        case "due": "the due date"
        case "placement": "the place"
        case "content": "the text"
        case "avatar": "the picture"
        case "life": "what happens to it"
        default: "the \(field)"
        }
    }

    /// Why a choice is needed, on the issue it is about.
    public static func conflictReason(_ conflict: Conflict) -> String {
        if conflict.field == "life" {
            return "One device moved this to Trash while another changed it. Nothing is lost until you choose."
        }
        if conflict.looksAlike { return "Two devices put this in different places. Choose one." }
        let what = conflict.versions.count == 2
            ? "Two devices changed \(disputed(conflict.field)) apart from each other."
            : "Different devices left \(conflict.versions.count) versions of \(disputed(conflict.field))."
        return "\(what) Pick the one to keep. Everything else merged on its own."
    }
}
