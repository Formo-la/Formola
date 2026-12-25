import Foundation
import FormolaProcess

/// Decoded replies from the local v2 contract. Unknown enum values stay as raw
/// strings so a newer engine never breaks the list; actions on them stay off.
public enum IssueStatus: String, CaseIterable, Sendable {
    case backlog, todo, progress, review, done, canceled

    /// The list order of open groups, then Done and Canceled.
    public static let listOrder: [IssueStatus] = [.progress, .review, .todo, .backlog, .done, .canceled]
    public var isOpen: Bool { self != .done && self != .canceled }
}

public enum Priority: String, CaseIterable, Sendable {
    case urgent, high, medium, low, none
}

public struct PullRequest: Decodable, Sendable, Equatable {
    public let number: String
    public let state: String
    public let simulated: Bool?
}

public struct IssueRow: Decodable, Sendable, Identifiable, Equatable {
    public let issue: String
    public let key: String
    public var title: String
    public var status: String
    public var priority: String
    public var assignee: String?
    public var due: String?
    public var labels: [String]
    public var revision: String
    public var cycle: Int?
    public let parent: String?
    public let pullRequest: PullRequest?
    public let life: String
    public let conflicts: [Value]
    /// Present on Trash rows only.
    public let recovery: Recovery?

    public var id: String { issue }
    /// Position among siblings in a plan, chosen by the client and checked by the engine.
    public let rank: String?

    public var parentKey: String?
    /// Direct descendants on plan.list rows. Absent on ordinary list results and older helpers.
    public var plan: Progress?
    public var nestedPlan: Progress? { plan.flatMap { $0.total == 0 ? nil : $0 } }

    public var state: IssueStatus? { IssueStatus(rawValue: status) }
    public var level: Priority? { Priority(rawValue: priority) }
    public var needsReview: Bool { !conflicts.isEmpty }

    /// Whether the issue would be any different with these values. A field with two versions
    /// isn't settled yet, even if the one that shows is picked.
    func isChanged(by patch: [String: Value]) -> Bool {
        patch.contains { field, value in conflicts.contains(.string(field)) || self[field] != value }
    }

    /// One field as a change would set it.
    private subscript(field: String) -> Value? {
        switch field {
        case "status": .string(status)
        case "priority": .string(priority)
        case "assignee": assignee.map(Value.string) ?? .null
        case "due": due.map(Value.string) ?? .null
        case "cycle": cycle.map { .integer(Int64($0)) } ?? .null
        case "labels": .array(labels.map(Value.string))
        default: nil
        }
    }
}

/// When a deleted issue was removed and the earliest time it can be purged. The
/// eligibility is a lower bound, never a promise of erasure.
public struct Recovery: Decodable, Sendable, Equatable {
    public let deletedAt: String?
    public let eligibleAfter: String?
    public let retentionPending: Bool
    public let state: String

    public var deleted: Date? { deletedAt.flatMap(TimeInterval.init).map(Date.init(timeIntervalSince1970:)) }
    public var eligible: Date? { eligibleAfter.flatMap(TimeInterval.init).map(Date.init(timeIntervalSince1970:)) }
    public var restorable: Bool { state == "restorable" }
}

public struct Counts: Decodable, Sendable, Equatable {
    public let byStatus: [String: Int]
    /// Present only on a complete priority-grouped result.
    public let byPriority: [String: Int]?
    public let open: Int
    public let total: Int
}

public struct ListPage: Decodable, Sendable {
    struct Suggestion: Decodable, Sendable {
        let field: String
        let value: Value
    }
    let prefill: [Suggestion]?
    public let items: [IssueRow]
    public let counts: Counts?
    public let next: String?
    public let viewSequence: String
}

/// `issue.count`: totals for a selection, or a continuation while they are pending.
public struct CountPage: Decodable, Sendable {
    public let counts: Counts?
    public let next: String?
    public let viewSequence: String
}

public struct Progress: Decodable, Sendable, Equatable {
    public let done: Int
    public let total: Int
}

public struct IssueDetail: Decodable, Sendable, Equatable {
    public let issue: String
    public let key: String
    public let title: String
    public let body: String
    public let status: String
    public let priority: String
    public let assignee: String?
    public let due: String?
    public let labels: [String]
    public let revision: String
    public let sequence: String
    public let parent: String?
    public let plan: Progress?
    public let pullRequest: PullRequest?
    public let life: String
    public let conflicts: [Value]
    /// Every version of each field this reply covers, as one digest to settle it by.
    let observed: [String: String]?
    public let cycle: Int?

    public var state: IssueStatus? { IssueStatus(rawValue: status) }
    public var level: Priority? { Priority(rawValue: priority) }

    public var row: IssueRow {
        IssueRow(issue: issue, key: key, title: title, status: status, priority: priority, assignee: assignee,
                 due: due, labels: labels, revision: revision, cycle: cycle, parent: parent, pullRequest: pullRequest,
                 life: life, conflicts: conflicts, recovery: nil, rank: nil)
    }
}

public struct Person: Decodable, Sendable, Identifiable, Equatable {
    public let person: String
    public let name: String
    public let me: Bool
    /// Whether one of their devices is in this workspace.
    public let active: Bool
    let revision: String
    /// The picture they chose, and its color. Without one, or with one this version
    /// doesn't know, only their initials show.
    public let avatar: String?
    public let color: String?
    public let conflicts: [String]
    let observed: [String: String]?
    public var id: String { person }
    public var unnamed: Bool { Self.isUnnamed(name) }
    /// The engine's name for someone who hasn't given one.
    public static func isUnnamed(_ name: String) -> Bool { name == "Me" }

    /// Up to two letters for the avatar. The full name is always the accessible label.
    public var initials: String {
        let words = name.split(whereSeparator: { $0 == " " || $0 == "-" })
        let letters = words.count > 1 ? words.prefix(2).compactMap(\.first) : Array(name.prefix(2))
        return String(letters).uppercased()
    }
}

/// A picture the engine offers for a person.
public struct AvatarChoice: Decodable, Sendable, Identifiable, Equatable {
    public let avatar: String
    public let color: String
    public var id: String { avatar }
}

public struct Page<Item: Decodable & Sendable>: Decodable, Sendable {
    public let items: [Item]
    public let next: String?
    public let viewSequence: String?
}

/// Items gathered by following `next` up to a bound. `partial` says more remain.
public struct Paged<Item: Sendable>: Sendable {
    public let items: [Item]
    public let partial: Bool
    public let viewSequence: String?
}

public struct Comment: Decodable, Sendable, Identifiable, Equatable {
    public let comment: String
    public let author: String
    /// Absent once a comment is deleted.
    public let body: String?
    public let replyTo: String?
    public let plusOne: [String]
    public let life: String
    public let revision: String
    public let source: String
    public let conflicts: [String]
    let observed: [String: String]?
    public var id: String { comment }

    private enum Keys: String, CodingKey {
        case comment, author, body, replyTo, plusOne, life, revision, source, conflicts, observed
    }

    /// A deleted comment keeps its identity but carries no body, mentions or reactions.
    public init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Keys.self)
        comment = try fields.decode(String.self, forKey: .comment)
        author = try fields.decode(String.self, forKey: .author)
        body = try fields.decodeIfPresent(String.self, forKey: .body)
        replyTo = try fields.decodeIfPresent(String.self, forKey: .replyTo)
        plusOne = try fields.decodeIfPresent([String].self, forKey: .plusOne) ?? []
        life = try fields.decode(String.self, forKey: .life)
        revision = try fields.decode(String.self, forKey: .revision)
        source = try fields.decode(String.self, forKey: .source)
        conflicts = try fields.decodeIfPresent([String].self, forKey: .conflicts) ?? []
        observed = try fields.decodeIfPresent([String: String].self, forKey: .observed)
    }
}

public struct HistoryEvent: Decodable, Sendable, Identifiable, Equatable {
    public let actor: String
    public let changed: [String]
    public let kind: String
    public let op: String
    public let ordinal: String
    public let sequence: String
    public let source: String
    public let target: String
    public var id: String { op + "/" + ordinal }
}

public struct WriteReceipt: Decodable, Sendable, Equatable {
    public let op: String
    public let issue: String?
    public let key: String?
    public let revision: String
    /// Comment writes also return the comment's new revision.
    public let commentRevision: String?
    public let changed: [String]
    public let durability: String
}

public struct DeletePreview: Decodable, Sendable, Equatable {
    public struct Item: Decodable, Sendable, Equatable {
        public let key: String?
        public let kind: String
        public let target: String
    }
    public let action: String
    public let items: [Item]
    public let next: String?
    public let scopeDigest: String
    public let total: Int
    public let viewSequence: String
}

public struct WorkspaceSettings: Decodable, Sendable, Equatable {
    public struct Cycles: Decodable, Sendable, Equatable {
        public let enabled: Bool
        public let length: Int
        public let anchor: String?
    }
    public let name: String
    public let prefix: String
    public let cycles: Cycles
    public let owner: Bool
    public let sample: Bool
    public let revision: String
    /// Label name to color token. A label without one is neutral.
    public let palette: [String: String]?
    /// Numbered cycles near now, from the engine. Absent from older helpers.
    public let cycleWindows: [CycleWindow]?
}

/// One cycle's number and civil dates, as the engine computes them.
public struct CycleWindow: Decodable, Sendable, Equatable, Identifiable {
    public let cycle: Int
    public let start: String
    public let end: String
    public var id: Int { cycle }
}
