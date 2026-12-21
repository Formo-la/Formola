import Foundation
import FormolaProcess

/// A definition exactly as the engine stores it. It is kept whole, so a field this build
/// doesn't draw, such as a layout hint from another client, survives an edit (decision 49).
public struct ViewDefinition: Equatable, Sendable {
    public private(set) var fields: [String: Value]

    public init?(_ value: Value?) {
        guard case .object(let fields)? = value, case .object? = fields["query"] else { return nil }
        self.fields = fields
    }

    /// The schema counts Unicode code points, not characters as Swift sees them.
    public static func limited(_ text: String, _ count: Int) -> String {
        String(String.UnicodeScalarView(text.unicodeScalars.prefix(count)))
    }

    public var value: Value { .object(fields) }

    public var name: String {
        get { fields["name"]?.string ?? "" }
        set { fields["name"] = .string(newValue) }
    }

    public var query: [String: Value] {
        get { if case .object(let query)? = fields["query"] { query } else { [:] } }
        set { fields["query"] = .object(newValue) }
    }

    public enum Grouping: String, CaseIterable, Sendable { case status, priority, none }

    /// Status unless the definition says otherwise. Assignee, label, cycle and due are not
    /// groups in the engine (decision 49), so they are never offered.
    public var grouping: Grouping {
        get { query["groupBy"]?.string.flatMap(Grouping.init) ?? .status }
        set {
            guard newValue != grouping else { return }
            query["groupBy"] = .string(newValue.rawValue)
            // Hidden buckets belong to one grouping; the engine refuses the others' names.
            let keep = newValue == .priority ? Set(Priority.allCases.map(\.rawValue))
                : newValue == .status ? Set(IssueStatus.allCases.map(\.rawValue)) : []
            hidden = hidden.filter(keep.contains)
        }
    }

    /// Buckets left out before counting and paging.
    public var hidden: [String] {
        get { strings(query["hide"]) }
        set { query["hide"] = newValue.isEmpty ? nil : .array(newValue.map(Value.string)) }
    }

    public static let defaultOrder = ["-latestChange"]

    /// Up to three terms after the group; the engine adds the UUID tie-breaker.
    public var order: [String] {
        get { let terms = strings(query["order"]); return terms.isEmpty ? Self.defaultOrder : terms }
        set {
            let terms = Array(newValue.prefix(3))
            query["order"] = terms == Self.defaultOrder && query["order"] == nil ? nil : .array(terms.map(Value.string))
        }
    }

    public var text: String {
        get { query["text"]?.string ?? "" }
        set { query["text"] = newValue.isEmpty ? nil : .string(Self.limited(newValue, 240)) }
    }

    public var filter: Value? {
        get { query["where"] }
        set { query["where"] = newValue }
    }

    /// The filter as the formula line draws it.
    public var clauses: [Clause] {
        get { Clause.parse(filter) }
        set { filter = Clause.node(newValue) }
    }

    public var presentation: [String: Value] {
        get { if case .object(let presentation)? = fields["presentation"] { presentation } else { [:] } }
        set { fields["presentation"] = newValue.isEmpty ? nil : .object(newValue) }
    }

    public var layout: String? {
        get { presentation["layout"]?.string }
        set { presentation["layout"] = newValue.map(Value.string) }
    }

    public var density: String? {
        get { presentation["density"]?.string }
        set { presentation["density"] = newValue.map(Value.string) }
    }

    /// Nil means the standard row. Title always shows.
    public var properties: [String]? {
        get { presentation["properties"].map(strings) }
        set { presentation["properties"] = newValue.map { .array($0.map(Value.string)) } }
    }

    /// The open statuses, as the built-in views filter them.
    public static let openStatuses: [Value] = IssueStatus.listOrder.filter(\.isOpen).map { .string($0.rawValue) }
    static let openClause = Clause(.match(field: "status", values: openStatuses))

    /// Whether Done and Canceled are left out by the open-status condition.
    public var hidesClosed: Bool { clauses.contains { $0.isOpenOnly } }

    mutating func addDone() {
        var list = clauses
        guard let index = list.firstIndex(where: \.isOpenOnly) else { return }
        list[index] = Clause(.match(field: "status", values: Self.openStatuses + [.string(IssueStatus.done.rawValue)]))
        clauses = list
    }

    public mutating func showClosed(_ show: Bool) {
        var list = clauses.filter { !$0.isOpenOnly }
        if !show { list.insert(Self.openClause, at: 0) }
        clauses = list
    }

    /// Adds a condition. A value for a field that already has an "is" condition joins it as
    /// another choice ("status is Todo or In progress") instead of a second condition that
    /// narrows the first; the built-in open filter is replaced by the status chosen.
    public mutating func add(_ clause: Clause) {
        var list = clauses
        // Status and priority have a fixed set of values: a pick always means "show this".
        // It joins the values the field already shows, or replaces the built-in open filter.
        if !clause.negated, case let .match(field, values) = clause.body, Clause.universe[field] != nil,
           let index = list.firstIndex(where: { $0.field == field && $0.shown != nil }) {
            let picked = values.compactMap(\.string)
            let next = list[index].isOpenOnly ? picked : (list[index].shown ?? []) + picked
            if let merged = Clause.showing(field, next) { list[index] = merged } else { list.remove(at: index) }
            clauses = list
            return
        }
        if !clause.negated, case let .match(field, values) = clause.body,
           let index = list.firstIndex(where: { !$0.negated && $0.field == field && $0.isMatch }) {
            if list[index].isOpenOnly {
                list[index] = clause
            } else if case let .match(_, existing) = list[index].body {
                list[index].body = .match(field: field, values: existing + values.filter { !existing.contains($0) })
            }
        } else {
            list.append(clause)
        }
        clauses = list
    }

    /// Only this value for the field: any "is" condition on the field is replaced.
    public mutating func only(_ field: String, _ value: Value) {
        let replaced = { (clause: Clause) in !clause.negated && clause.field == field && clause.isMatch }
        let position = clauses.firstIndex(where: replaced)
        var list = clauses.filter { !replaced($0) }
        list.insert(Clause(.match(field: field, values: [value])), at: min(position ?? list.count, list.count))
        clauses = list
    }

    private func strings(_ value: Value?) -> [String] {
        guard case .array(let items)? = value else { return [] }
        return items.compactMap(\.string)
    }
}

/// One condition in the formula. Anything deeper than one either-or group, as a CLI can
/// write, is kept exactly and shown whole; it can be removed but isn't edited here.
public struct Clause: Equatable, Sendable {
    public enum Body: Equatable, Sendable {
        case match(field: String, values: [Value])
        case from(Int64)
        case upTo(Int64)
        case either([Clause])
        case other(Value)
    }

    public var body: Body
    public var negated: Bool

    public init(_ body: Body, negated: Bool = false) {
        self.body = body
        self.negated = negated
    }

    public static let fields = ["status", "priority", "assignee", "label", "cycle", "parent", "key"]

    var isMatch: Bool { if case .match = body { true } else { false } }

    /// Fields with a fixed set of values, in the engine's order.
    public static let universe: [String: [String]] = [
        "status": IssueStatus.listOrder.map(\.rawValue), "priority": Priority.allCases.map(\.rawValue)]

    /// For status or priority: the values this condition lets through, whichever way it is
    /// written, so an editor can show them as plain choices.
    public var shown: [String]? {
        guard case let .match(field, values) = body, let all = Self.universe[field] else { return nil }
        let names = Set(values.compactMap(\.string))
        return negated ? all.filter { !names.contains($0) } : all.filter(names.contains)
    }

    /// The condition that lets exactly these values through, written as "is". Nil when that
    /// is all of them or none, which needs no condition. The open statuses are written as
    /// the built-in views write them, so they compare equal.
    public static func showing(_ field: String, _ values: [String]) -> Clause? {
        guard let all = universe[field] else { return nil }
        let kept = all.filter(values.contains)
        guard !kept.isEmpty, kept.count < all.count else { return nil }
        return Clause(.match(field: field, values: kept.map(Value.string)))
    }

    public var field: String? {
        switch body {
        case .match(let field, _): field
        case .from, .upTo: "cycle"
        case .either, .other: nil
        }
    }

    /// Leaves out Done and Canceled and nothing else: status is the four open ones, or
    /// status is not Done or Canceled, as the CLI writes it.
    public var isOpenOnly: Bool {
        guard case let .match("status", values) = body else { return false }
        let names = values.compactMap(\.string)
        guard names.count == values.count, Set(names).count == names.count else { return false }
        let open = Set(ViewDefinition.openStatuses.compactMap(\.string))
        return negated ? Set(names) == Set(IssueStatus.allCases.filter { !$0.isOpen }.map(\.rawValue)) : Set(names) == open
    }

    static func parse(_ filter: Value?) -> [Clause] {
        guard let filter else { return [] }
        if case .object(let fields) = filter, fields.count == 1, case .array(let items)? = fields["all"] {
            return items.map { parse($0, nested: false) }
        }
        return [parse(filter, nested: false)]
    }

    static func parse(_ node: Value, nested: Bool) -> Clause {
        guard case .object(let fields) = node, fields.count == 1, let (key, value) = fields.first else { return Clause(.other(node)) }
        switch key {
        case "not":
            var inner = parse(value, nested: nested)
            if case .other = inner.body { return Clause(.other(node)) }
            if inner.negated { return Clause(.other(node)) }
            inner.negated = true
            return inner
        case "any":
            guard !nested, case .array(let items) = value else { return Clause(.other(node)) }
            let children = items.map { parse($0, nested: true) }
            let simple = children.allSatisfy { child in
                switch child.body { case .either, .other: false; default: true }
            }
            return simple ? Clause(.either(children)) : Clause(.other(node))
        case "cycleMin":
            if case .integer(let number) = value { return Clause(.from(number)) }
        case "cycleMax":
            if case .integer(let number) = value { return Clause(.upTo(number)) }
        default:
            if fields.count == 1, Self.fields.contains(key), case .array(let values) = value, !values.isEmpty {
                return Clause(.match(field: key, values: values))
            }
        }
        return Clause(.other(node))
    }

    static func node(_ clauses: [Clause]) -> Value? {
        switch clauses.count {
        case 0: nil
        case 1: clauses[0].node
        default: .object(["all": .array(clauses.map(\.node))])
        }
    }

    public var node: Value {
        let base: Value
        switch body {
        case let .match(field, values): base = .object([field: .array(values)])
        case .from(let number): base = .object(["cycleMin": .integer(number)])
        case .upTo(let number): base = .object(["cycleMax": .integer(number)])
        case .either(let children): base = .object(["any": .array(children.map(\.node))])
        case .other(let value): return negated ? .object(["not": value]) : value
        }
        return negated ? .object(["not": base]) : base
    }
}

// MARK: Words for values and the choices to filter by

extension WorkspaceModel {
    /// A condition value as words. A person or issue that can't be found stays visible as
    /// unknown; the engine still matches by identity.
    public func valueName(_ field: String, _ value: Value) -> String {
        switch (field, value) {
        case ("status", .string(let raw)): return Words.status(raw)
        case ("priority", .string(let raw)): return Words.priority(raw)
        case ("assignee", .string("me")): return "me"
        case ("assignee", .null): return "nobody"
        case ("assignee", .string(let id)): return person(id)?.name ?? "someone not in this workspace"
        case ("parent", .null): return "none"
        case ("parent", .string(let id)): return rows.first { $0.issue == id }?.key ?? "an issue not shown"
        case ("cycle", .null): return "none"
        case ("cycle", .integer(let number)): return "\(number)"
        case (_, .string(let text)): return text
        case (_, .integer(let number)): return "\(number)"
        default: return "a value"
        }
    }

    /// One thing to filter by: a field's value, or what was typed. `group` is the heading
    /// it sits under and `label` the value alone, so the picker reads like the app's menus.
    public struct FilterChoice: Identifiable, Equatable, Sendable {
        public let group: String
        public let label: String
        public let clause: Clause?
        public let text: String?
        /// The field and value, for drawing the same mark the list uses.
        public var field: String? { clause?.field }
        public var value: Value? {
            if case let .match(_, values)? = clause?.body { return values.first }
            return nil
        }
        public var title: String { "\(group): \(label)" }
        public var id: String { title }
    }

    public static let choiceGroups = ["Status", "Priority", "Assignee", "Label", "Cycle", "Parent", "Key", "Text"]

    /// Every field's values that exist here, grouped by field, then what was typed read as
    /// a label, a key, a cycle or text. The engine checks each condition when the list runs.
    public func filterChoices(_ typed: String) -> [FilterChoice] {
        func match(_ group: String, _ field: String, _ value: Value, _ label: String) -> FilterChoice {
            FilterChoice(group: group, label: label, clause: Clause(.match(field: field, values: [value])), text: nil)
        }
        var choices: [FilterChoice] = []
        for status in IssueStatus.listOrder {
            choices.append(match("Status", "status", .string(status.rawValue), Words.status(status.rawValue)))
        }
        for priority in Priority.allCases {
            choices.append(match("Priority", "priority", .string(priority.rawValue), Words.priority(priority.rawValue)))
        }
        choices.append(match("Assignee", "assignee", .string("me"), "Me"))
        for person in people where !person.me && person.active {
            choices.append(match("Assignee", "assignee", .string(person.person), person.name))
        }
        choices.append(match("Assignee", "assignee", .null, "Nobody"))
        for label in labels { choices.append(match("Label", "label", .string(label), label)) }
        for cycle in Set(rows.compactMap(\.cycle)).sorted() {
            choices.append(match("Cycle", "cycle", .integer(Int64(cycle)), "Cycle \(cycle)"))
        }
        choices.append(match("Cycle", "cycle", .null, "No cycle"))
        choices.append(match("Parent", "parent", .null, "Top-level issues only"))
        let needle = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !needle.isEmpty else { return choices }
        var found = choices.filter {
            $0.label.localizedCaseInsensitiveContains(needle) || $0.group.localizedCaseInsensitiveContains(needle)
        }
        for row in rows where row.key.localizedCaseInsensitiveContains(needle) {
            found.append(match("Key", "key", .string(row.key), row.key))
            found.append(match("Parent", "parent", .string(row.issue), "Sub-issues of \(row.key)"))
        }
        if !labels.contains(where: { $0.caseInsensitiveCompare(needle) == .orderedSame }) {
            found.append(match("Label", "label", .string(ViewDefinition.limited(needle, 40)), "“\(ViewDefinition.limited(needle, 40))”"))
        }
        if let number = Int64(needle), number > 0 {
            found.append(match("Cycle", "cycle", .integer(number), "Cycle \(number)"))
            found.append(FilterChoice(group: "Cycle", label: "Cycle \(number) and later", clause: Clause(.from(number)), text: nil))
            found.append(FilterChoice(group: "Cycle", label: "Up to cycle \(number)", clause: Clause(.upTo(number)), text: nil))
        }
        found.append(FilterChoice(group: "Text", label: "Title or description has “\(needle)”", clause: nil,
                                  text: ViewDefinition.limited(needle, 240)))
        var seen = Set<String>()
        let unique = found.filter { seen.insert($0.title).inserted }
        // Grouped in the fixed field order, so headings never repeat.
        return Self.choiceGroups.flatMap { group in unique.filter { $0.group == group } }
    }

    /// A value a new issue takes from the view it is created in, shown before Enter and
    /// removable. The engine still decides whether the issue matches.
    public struct Prefill: Identifiable, Equatable, Sendable {
        public let field: String
        public let value: Value
        public let label: String
        public var id: String { field }
    }

    /// What a new issue needs to land in the view shown: the first value of each "is"
    /// condition on status, priority, assignee, label and cycle. Where the default
    /// already fits, or nothing can be picked (text, keys, "is not"), nothing is set.
    public func prefill() -> [Prefill] {
        guard views.executesQuery, let definition = views.current else { return [] }
        var found: [Prefill] = []
        func add(_ field: String, _ value: Value, _ label: String) {
            if !found.contains(where: { $0.field == field }) { found.append(Prefill(field: field, value: value, label: label)) }
        }
        for clause in definition.clauses {
            guard case let .match(field, values) = clause.body else { continue }
            if let shown = clause.shown, let first = shown.first {
                if field == "status", !shown.contains(IssueStatus.todo.rawValue) {
                    add("status", .string(first), Words.status(first))
                }
                if field == "priority", !shown.contains(Priority.none.rawValue) {
                    add("priority", .string(first), Words.priority(first))
                }
                continue
            }
            guard !clause.negated, let first = values.first(where: { $0 != .null }) else { continue }
            switch (field, first) {
            case ("assignee", .string("me")):
                if let me { add("assignee", .string(me.person), "Me") }
            case ("assignee", .string(let id)):
                if let person = person(id) { add("assignee", .string(id), person.name) }
            case ("label", .string(let label)):
                add("labels", .array([.string(label)]), label)
            case ("cycle", .integer(let number)):
                if settings?.cycles.enabled == true { add("cycle", .integer(number), "Cycle \(number)") }
            default:
                continue
            }
        }
        return found
    }

    /// Whether this workspace holds no active issues at all, so the empty-workspace screen
    /// shows instead of filters. Nil until known.
    public var hasNoIssues: Bool { isEmpty == true }
}

