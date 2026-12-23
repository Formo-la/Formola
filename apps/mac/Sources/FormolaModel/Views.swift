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
    /// Matching totals per view for the menu, from `issue.count`. Missing means pending.
    public private(set) var counts: [ViewRef: Int] = [:]
    /// Changes whenever the executed definition does, so stale replies are dropped.
    public private(set) var generation = 0
    /// New views not saved yet: named in place, kept in the tabs until saved or discarded.
    public private(set) var fresh: [ViewRef] = []
    /// Mine and Urgent start in the tabs. Each can be taken out like any pinned view, and
    /// pinned back to its own place after All.
    public static let starters: [ViewRef] = [.builtin(.mine), .builtin(.urgent)]
    /// Starter views taken out of the tabs, saved views pinned after them, and the ones
    /// opened lately. Identities only, on this Mac.
    public private(set) var unpinnedStarters: [ViewRef] = []
    public private(set) var pinned: [ViewRef] = []
    public private(set) var recent: [ViewRef] = []
    public static let pinLimit = 4
    private static let recentLimit = 6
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
            if workspace?.showDone == true { definition.addDone() }
        }
        return definition
    }

    /// What the list is showing now: the unsaved draft, else the saved definition.
    public var current: ViewDefinition? { drafts[selected] ?? saved(selected) }

    /// Edited and saved views use their own presentation and Done controls.
    public var executesQuery: Bool { supported && (selected.scope != .builtin || drafts[selected] != nil) }

    var query: Value? {
        guard supported else { return nil }
        if let draft = drafts[selected] { return .object(draft.query) }
        // The original switch adds only Done. Compose that choice with the
        // engine's preset without reimplementing Mine or Urgent.
        if selected.scope == .builtin, workspace?.showDone == true {
            return saved(selected).map { .object($0.query) }
        }
        return .string(selected.reference)
    }

    var identity: String { "\(selected.reference)#\(generation)" }

    public func name(_ ref: ViewRef) -> String {
        ref.segment?.title ?? drafts[ref]?.name ?? catalog?.definition(ref)?.name ?? ""
    }

    public func isFresh(_ ref: ViewRef) -> Bool { fresh.contains(ref) }

    /// The tabs in order: All, the starters still in, pinned views, new ones, then the
    /// view shown. ⌘1 to ⌘9 follow this order.
    public var tabs: [ViewRef] {
        var refs = [ViewRef.builtin(.all)] + Self.starters.filter(isPinned)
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
        let previous = catalog
        guard fresh != previous else { return }
        let before = current?.query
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
            select(.builtin(.all))
            workspace?.present(Words.viewDeleted(name), action: lost.map { WorkspaceModel.Toast.Action.saveViewCopy($0) })
            await workspace?.reload()
        } else if previous != nil, selected.scope != .builtin, before != current?.query {
            // Personal edits in another window have no change-feed entry.
            generation += 1
            await workspace?.reload()
        }
        refreshCounts()
    }

    func stop() { counting?.cancel() }

    /// Counts for the view menu, after the catalog or the issues change. Bounded by the
    /// catalog limit; a text view follows the count method's own continuation.
    func refreshCounts() {
        counting?.cancel()
        counts = [:]
        guard let catalog, !catalog.isEmpty, let engine else { return }
        let refs = catalog.personal.keys.map { ViewRef(.personal, $0) } + catalog.shared.keys.map { ViewRef(.shared, $0) }
        counting = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            var found: [ViewRef: Int] = [:]
            for ref in refs {
                guard !Task.isCancelled else { return }
                found[ref] = await engine.totals(for: .string(ref.reference), pages: 20)?.total
            }
            guard !Task.isCancelled else { return }
            self?.counts = found
        }
    }

    // MARK: Choosing

    func select(_ ref: ViewRef) {
        guard ref != selected else { return }
        activate(ref)
    }

    private func activate(_ ref: ViewRef) {
        if !fresh.contains(ref) { previous = ref }
        selected = ref
        generation += 1
        if ref.scope != .builtin, !fresh.contains(ref) {
            recent.removeAll { $0 == ref }
            recent.insert(ref, at: 0)
            recent = Array(recent.prefix(Self.recentLimit))
        }
        remember()
    }

    /// What this Mac remembers: the last view shown, the tabs and recent views, by
    /// identity only. No names or filters.
    private struct Memory: Codable {
        var selected: ViewRef
        var pinned: [ViewRef] = []
        var recent: [ViewRef] = []
        /// Missing in what earlier builds wrote, when both starters were always in the tabs.
        var unpinnedStarters: [ViewRef]?
    }

    private func remember() {
        let memory = Memory(selected: fresh.contains(selected) ? previous : selected, pinned: pinned, recent: recent,
                            unpinnedStarters: unpinnedStarters)
        guard let data = try? JSONEncoder().encode(memory) else { return }
        try? data.write(to: file, options: .atomic)
    }

    func restore() {
        guard let data = try? Data(contentsOf: file) else { return }
        let memory = (try? JSONDecoder().decode(Memory.self, from: data))
            ?? (try? JSONDecoder().decode(ViewRef.self, from: data)).map { Memory(selected: $0) }
        guard let memory else { return }
        unpinnedStarters = Self.starters.filter { memory.unpinnedStarters?.contains($0) == true }
        pinned = Array(memory.pinned.filter { $0.scope != .builtin }.prefix(Self.pinLimit))
        recent = Array(memory.recent.prefix(Self.recentLimit))
        guard memory.selected.segment != nil || catalog?.definition(memory.selected) != nil else { return }
        selected = memory.selected
        previous = memory.selected
        generation += 1
    }

    /// Keeps a view in the tabs: a starter back in its own place, or up to four saved views.
    public func pin(_ ref: ViewRef) {
        guard !isPinned(ref) else { return }
        if ref.scope == .builtin {
            unpinnedStarters.removeAll { $0 == ref }
        } else if catalog?.definition(ref) != nil {
            pinned = Array((pinned + [ref]).suffix(Self.pinLimit))
        }
        remember()
    }

    /// Takes a view out of the tabs; the view itself stays in ⌄, the View menu and ⌘K.
    /// The one shown leaves too, for All, unless it has unsaved changes to settle first.
    public func unpin(_ ref: ViewRef) async {
        guard canUnpin(ref) else { return }
        if ref.scope == .builtin { unpinnedStarters.append(ref) } else { pinned.removeAll { $0 == ref } }
        remember()
        if ref == selected, !isEdited(ref) { await workspace?.select(.builtin(.all)) }
    }

    /// All is always in the tabs: the list returns to it when the view shown goes away.
    public func isPinned(_ ref: ViewRef) -> Bool {
        ref.scope == .builtin ? !unpinnedStarters.contains(ref) : pinned.contains(ref)
    }

    public func canUnpin(_ ref: ViewRef) -> Bool { ref != .builtin(.all) && isPinned(ref) }

    /// Mine and Urgent back at the start of the tabs. Pinned views stay where they are.
    public var canResetTabs: Bool { !unpinnedStarters.isEmpty }

    public func resetTabs() {
        unpinnedStarters = []
        remember()
    }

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
            activate(ref)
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
            select(ref)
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
            select(copy)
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
            if selected == ref { select(.builtin(.all)) }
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
            select(ref)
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
            select(ref)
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
            select(ref)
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
        case .failed(let error as Failure) where error.kind == .stale:
            await load()
            return .stale
        case .failed(let error):
            return .failed(Words.failure(error))
        case .uncertain:
            return .uncertain
        }
    }
}
