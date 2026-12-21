import Foundation
import Observation
import FormolaProcess

/// Where a view lives: a built-in preset, yours on this Mac, or shared with the workspace.
public enum ViewScope: String, Codable, Sendable { case builtin, personal, shared }

/// One view by identity. Names need not be unique, so selection always uses this.
public struct ViewRef: Hashable, Codable, Sendable {
    public let scope: ViewScope
    public let id: String

    public init(_ scope: ViewScope, _ id: String) {
        self.scope = scope
        self.id = id
    }

    public static func builtin(_ segment: WorkspaceModel.Segment) -> ViewRef { ViewRef(.builtin, segment.rawValue) }

    /// What `issue.list` and `issue.count` take: a preset key or scope/UUID, verbatim.
    public var reference: String { scope == .builtin ? id : "\(scope.rawValue)/\(id)" }
    public var segment: WorkspaceModel.Segment? { scope == .builtin ? WorkspaceModel.Segment(rawValue: id) : nil }
}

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
    public static let openStatuses: [Value] = ["progress", "review", "todo", "backlog"].map(Value.string)
    static let openClause = Clause(.match(field: "status", values: openStatuses))

    /// Whether Done and Canceled are left out by the open-status condition.
    public var hidesClosed: Bool { clauses.contains { $0.isOpenOnly } }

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
        return negated ? Set(names) == ["done", "canceled"] : Set(names) == open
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

/// `view.list`: the presets, yours and shared, with the revisions a write must name.
public struct ViewCatalog: Equatable, Sendable {
    public let builtin: [String: ViewDefinition]
    public let personal: [String: ViewDefinition]
    public let shared: [String: ViewDefinition]
    public let personalRevision: String
    public let sharedRevision: String
    public let canShare: Bool

    init?(_ value: Value) {
        guard let personalRevision = value["personalRevision"]?.string,
              let sharedRevision = value["sharedRevision"]?.string,
              case .bool(let canShare)? = value["canShare"] else { return nil }
        func map(_ key: String) -> [String: ViewDefinition] {
            guard case .object(let entries)? = value[key] else { return [:] }
            return entries.compactMapValues { ViewDefinition($0) }
        }
        builtin = map("builtin")
        personal = map("personal")
        shared = map("shared")
        self.personalRevision = personalRevision
        self.sharedRevision = sharedRevision
        self.canShare = canShare
    }

    public func definition(_ ref: ViewRef) -> ViewDefinition? {
        switch ref.scope {
        case .builtin: builtin[ref.id]
        case .personal: personal[ref.id]
        case .shared: shared[ref.id]
        }
    }

    /// Names first, then identity, so two views with one name keep a stable place.
    public func sorted(_ scope: ViewScope) -> [(ref: ViewRef, definition: ViewDefinition)] {
        let entries = scope == .personal ? personal : shared
        return entries.map { (ViewRef(scope, $0.key), $0.value) }.sorted {
            let order = $0.definition.name.localizedStandardCompare($1.definition.name)
            return order == .orderedSame ? $0.ref.id < $1.ref.id : order == .orderedAscending
        }
    }

    public var isEmpty: Bool { personal.isEmpty && shared.isEmpty }
}

/// The views of one open workspace: the catalog, which view is shown, and unsaved changes
/// to each. Queries, counts, persistence and permission stay in the engine.
@MainActor @Observable
public final class ViewsModel {
    public private(set) var catalog: ViewCatalog?
    public private(set) var selected: ViewRef = .builtin(.all)
    /// Unsaved changes by view. Session only: the engine keeps no drafts of views.
    public private(set) var drafts: [ViewRef: ViewDefinition] = [:] {
        didSet { for ref in bases.keys where drafts[ref] == nil { bases[ref] = nil } }
    }
    /// Each draft's view as it was when editing began. Saving over a view that changed
    /// since is a conflict for the person to settle, never a silent overwrite.
    private var bases: [ViewRef: ViewDefinition] = [:]
    /// A save refused because the view changed elsewhere: theirs (nil when deleted) and mine.
    public private(set) var conflict: Conflict?
    /// Open counts per view for the menu, from `issue.count`. Missing means pending.
    public private(set) var counts: [ViewRef: Int] = [:]
    /// Changes whenever the executed definition does, so stale replies are dropped.
    public private(set) var generation = 0
    /// New views not saved yet: named in place, kept in the tabs until saved or discarded.
    public private(set) var fresh: [ViewRef] = []
    /// Views kept in the tabs after All, Mine and Urgent, and the ones opened lately.
    /// Identities only, on this Mac.
    public private(set) var pinned: [ViewRef] = []
    public private(set) var recent: [ViewRef] = []
    public static let pinLimit = 4
    private var previous: ViewRef = .builtin(.all)

    public struct Conflict: Equatable, Sendable {
        public let ref: ViewRef
        public let mine: ViewDefinition
        public let theirs: ViewDefinition?
    }

    weak var workspace: WorkspaceModel?
    private let file: URL
    private var counting: Task<Void, Never>?

    init(file: URL) { self.file = file }

    var engine: Engine? { workspace?.engine }

    /// Reads need the negotiated extension; a missing one leaves the list as it was.
    public var supported: Bool { engine?.capabilities.supportsViews == true }
    public var canSave: Bool {
        guard let engine, supported else { return false }
        return engine.canWrite && engine.supports("view.put") && workspace?.canWrite == true
    }
    public var canShare: Bool { canSave && catalog?.canShare == true }

    /// Why Save or Share can't happen here, in the engine's terms.
    public var saveRefusal: String? {
        if !supported { return Words.viewsUnsupported }
        if !canSave { return Words.viewsReadOnly }
        return nil
    }

    public func canWrite(_ ref: ViewRef) -> Bool {
        switch ref.scope {
        case .builtin: false
        case .personal: canSave
        case .shared: canShare
        }
    }

    // MARK: What is shown

    public var draft: ViewDefinition? { drafts[selected] }
    public var isEdited: Bool { drafts[selected] != nil }
    public func isEdited(_ ref: ViewRef) -> Bool { drafts[ref] != nil }

    /// The definition as saved, or for a preset as shown, with Show Done applied.
    public func saved(_ ref: ViewRef) -> ViewDefinition? {
        guard var definition = catalog?.definition(ref) else { return nil }
        if let segment = ref.segment {
            definition.name = segment.title
            if workspace?.showDone == true { definition.showClosed(true) }
        }
        return definition
    }

    /// What the list is showing now: the unsaved draft, else the saved definition.
    public var current: ViewDefinition? { drafts[selected] ?? saved(selected) }

    /// Presets without changes keep the original requests and Show Done.
    public var executesQuery: Bool { supported && (selected.scope != .builtin || drafts[selected] != nil) }

    var query: Value? {
        guard executesQuery else { return nil }
        if let draft = drafts[selected] { return .object(draft.query) }
        return .string(selected.reference)
    }

    var identity: String { "\(selected.reference)#\(generation)" }

    public func name(_ ref: ViewRef) -> String {
        ref.segment?.title ?? drafts[ref]?.name ?? catalog?.definition(ref)?.name ?? ""
    }

    public func isFresh(_ ref: ViewRef) -> Bool { fresh.contains(ref) }

    /// The tabs in order: All, Mine, Urgent, pinned views, new ones, then the view shown.
    /// ⌘1 to ⌘9 follow this order.
    public var tabs: [ViewRef] {
        var refs = WorkspaceModel.Segment.allCases.map(ViewRef.builtin)
        refs += pinned.filter { catalog?.definition($0) != nil }
        refs += fresh.filter { !refs.contains($0) }
        if !refs.contains(selected) { refs.append(selected) }
        return refs
    }

    /// Saved views opened lately, newest first, that still exist.
    public var recentViews: [ViewRef] { recent.filter { catalog?.definition($0) != nil } }

    public var selectedName: String { drafts[selected]?.name ?? name(selected) }

    // MARK: Reading

    /// Reloads the catalog. A view deleted elsewhere returns the list to All; unsaved
    /// changes to it can be kept as a new view of yours.
    public func load() async {
        guard supported, let engine else { return }
        guard let value: Value = try? await engine.call("view.list"), let fresh = ViewCatalog(value) else { return }
        catalog = fresh
        // Unsaved changes to a view deleted elsewhere are offered as a copy, never dropped.
        for ref in drafts.keys where ref.scope != .builtin && fresh.definition(ref) == nil && ref != selected
            && !self.fresh.contains(ref) {
            if let lost = drafts.removeValue(forKey: ref) {
                workspace?.present(Words.viewDeleted(lost.name, current: false), action: .saveViewCopy(lost))
            }
        }
        if selected.scope != .builtin, fresh.definition(selected) == nil, !self.fresh.contains(selected) {
            let lost = drafts.removeValue(forKey: selected)
            let name = lost?.name ?? "This view"
            selected = .builtin(.all)
            generation += 1
            remember()
            workspace?.present(Words.viewDeleted(name), action: lost.map { WorkspaceModel.Toast.Action.saveViewCopy($0) })
            await workspace?.reload()
        }
        refreshCounts()
    }

    /// Counts for the view menu, after the catalog or the issues change. Bounded by the
    /// catalog limit; a text view follows the count method's own continuation.
    func refreshCounts() {
        counting?.cancel()
        guard let catalog, !catalog.isEmpty, let engine else { return counts = [:] }
        let refs = catalog.sorted(.personal).map(\.ref) + catalog.sorted(.shared).map(\.ref)
        counting = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            var found: [ViewRef: Int] = [:]
            for ref in refs {
                guard !Task.isCancelled else { return }
                var params: [String: Value] = ["query": .string(ref.reference)]
                for _ in 0..<20 {
                        guard let page: CountPage = try? await engine.call("issue.count", params) else { break }
                    if let counts = page.counts { found[ref] = counts.total; break }
                    guard let next = page.next else { break }
                    params["cursor"] = .string(next)
                }
            }
            guard !Task.isCancelled else { return }
            self?.counts = found
        }
    }

    // MARK: Choosing

    func select(_ ref: ViewRef) {
        guard ref != selected else { return }
        if !fresh.contains(ref) { previous = ref }
        selected = ref
        generation += 1
        if ref.scope != .builtin, !fresh.contains(ref) {
            recent.removeAll { $0 == ref }
            recent.insert(ref, at: 0)
            recent = Array(recent.prefix(6))
        }
        remember()
    }

    /// What this Mac remembers: the last view shown, pinned tabs and recent views, by
    /// identity only. No names or filters.
    private struct Memory: Codable {
        var selected: ViewRef
        var pinned: [ViewRef]
        var recent: [ViewRef]
    }

    private func remember() {
        let shown = fresh.contains(selected) ? previous : selected
        guard let data = try? JSONEncoder().encode(Memory(selected: shown, pinned: pinned, recent: recent)) else { return }
        try? data.write(to: file, options: .atomic)
    }

    func restore() {
        guard let data = try? Data(contentsOf: file) else { return }
        let memory = (try? JSONDecoder().decode(Memory.self, from: data))
            ?? (try? JSONDecoder().decode(ViewRef.self, from: data)).map { Memory(selected: $0, pinned: [], recent: []) }
        guard let memory else { return }
        pinned = memory.pinned
        recent = memory.recent
        guard memory.selected.scope == .builtin || catalog?.definition(memory.selected) != nil else { return }
        selected = memory.selected
        previous = memory.selected
        generation += 1
    }

    /// Keeps a saved view in the tabs, up to four.
    public func pin(_ ref: ViewRef) {
        guard ref.scope != .builtin, !pinned.contains(ref), catalog?.definition(ref) != nil else { return }
        pinned = Array((pinned + [ref]).suffix(Self.pinLimit))
        remember()
    }

    public func unpin(_ ref: ViewRef) {
        pinned.removeAll { $0 == ref }
        remember()
    }

    public func isPinned(_ ref: ViewRef) -> Bool { pinned.contains(ref) }

    // MARK: New views

    /// A new view, named in place in its own tab. It starts from nothing, every issue, or
    /// from what is shown when an edited list becomes a view. Nothing is written until Save.
    public func startNew(from start: ViewDefinition? = nil) async {
        guard supported else { return }
        var definition = start ?? ViewDefinition(.object(["name": .string(""), "query": .object([:])]))!
        definition.name = ""
        if start != nil { drafts[selected] = nil }
        let ref = ViewRef(.personal, newID())
        fresh.append(ref)
        drafts[ref] = definition
        await workspace?.select(ref)
    }

    /// The name typed into a new view's tab.
    public func setName(_ name: String) {
        guard fresh.contains(selected), var draft = drafts[selected] else { return }
        draft.name = ViewDefinition.limited(name, 80)
        drafts[selected] = draft
    }

    /// Writes a new view: yours on this Mac, or shared with the workspace.
    @discardableResult
    public func saveFresh(scope: ViewScope) async -> Saved {
        guard fresh.contains(selected), var definition = drafts[selected] else { return .failed(Words.viewsUnsupported) }
        let trimmed = definition.name.trimmingCharacters(in: .whitespacesAndNewlines)
        definition.name = trimmed.isEmpty ? Words.untitledView : trimmed
        let draftRef = selected
        let ref = scope == .personal ? draftRef : ViewRef(.shared, newID())
        let result = await put(ref, definition.value, summary: "Save \(definition.name)")
        if case .saved = result {
            fresh.removeAll { $0 == draftRef }
            drafts[draftRef] = nil
            selected = ref
            previous = ref
            recent.removeAll { $0 == ref }
            recent.insert(ref, at: 0)
            generation += 1
            remember()
            workspace?.show(Words.viewSaved(definition.name))
            await workspace?.reload()
        } else {
            report(result, definition.name)
        }
        return result
    }

    /// Drops a new view that was never saved and returns to the view before it.
    public func discardFresh() async {
        guard fresh.contains(selected) else { return }
        let ref = selected
        fresh.removeAll { $0 == ref }
        drafts[ref] = nil
        await workspace?.select(previous == ref ? .builtin(.all) : previous)
    }

    // MARK: Changing what is shown

    /// Every edit becomes an unsaved change to the view shown. Matching the saved
    /// definition again clears it, as an edited document does.
    public func edit(_ change: (inout ViewDefinition) -> Void) async {
        guard supported, var definition = current else { return }
        change(&definition)
        if drafts[selected] == nil, selected.scope != .builtin { bases[selected] = catalog?.definition(selected) }
        drafts[selected] = definition == saved(selected) ? nil : definition
        generation += 1
        await workspace?.reload()
    }

    public func revert() async {
        if fresh.contains(selected) { return await discardFresh() }
        guard drafts[selected] != nil else { return }
        drafts[selected] = nil
        generation += 1
        workspace?.show(Words.viewReverted(name(selected)))
        await workspace?.reload()
    }

    // MARK: Saving

    /// A write's result. Uncertain means the reply was lost: the journal keeps the intent
    /// and the workspace offers Check again, so nothing more is said here.
    public enum Saved: Equatable, Sendable { case saved, stale, failed(String), uncertain }

    /// Says what happened to a write that didn't save.
    private func report(_ result: Saved, _ name: String) {
        switch result {
        case .saved, .uncertain: break
        case .stale: workspace?.show(Words.viewChangedElsewhere(name))
        case .failed(let message): workspace?.show(message)
        }
    }

    private func show(_ ref: ViewRef) {
        selected = ref
        generation += 1
        remember()
    }

    /// Writes the changes over the view shown. A view changed or deleted since editing
    /// began keeps the changes and asks which to keep; nothing retries on its own.
    @discardableResult
    public func save() async -> Saved {
        guard let draft = drafts[selected], selected.scope != .builtin else { return .failed(Words.viewsReadOnly) }
        let ref = selected
        let result = await put(ref, draft.value, summary: "Save \(draft.name)", base: bases[ref])
        switch result {
        case .saved:
            // Edits made while saving stay as a new change, now over what was just saved.
            if drafts[ref] == draft { drafts[ref] = nil } else { bases[ref] = draft }
            generation += 1
            workspace?.show(Words.viewSaved(draft.name))
            await workspace?.reload()
        case .stale:
            conflict = Conflict(ref: ref, mine: draft, theirs: catalog?.definition(ref))
        case .failed, .uncertain:
            report(result, draft.name)
        }
        return result
    }

    /// Saves what is shown as a new view, yours or shared, and shows it.
    @discardableResult
    public func saveNew(name: String, scope: ViewScope) async -> Saved {
        guard var definition = current else { return .failed(Words.viewsUnsupported) }
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return .failed(Words.viewNameNeeded) }
        definition.name = ViewDefinition.limited(trimmed, 80)
        let from = selected
        let sent = drafts[from]
        let ref = ViewRef(scope, newID())
        let result = await put(ref, definition.value, summary: "Save \(definition.name)")
        if case .saved = result {
            if drafts[from] == sent { drafts[from] = nil }
            show(ref)
            workspace?.show(Words.viewSaved(definition.name))
            await workspace?.reload()
        }
        return result
    }

    @discardableResult
    public func rename(_ ref: ViewRef, to name: String) async -> Saved {
        guard var definition = catalog?.definition(ref) else { return .failed(Words.gone) }
        let base = definition
        let trimmed = ViewDefinition.limited(name.trimmingCharacters(in: .whitespacesAndNewlines), 80)
        guard !trimmed.isEmpty else { return .failed(Words.viewNameNeeded) }
        let before = definition.name
        guard trimmed != before else { return .saved }
        definition.name = trimmed
        let result = await put(ref, definition.value, summary: "Rename \(before)", base: base)
        if case .saved = result {
            if var draft = drafts[ref] {
                draft.name = trimmed
                drafts[ref] = draft
                bases[ref] = definition
            }
            workspace?.show(Words.viewRenamed(before, trimmed))
        } else {
            report(result, before)
        }
        return result
    }

    /// A new view of yours, or shared, from another one. Sharing is always a copy with a
    /// fresh identity, never a move (decision 49).
    @discardableResult
    public func copy(_ ref: ViewRef, to scope: ViewScope) async -> Saved {
        guard var definition = drafts[ref] ?? saved(ref) else { return .failed(Words.gone) }
        if scope == ref.scope { definition.name = Words.copyName(definition.name) }
        let copy = ViewRef(scope, newID())
        let result = await put(copy, definition.value, summary: "Copy \(definition.name)")
        if case .saved = result {
            show(copy)
            workspace?.show(scope == .shared ? Words.viewShared(definition.name, workspace?.name ?? "")
                            : Words.viewSaved(definition.name))
            await workspace?.reload()
        } else {
            report(result, definition.name)
        }
        return result
    }

    /// Deletes a view as it was shown; no issue changes. Undo writes it back.
    @discardableResult
    public func delete(_ ref: ViewRef) async -> Saved {
        guard let definition = catalog?.definition(ref) else { return .failed(Words.gone) }
        let result = await put(ref, .null, summary: "Delete \(definition.name)", base: definition)
        if case .saved = result {
            drafts[ref] = nil
            if selected == ref { show(.builtin(.all)) }
            workspace?.present(Words.viewDeletedByYou(definition.name), action: .restoreView(ref, definition))
            await workspace?.reload()
        } else {
            report(result, definition.name)
        }
        return result
    }

    public func restoreDeleted(_ ref: ViewRef, _ definition: ViewDefinition) async {
        let result = await put(ref, definition.value, summary: "Restore \(definition.name)")
        if case .saved = result {
            show(ref)
            workspace?.show(Words.viewRestored(definition.name))
            await workspace?.reload()
        } else {
            report(result, definition.name)
        }
    }

    /// Keeps a draft whose view was deleted elsewhere as a new view of yours.
    public func keepCopy(_ definition: ViewDefinition) async {
        let ref = ViewRef(.personal, newID())
        let result = await put(ref, definition.value, summary: "Save \(definition.name)")
        if case .saved = result {
            show(ref)
            workspace?.show(Words.viewSaved(definition.name))
            await workspace?.reload()
        } else {
            report(result, definition.name)
            // Still not saved: offer it again rather than lose it.
            if case .failed = result { workspace?.present(Words.viewNotKept(definition.name), action: .saveViewCopy(definition)) }
        }
    }

    /// After a stale save: take theirs, or keep mine as a new view of yours. Mine stays
    /// until the copy is confirmed.
    public func resolve(keepMine: Bool) async {
        guard let conflict else { return }
        self.conflict = nil
        guard keepMine else {
            drafts[conflict.ref] = nil
            generation += 1
            await workspace?.reload()
            return
        }
        let ref = ViewRef(.personal, newID())
        var mine = conflict.mine
        mine.name = Words.copyName(mine.name)
        let result = await put(ref, mine.value, summary: "Save \(mine.name)")
        if case .saved = result {
            drafts[conflict.ref] = nil
            show(ref)
            workspace?.show(Words.viewSaved(mine.name))
            await workspace?.reload()
        } else {
            report(result, mine.name)
        }
    }

    public func dismissConflict() { conflict = nil }

    /// One `view.put` through the journal: the exact intent is recorded before sending and
    /// confirmed only by its receipt. The scope revision covers every view in the scope, so
    /// it is read fresh; with a `base`, the view itself must still be the one the person
    /// saw, or the write doesn't happen and the person decides.
    private func put(_ ref: ViewRef, _ definition: Value, summary: String, base: ViewDefinition? = nil) async -> Saved {
        guard ref.scope != .builtin, let workspace, let engine else { return .failed(Words.viewsReadOnly) }
        guard canWrite(ref) else {
            return .failed(ref.scope == .shared && canSave ? Words.viewsShareRefused(workspace.name) : Words.viewsReadOnly)
        }
        await load()
        guard let catalog = self.catalog else { return .failed(Words.viewsUnsupported) }
        if let base, catalog.definition(ref) != base { return .stale }
        let expected = ref.scope == .personal ? catalog.personalRevision : catalog.sharedRevision
        let op = newID()
        let params = engine.write(["scope": .string(ref.scope.rawValue), "id": .string(ref.id),
                                   "expected": .string(expected), "definition": definition], op: op)
        switch await workspace.send("view.put", params, op: op, summary: summary, issue: nil) {
        case .saved:
            await load()
            return .saved
        case .failed(let message) where message == Words.stale:
            await load()
            return .stale
        case .failed(let message):
            return .failed(message)
        case .uncertain:
            return .uncertain
        }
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

