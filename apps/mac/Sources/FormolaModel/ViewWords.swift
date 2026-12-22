import Foundation
import FormolaProcess

/// What views say: the formula read as words, and every confirmation and refusal.
extension Words {
    public static let viewsUnsupported = "This version of the helper can't save views."
    public static let viewsReadOnly = "This workspace is read-only on this Mac. You can change what you see, not save it."
    public static let viewNameNeeded = "Enter a name for the view."
    public static let untitledView = "Untitled view"
    public static let noViewsYet = "Views you save show here. Change a filter or grouping, then choose Save View."
    public static let viewsMeaning = "Only you, on this Mac."

    /// The unsaved row: short enough to stay on one line beside its buttons.
    public static func unsaved(new: Bool, savable: Bool) -> String {
        savable ? new ? "Unsaved" : "Unsaved changes" : "Read-only, can't save changes"
    }

    public static func viewsShareRefused(_ workspace: String) -> String {
        "Only the workspace owner can share views in \(workspace)."
    }

    public static func viewSaved(_ name: String) -> String { "Saved \(name)" }
    public static func viewReverted(_ name: String) -> String { "Back to the saved \(name)" }
    public static func viewRenamed(_ before: String, _ after: String) -> String { "Renamed \(before) to \(after)" }
    public static func viewShared(_ name: String, _ workspace: String) -> String { "Shared \(name) with \(workspace)" }
    public static func viewRestored(_ name: String) -> String { "Restored \(name)" }
    public static func viewDeletedByYou(_ name: String) -> String { "Deleted \(name)" }
    public static func viewDeleted(_ name: String, current: Bool = true) -> String {
        current ? "\(name) was deleted. You're back on All." : "\(name) was deleted. Your unsaved changes to it are kept here."
    }
    public static func viewNotKept(_ name: String) -> String { "\(name) isn't saved yet." }
    public static func viewChangedElsewhere(_ name: String) -> String {
        "\(name) changed somewhere else. Nothing was saved; look again before trying."
    }
    public static func copyName(_ name: String) -> String { ViewDefinition.limited("\(name) copy", 80) }

    /// "5 issues", said once when a view settles.
    public static func issueCount(_ count: Int) -> String { count == 1 ? "1 issue" : "\(count) issues" }

    public static func field(_ field: String) -> String {
        switch field {
        case "status": "status"
        case "priority": "priority"
        case "assignee": "assignee"
        case "label": "label"
        case "cycle": "cycle"
        case "parent": "parent"
        case "key": "key"
        default: field
        }
    }

    /// One token: the field, how it compares and the values, kept apart for styling.
    public struct Condition: Equatable, Sendable {
        public let field: String
        public let comparison: String
        public let values: String

        public init(field: String, comparison: String, values: String) {
            self.field = field
            self.comparison = comparison
            self.values = values
        }

        public var sentence: String { [field, comparison, values].filter { !$0.isEmpty }.joined(separator: " ") }
    }

    /// Values read through `name`, which knows people and issue keys; a value it can't
    /// find stays visible as unknown rather than being guessed or dropped.
    @MainActor public static func condition(_ clause: Clause, name: @MainActor (String, Value) -> String) -> Condition {
        // Status and priority read by whichever list is shorter: "is not Done or Canceled"
        // and "is In progress" both say which issues show.
        if let shown = clause.shown, let field = clause.field, let all = Clause.universe[field] {
            let hidden = all.filter { !shown.contains($0) }
            let word: (String) -> String = { field == "status" ? Words.status($0) : Words.priority($0) }
            if !hidden.isEmpty, hidden.count < shown.count {
                return Condition(field: field, comparison: "is not", values: list(hidden.map(word)))
            }
            return Condition(field: field, comparison: "is", values: list(shown.map(word)))
        }
        let comparison = clause.negated ? "is not" : "is"
        switch clause.body {
        case let .match(field, values):
            let words = values.map { name(field, $0) }
            return Condition(field: Words.field(field), comparison: comparison, values: list(words))
        case .from(let number):
            return Condition(field: "cycle", comparison: clause.negated ? "is not from" : "from", values: "\(number)")
        case .upTo(let number):
            return Condition(field: "cycle", comparison: clause.negated ? "is not up to" : "up to", values: "\(number)")
        case .either(let children):
            let inner = children.map { condition($0, name: name).sentence }.joined(separator: " or ")
            return Condition(field: clause.negated ? "not" : "", comparison: "", values: inner)
        case .other(let node):
            return Condition(field: clause.negated ? "not" : "", comparison: "", values: rule(node, name: name))
        }
    }

    /// A rule deeper than the formula line edits, read whole: "any of (…)".
    @MainActor static func rule(_ node: Value, name: @MainActor (String, Value) -> String) -> String {
        guard case .object(let fields) = node, let (key, value) = fields.first else { return "a rule" }
        switch key {
        case "all", "any":
            guard case .array(let items) = value else { return "a rule" }
            let parts = items.map { part -> String in
                let clause = Clause.parse(part, nested: true)
                if case .other(let inner) = clause.body { return "(" + rule(inner, name: name) + ")" }
                return condition(clause, name: name).sentence
            }
            return parts.joined(separator: key == "all" ? " and " : " or ")
        case "not":
            return "not (" + rule(value, name: name) + ")"
        default:
            let clause = Clause.parse(node, nested: true)
            if case .other = clause.body { return "a rule" }
            return condition(clause, name: name).sentence
        }
    }

    static func list(_ words: [String]) -> String {
        switch words.count {
        case 0: ""
        case 1...3: words.joined(separator: " or ")
        default: words.prefix(2).joined(separator: ", ") + " or \(words.count - 2) more"
        }
    }

    public static func grouping(_ grouping: ViewDefinition.Grouping) -> String {
        switch grouping {
        case .status: "Status"
        case .priority: "Priority"
        case .none: "No grouping"
        }
    }

    public static let orderTerms = ["latestChange", "priority", "status", "key", "cycle"]

    public static func orderTerm(_ term: String) -> String {
        switch term {
        case "latestChange": "Latest change"
        case "priority": "Priority"
        case "status": "Status"
        case "key": "Key"
        case "cycle": "Cycle"
        default: term
        }
    }

    /// "latest change first", "key, last first".
    public static func order(_ terms: [String]) -> String {
        terms.map { term in
            let descending = term.hasPrefix("-")
            let field = descending ? String(term.dropFirst()) : term
            switch (field, descending) {
            case ("latestChange", true): return "latest change first"
            case ("latestChange", false): return "oldest change first"
            default: return orderTerm(field).lowercased() + (descending ? ", reversed" : "")
            }
        }.joined(separator: ", then ")
    }

    public static func property(_ property: String) -> String {
        switch property {
        case "key": "Key"
        case "status": "Status"
        case "priority": "Priority"
        case "assignee": "Assignee"
        case "cycle": "Cycle"
        case "due": "Due"
        case "labels": "Labels"
        case "parent": "Parent"
        default: property
        }
    }

    /// The whole view in one sentence, for the save sheet and VoiceOver.
    @MainActor public static func formula(_ definition: ViewDefinition, name: @MainActor (String, Value) -> String) -> String {
        var parts = definition.clauses.map { condition($0, name: name).sentence }
        if !definition.text.isEmpty { parts.append("text has “\(definition.text)”") }
        if !definition.hidden.isEmpty { parts.append("hiding " + list(definition.hidden.map(bucket))) }
        switch definition.grouping {
        case .status: if definition.query["groupBy"] != nil { parts.append("grouped by status") }
        case .priority: parts.append("grouped by priority")
        case .none: parts.append("not grouped")
        }
        if definition.order != ViewDefinition.defaultOrder { parts.append("by " + order(definition.order)) }
        return parts.isEmpty ? "Every issue" : parts.joined(separator: " · ")
    }

    /// A group bucket by its engine name: a status or a priority.
    public static func bucket(_ raw: String) -> String {
        IssueStatus(rawValue: raw) != nil ? status(raw) : priority(raw)
    }
}
