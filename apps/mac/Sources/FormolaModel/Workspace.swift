import Foundation
import Observation
import FormolaProcess

/// The list window's state for one open workspace. Queries, counts, permissions and
/// every change come from the engine; this type keeps the person's view of them.
@MainActor @Observable
public final class WorkspaceModel {
    public enum Segment: String, CaseIterable, Sendable {
        case all, mine, urgent
        public var title: String {
            switch self {
            case .all: "All"
            case .mine: "Mine"
            case .urgent: "Urgent"
            }
        }
    }

    public enum Phase: Equatable { case opening, ready, failed(String) }

    /// What Start work changes on one issue.
    public enum StartWork: Equatable { case moveAndAssign, move, assign, nothing }

    public struct Toast: Identifiable, Equatable {
        public enum Action: Equatable {
            case undo([UndoIntent])
            case restoreComment(issue: String, comment: String, revision: String)
            case open(String)
            case check(String)
            case restoreView(ViewRef, ViewDefinition)
            case saveViewCopy(ViewDefinition)
        }
        public let id = newID()
        public let message: String
        public let action: Action?

        public var actionTitle: String? {
            switch action {
            case .undo, .restoreComment, .restoreView: "Undo"
            case .open: "Open"
            case .check: "Check again"
            case .saveViewCopy: "Save My Copy"
            case nil: nil
            }
        }
    }

    /// A new one takes over when its helper stops.
    public private(set) var engine: Engine
    private let registered: String
    /// Follows a rename, here or from another device.
    public var name: String { settings?.name ?? registered }
    public let prefix: String
    /// Saved views and the one shown. Absent support leaves the three built-in lists.
    public let views: ViewsModel
    /// This workspace's encrypted copy on a server, once someone turns that on.
    package let sync: SyncModel
    public var segment: Segment { views.selected.segment ?? .all }
    public private(set) var showDone = false
    public var selection: Set<String> = []
    public private(set) var rows: [IssueRow] = []
    public private(set) var counts: Counts?
    public private(set) var phase: Phase = .opening
    public private(set) var people: [Person] = []
    /// Pictures the engine offers for a person.
    public private(set) var avatars: [AvatarChoice] = []
    public private(set) var settings: WorkspaceSettings?
    public private(set) var status: WorkspaceStatus?
    public private(set) var toast: Toast?
    public private(set) var pending: [PendingWrite] = []
    /// Pending writes that Check again found without a receipt. Only these may be resent.
    public private(set) var absent: Set<String> = []
    /// One interrupted Undo offer lives with the window. Only the original
    /// operation needs durable recovery in the journal.
    @ObservationIgnored private var interruptedBatch: (op: String, confirmed: [UndoIntent])?
    /// Changes on their way, each with the issues it is about.
    @ObservationIgnored private var changing: [(id: String, issues: Set<String>, work: Task<Int, Never>)] = []
    /// The helper stopped. Further work needs Reopen.
    public private(set) var disconnected = false
    /// A write was confirmed in this session, so "Saved" is backed by evidence.
    public private(set) var savedOnce = false
    public private(set) var trashPartial = false
    public private(set) var working: Set<String> = []
    /// Text of this person that lost its issue. See `KeptIssue`.
    public internal(set) var kept: [KeptIssue] = []
    /// The issues that are tabs, in order.
    public private(set) var documents: [IssueDocument] = []
    /// The issues in windows of their own, and those whose window is just closing.
    private var apart: [String: IssueDocument] = [:]
    private var leaving: Set<String> = []
    /// The message about an issue that couldn't close.
    private var explained: String?
    public private(set) var viewSequence = "0"
    /// No active issues anywhere in the workspace, whatever is filtered. Nil until known.
    public private(set) var isEmpty: Bool?
    public var activeDocument: String? {
        didSet {
            guard activeDocument != oldValue else { return }
            if let oldValue, !retracing {
                trail.removeAll { $0 == oldValue }
                trail.append(oldValue)
                if trail.count > 50 { trail.removeFirst() }
            }
            saveTabs()
            // A tab brought forward shows what changed while it was behind another.
            if oldValue != nil, let shown = documents.first(where: { $0.id == activeDocument }), shown.detail != nil {
                Task { await shown.refresh() }
            }
        }
    }
    /// Issues shown before the active one in this window, most recent last, for Back.
    public private(set) var trail: [String] = []
    private var retracing = false

    private var next: String?
    /// An empty scan window with a continuation is not an empty result.
    public private(set) var searchPaused = false
    private var cursor: String?
    private var suggestions: [ListPage.Suggestion] = []
    var creationSuggestions: [ListPage.Suggestion] { applied?.query == query ? suggestions : [] }
    private var applied: (query: String, sequence: Int)?
    private var listening: Task<Void, Never>?
    private let journal: Journal
    private let tabs: URL

    init(engine: Engine, registration: Registration, profile: URL, worker: SyncWorker? = nil, account: AccountModel? = nil) {
        self.engine = engine
        registered = registration.name
        prefix = registration.prefix
        journal = Journal(directory: profile, workspace: registration.workspace)
        tabs = profile.appendingPathComponent("tabs-\(registration.workspace).json")
        views = ViewsModel(file: profile.appendingPathComponent("view-\(registration.workspace).json"))
        sync = SyncModel(worker: worker, account: account, capabilities: engine.capabilities, profile: profile)
        views.workspace = self
        sync.workspace = self
        watch(engine)
    }

    /// Whatever finds out that the helper stopped, everyone sees it and can go on with a new one.
    private func watch(_ engine: Engine) {
        engine.onStop = { [weak self, weak engine] in
            if let engine { self?.stopped(engine) }
        }
    }

    /// Open issue IDs and the active tab, so they reopen next time. IDs only: no text.
    private struct Tabs: Codable { let open: [String]; let active: String? }

    private func saveTabs() {
        let record = Tabs(open: documents.map(\.id), active: activeDocument)
        guard let data = try? JSONEncoder().encode(record) else { return }
        try? data.write(to: tabs, options: .atomic)
    }

    /// Reopens the previous tabs. One that can't be read right now stays and says why. Returns
    /// the issues that are gone.
    private func restoreTabs() async -> Set<String> {
        guard let data = try? Data(contentsOf: tabs), let record = try? JSONDecoder().decode(Tabs.self, from: data)
        else { return [] }
        var closed: Set<String> = []
        for id in record.open where !documents.contains(where: { $0.id == id }) {
            let document = opened(id) ?? IssueDocument(id: id, workspace: self)
            await document.load()
            // Someone can have opened it from the list meanwhile.
            if document.isGone { closed.insert(id) } else if opened(id) == nil { documents.append(document) }
        }
        activeDocument = record.active.flatMap { id in documents.contains { $0.id == id } ? id : nil } ?? documents.first?.id
        saveTabs()
        return closed
    }

    // MARK: Reading

    public var visibleRows: [IssueRow] { rows }
    public var openCount: Int? { counts?.open }
    public var hasMore: Bool { next != nil }
    public var me: Person? { people.first(where: \.me) }
    public var canWrite: Bool { engine.canWrite && status?.mode != .readOnly }

    public var selectedRows: [IssueRow] { visibleRows.filter { selection.contains($0.issue) } }
    public var single: IssueRow? {
        guard selection.count == 1, let id = selection.first else { return nil }
        return rows.first { $0.issue == id }
    }

    public func person(_ id: String?) -> Person? { id.flatMap { id in people.first { $0.person == id } } }

    /// Labels on the issues shown, and the ones the workspace palette names.
    public var labels: [String] {
        Array(Set(rows.flatMap(\.labels)).union(settings?.palette?.keys ?? [:].keys))
            .sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    /// Starts the projection.
    public func start() async {
        await connect()
        views.restore()
        await reload()
        let closed = await restoreTabs()
        await loadKept()
        let lost = kept.filter { closed.contains($0.id) }
        if !lost.isEmpty { show(Words.lost(lost)) }
        listen()
        // macOS may ask before Formola can read its keys. The issues don't wait for that.
        Task { await sync.load() }
    }

    /// Goes on with a new helper after the last one stopped. Tabs, windows, the selection
    /// and every letter typed since stay where they are.
    func goOn(with next: Engine) async {
        listening?.cancel()
        // Whatever still ran with the old one has failed by then.
        for document in every { await document.turns.take {} }
        engine.close()
        engine = next
        watch(next)
        (disconnected, absent) = (false, [])
        // Whatever couldn't be done without a helper is over. What still needs a look stays.
        if toast?.action == nil { toast = nil }
        await connect()
        await reload()
        for document in every { await document.resume() }
        await closeGone()
        await loadKept()
        listen()
    }

    /// Reads what doesn't depend on a view. The change cursor is taken before the first read
    /// so no concurrent edit is skipped.
    private func connect() async {
        pending = journal.load()
        // Observe before the first snapshot so no outside change is missed.
        await engine.observe()
        struct Pictures: Decodable { let avatars: [AvatarChoice]? }
        let pictures: Pictures? = try? await engine.call("people.list", ["limit": .integer(1)])
        avatars = pictures?.avatars ?? []
        await loadShared()
        await views.load()
    }

    /// The people and settings every device here shares.
    func loadShared() async {
        if let page: Paged<Person> = try? await pages("people.list", [:]) { people = page.items }
        if let fresh: WorkspaceSettings = try? await engine.call("workspace.settings") { settings = fresh }
    }

    /// Closes the session once everything someone chose has reached the engine. Open documents
    /// are released here; their tab list stays on disk.
    func stop() async {
        while let one = changing.first { _ = await one.work.value }
        await sync.stop()
        views.stop()
        listening?.cancel()
        listening = nil
        engine.close()
        (documents, apart) = ([], [:])
        trail = []
    }

    private func listen() {
        let stream = engine.invalidations.stream
        listening = Task { [weak self] in
            for await _ in stream {
                guard let self else { return }
                await self.catchUp()
            }
        }
    }

    /// Focus, resume or a change signal. A notice proves nothing; the feed decides.
    public func signal() { engine.invalidations.signal() }

    func catchUp() async {
        guard !disconnected else { return }
        // A personal view write leaves no change-feed item, so the catalog is read on every
        // catch-up: activation, a receipt or a notice (decision 49).
        let observed = cursor
        await views.load()
        guard let observed else { return await reload() }
        do {
            let changes = try await engine.run { try $0.changes(after: observed, limit: 50, timeout: 2000) }
            guard !changes.items.isEmpty || changes.next != nil else {
                // A concurrent catalog read may already have seen this
                // change without the new list having landed yet.
                if applied?.query != query { await reload() }
                return
            }
            // Another device can rename the workspace or bring someone new.
            await loadShared()
            await reload()
        } catch {
            // The feed starts over with a new copy from the owner.
            await reload()
        }
        await refreshDocuments()
        for document in every { await document.settle() }
        await closeGone()
    }

    /// After any change every open issue re-reads: a status, a new sub-issue or a move can show
    /// in another issue's plan, and local reads are cheap. Text being typed is never replaced.
    /// An open issue can wait for this while it saves, so nothing here waits for one of those.
    private func refreshDocuments() async {
        for document in every where document.detail != nil { await document.refresh() }
    }

    /// An issue that is gone for good closes once the engine has every letter typed there. They
    /// join the other text that waits in Trash. What the engine can't take stays on screen.
    private func closeGone() async {
        var gone: [IssueDocument] = []
        for document in every where document.isGone {
            guard await document.store() else { continue }
            apart[document.id] = nil
            drop(document.id)
            document.isClosed = true
            gone.append(document)
        }
        guard !gone.isEmpty else { return }
        let known = gone.filter { $0.detail != nil }
        show(known.isEmpty ? Words.gone : known.count == 1 ? "\(known[0].key) was deleted for good."
             : "\(known.count) open issues were deleted for good.")
        await loadKept(announcing: true)
    }

    private func parameters() -> [String: Value] {
        // Only helpers without the negotiated extension use flat v2 filters.
        if let query = views.query { return ["query": query, "limit": .integer(100)] }
        var params: [String: Value] = ["groupBy": .string("status"), "sortBy": .string("latestChange"),
                                       "showDone": .bool(showDone), "limit": .integer(100)]
        switch segment {
        case .all: break
        case .mine: params["assignee"] = .string("me")
        case .urgent: params["priority"] = .string("urgent")
        }
        return params
    }

    /// The identity of what is shown. Replies for any other are dropped.
    private var query: String { "\(segment.rawValue)/\(showDone)/\(views.identity)" }

    public func choose(_ segment: Segment) async {
        await select(.builtin(segment))
    }

    /// Shows a built-in list or a saved view. Selection, cursors and counts start over.
    public func select(_ ref: ViewRef) async {
        guard ref != views.selected else { return }
        views.select(ref)
        next = nil
        await reload()
    }

    /// The built-in lists keep their own switch. A saved or edited view shows Done and
    /// Canceled through its formula instead.
    public func setShowDone(_ show: Bool) async {
        if views.executesQuery {
            await views.edit { $0.showClosed(show) }
            return
        }
        guard show != showDone else { return }
        showDone = show
        await reload()
    }

    /// Whether Done and Canceled show in the list now.
    public var showsClosed: Bool {
        views.executesQuery ? views.current?.hidesClosed == false : showDone
    }

    /// A text page covers candidates, including nonmatches. Traverse at
    /// most five empty windows per request, then offer explicit continuation.
    private func issuePage(_ params: [String: Value], ticket: String) async throws -> ListPage {
        let first: ListPage = try await engine.call("issue.list", params)
        guard first.items.isEmpty, first.next != nil else { return first }
        var request = params
        var page = first
        for _ in 1..<5 {
            guard let token = page.next, page.items.isEmpty, ticket == query, !Task.isCancelled else { break }
            request["cursor"] = .string(token)
            page = try await engine.call("issue.list", request)
        }
        return ListPage(prefill: first.prefill, items: page.items, counts: page.counts,
                        next: page.next, viewSequence: page.viewSequence)
    }

    /// Applies a snapshot unless the query changed or a newer snapshot already landed.
    /// Refreshes overlap when a write and the change feed both ask for one.
    public func reload() async {
        let ticket = query
        // A different selection or definition starts its own traversal.
        if applied?.query != ticket { next = nil; searchPaused = false }
        do {
            let status: WorkspaceStatus = try await engine.run { try $0.status() }
            let page = try await issuePage(parameters(), ticket: ticket)
            let sequence = Int(page.viewSequence) ?? 0
            guard ticket == query else { return }
            if let applied, applied.query == ticket, applied.sequence > sequence { return }
            // A concurrent notice can reload the same snapshot after a
            // text count completed. Never replace a known total with pending.
            if applied?.query != ticket || applied?.sequence != sequence || page.counts != nil {
                counts = page.counts
            }
            applied = (ticket, sequence)
            self.status = status
            sync.noticed(status)
            cursor = status.changeCursor
            suggestions = page.prefill ?? []
            rows = page.items
            if viewSequence != page.viewSequence { views.refreshCounts() }
            viewSequence = page.viewSequence
            next = page.next
            searchPaused = page.items.isEmpty && page.next != nil
            selection = selection.intersection(rows.map(\.issue))
            if !page.items.isEmpty || searchPaused { isEmpty = false }
            else if views.supported {
                let total = await engine.totals(for: .object([:]), pages: 20, sequence: page.viewSequence)
                guard ticket == query, page.viewSequence == viewSequence else { return }
                isEmpty = total.map { $0.total == 0 }
            } else { isEmpty = segment == .all && !showDone ? true : nil }
            phase = .ready
            if counts == nil, let selection = views.query,
               let result = await engine.totals(for: selection, pages: 50, sequence: page.viewSequence,
                                                current: { ticket == self.query && page.viewSequence == self.viewSequence }),
               ticket == query, page.viewSequence == viewSequence { counts = result }
        } catch {
            guard ticket == query else { return }
            if disconnected, case .check = toast?.action { return }
            if rows.isEmpty { phase = .failed(Words.unread(error)) } else { show(Words.unread(error)) }
        }
    }

    /// Loads the next bounded batch when the list nears its end.
    public func loadMore() async {
        guard let next else { return }
        let ticket = query
        var params = parameters()
        params["cursor"] = .string(next)
        do {
            let page = try await issuePage(params, ticket: ticket)
            guard ticket == query, next == self.next else { return }
            guard page.viewSequence == viewSequence else { return await reload() }
            // The engine binds cursor, order, selection and snapshot.
            rows += page.items
            self.next = page.next
            searchPaused = page.items.isEmpty && page.next != nil
            if let counts = page.counts { self.counts = counts }
        } catch let failure as Failure where failure.code == "cursor_reset" {
            await reload()
        } catch {
            show(Words.failure(error))
        }
    }

    /// Issues whose text matches, open or done, for the command field. A short or empty
    /// page with `next` is not the end, so pages are followed up to a bound.
    public func find(_ text: String) async -> [IssueRow] {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return Array(visibleRows.prefix(8)) }
        var params: [String: Value] = ["text": .string(String(trimmed.prefix(240))), "groupBy": .string("none"),
                                       "sortBy": .string("latestChange"), "showDone": .bool(true), "limit": .integer(20)]
        var found: [IssueRow] = []
        for _ in 0..<20 {
            guard let page: ListPage = try? await engine.call("issue.list", params) else { break }
            found += page.items
            guard found.count < 20, let next = page.next else { break }
            params["cursor"] = .string(next)
        }
        return Array(found.prefix(20))
    }

    /// Follows `next` up to `limit` pages of 100. Never sums or infers an end early.
    func pages<Item: Decodable & Sendable>(_ method: String, _ params: [String: Value], limit: Int = 10) async throws -> Paged<Item> {
        var request = params.merging(["limit": .integer(100)]) { current, _ in current }
        var items: [Item] = []
        var sequence: String?
        for _ in 0..<limit {
            let page: Page<Item> = try await engine.call(method, request)
            items += page.items
            sequence = sequence ?? page.viewSequence
            guard let next = page.next else { return Paged(items: items, partial: false, viewSequence: sequence) }
            request["cursor"] = .string(next)
        }
        return Paged(items: items, partial: true, viewSequence: sequence)
    }

    // MARK: Changing issues

    /// Returns how many of the changes the engine confirmed, so the interface can
    /// acknowledge a confirmed Done and never one that wasn't saved.
    @discardableResult
    public func setStatus(_ status: IssueStatus, for ids: [String]) async -> Int {
        await update(ids, ["status": .string(status.rawValue)]) { "\($0.key) moved to \(Words.status(status.rawValue))" }
    }

    public func setPriority(_ priority: Priority, for ids: [String]) async {
        await update(ids, ["priority": .string(priority.rawValue)]) {
            "Priority of \($0.key) set to \(Words.priority(priority.rawValue))"
        }
    }

    public func assign(_ person: Person?, for ids: [String]) async {
        await update(ids, ["assignee": person.map { .string($0.person) } ?? .null]) { row in
            person.map { "\(row.key) assigned to \($0.name)" } ?? "\(row.key) unassigned"
        }
    }

    public func setDue(_ due: Date?, for ids: [String]) async {
        let value = due.map { Value.string(Words.iso($0)) } ?? .null
        await update(ids, ["due": value]) { row in
            due.map { "\(row.key) due \(Words.shortDate(Words.iso($0)))" } ?? "Due date removed from \(row.key)"
        }
    }

    /// Adds a label the issue doesn't show, or takes off one it does.
    public func toggleLabel(_ label: String, for row: IssueRow) async {
        await setLabel(label, on: !row.labels.contains(label), for: row)
    }

    public func setLabel(_ label: String, on: Bool, for row: IssueRow) async {
        await update([row.issue], { now in
            var labels = now.labels.filter { on || $0 != label }
            if on, !labels.contains(label) { labels.append(label) }
            return ["labels": .array(labels.map(Value.string))]
        }) { on ? "Added \(label) to \($0.key)" : "Removed \(label) from \($0.key)" }
    }

    /// What Start work would change on this issue now: only what isn't already so.
    public func startWorkChange(_ row: IssueRow) -> StartWork {
        let move = row.state != .progress
        let assign = me.map { row.assignee != $0.person } ?? false
        switch (move, assign) {
        case (true, true): return .moveAndAssign
        case (true, false): return .move
        case (false, true): return .assign
        case (false, false): return .nothing
        }
    }

    /// The local part of Start work: In progress and assigned to this person, sending only
    /// the fields that change. Creating a branch needs the GitHub adapter, which this
    /// build doesn't have.
    public func startWork(_ row: IssueRow) async {
        guard let me else { return show("Formola doesn't know who you are in this workspace.") }
        let change = startWorkChange(row)
        var patch: [String: Value] = [:]
        if change == .moveAndAssign || change == .move { patch["status"] = .string(IssueStatus.progress.rawValue) }
        if change == .moveAndAssign || change == .assign { patch["assignee"] = .string(me.person) }
        guard !patch.isEmpty else { return show("\(row.key) is already in progress and assigned to you.") }
        await update([row.issue], patch) { "Started \($0.key). It's in progress and assigned to you." }
    }

    @discardableResult
    func update(_ ids: [String], _ patch: [String: Value], describe: @escaping (IssueRow) -> String) async -> Int {
        await update(ids, { _ in patch }, describe: describe)
    }

    /// Sends one update per issue that isn't so already. Each needs its own revision check.
    /// Picking what is already set changes nothing, so nothing is sent or said. While an earlier
    /// pick for one of these issues is still being saved, this one waits, and the last one counts.
    @discardableResult
    func update(_ ids: [String], _ patch: @escaping (IssueRow) -> [String: Value],
                describe: @escaping (IssueRow) -> String) async -> Int {
        let (id, issues) = (newID(), Set(ids))
        let earlier = changing.filter { !$0.issues.isDisjoint(with: issues) }.map(\.work)
        let work = Task {
            for one in earlier { _ = await one.value }
            defer { changing.removeAll { $0.id == id } }
            return await change(ids, patch, describe)
        }
        changing.append((id, issues, work))
        return await work.value
    }

    private func change(_ ids: [String], _ patch: (IssueRow) -> [String: Value], _ describe: (IssueRow) -> String) async -> Int {
        guard canWrite else { show(Words.readOnly); return 0 }
        var known: [String: IssueRow] = [:]
        for row in every.compactMap(\.detail?.row) + rows { known[row.issue] = row }
        // An issue outside the loaded list, such as a Done sub-issue, is read first so its
        // change carries the current revision instead of being skipped.
        for id in ids where known[id] == nil {
            if let detail: IssueDetail = try? await engine.call("issue.get", ["issue": .string(id)]) { known[id] = detail.row }
        }
        let found = ids.compactMap { known[$0] }
        guard !found.isEmpty else { show(Words.gone); return 0 }
        let targets = found.map { (row: $0, patch: patch($0)) }.filter { $0.row.isChanged(by: $0.patch) }
        guard !targets.isEmpty else { return 0 }
        var saved: [UndoIntent] = []
        var firstFailure: (any Error)?
        var summary = ""
        for (row, patch) in targets {
            let op = newID()
            let params = engine.write(["issue": .string(row.issue), "expected": .string(row.revision),
                                       "patch": .object(patch)], op: op)
            summary = describe(row)
            switch await send("issue.update", params, op: op, summary: summary, issue: row.issue, isPart: true) {
            case .saved(let receipt):
                apply(patch, to: row.issue, revision: receipt.revision)
                saved.append(UndoIntent(issue: row.issue, original: op, op: newID()))
            case .failed(let error):
                firstFailure = firstFailure ?? error
            case .uncertain(let operation, _):
                interruptedBatch = (operation, saved)
                return saved.count
            }
            if disconnected { break }
        }
        if !saved.isEmpty { await refreshDocuments() }
        if saved.isEmpty, let firstFailure {
            show(Words.failure(firstFailure))
        } else {
            let remaining = targets.count - saved.count
            let message = remaining == 0
                ? (saved.count == 1 ? summary : "Saved \(saved.count) changes.")
                : "Saved \(saved.count) of \(targets.count) changes. \(remaining == 1 ? "One needs" : "\(remaining) need") review."
            offer(message, undo: .undo(saved))
        }
        await reload()
        return saved.count
    }

    public func undo(_ intents: [UndoIntent]) async {
        guard !intents.isEmpty else { return }
        do {
            let proposals = try await engine.run { try $0.prepareUndo(intents) }
            var undone = 0
            var problem: String?
            for proposal in proposals {
                switch proposal {
                case let .command(intent, method, params):
                    switch await send(method, params, op: intent.op, summary: "Undo", issue: intent.issue) {
                    case .saved: undone += 1
                    case .failed(let error): problem = problem ?? Words.failure(error)
                    case .uncertain: return
                    }
                case .unavailable:
                    problem = problem ?? "This change can't be undone because the issue changed since."
                }
            }
            show(problem ?? (undone == 1 ? "Undone" : "Undid \(undone) changes"))
        } catch {
            show(Words.failure(error))
        }
        await reload()
    }

    enum WriteOutcome {
        case saved(WriteReceipt)
        case failed(any Error)
        case uncertain(operation: String, cause: any Error)
    }

    /// Journals the exact intent, sends it once and keeps it if the reply is lost. After one
    /// that is part of a larger change, the open issues wait for the rest of it.
    func send(_ method: String, _ params: [String: Value], op: String, summary: String,
              issue: String?, isPart: Bool = false) async -> WriteOutcome {
        let engine = engine
        guard !disconnected else { return .failed(ProcessFailure.unavailable) }
        let write = PendingWrite(op: op, incarnation: engine.incarnation, method: method, params: params,
                                 summary: summary)
        do { try journal.add(write) } catch { return .failed(Journal.WriteError(cause: error)) }
        if let issue { working.insert(issue) }
        defer { if let issue { working.remove(issue) } }
        let outcome = await dispatch(write, to: engine)
        if case .saved = outcome, !isPart { await refreshDocuments() }
        return outcome
    }

    /// Sends a journaled write. The journal entry goes only when the outcome is known.
    private func dispatch(_ write: PendingWrite, to engine: Engine) async -> WriteOutcome {
        do {
            let receipt: WriteReceipt = try await engine.call(write.method, write.params)
            journal.remove(write.op)
            pending = journal.load()
            savedOnce = true
            return .saved(receipt)
        } catch {
            if case ProcessFailure.unknown = error { return lost(write, by: engine, cause: error) }
            if let failure = error as? Failure, failure.outcome != "unchanged" {
                return lost(write, by: engine, cause: failure)
            }
            // The engine refused, or the helper never sent it.
            journal.remove(write.op)
            pending = journal.load()
            if case ProcessFailure.unavailable = error { stopped(engine) }
            return .failed(error)
        }
    }

    private func lost(_ write: PendingWrite, by engine: Engine, cause: any Error) -> WriteOutcome {
        pending = journal.load()
        stopped(engine)
        toast = Toast(message: Words.lostReply, action: .check(write.op))
        return .uncertain(operation: write.op, cause: cause)
    }

    /// A helper's session ends with it, and after a lost reply. Reopen goes on with a new one.
    func stopped(_ engine: Engine) { if engine === self.engine { disconnected = true } }

    /// Keep the earlier rows undoable after Check again. Only a receipt
    /// permits adding the interrupted row to the same conditional undo.
    private func reportCheck(_ message: String, write: PendingWrite, confirmed: Bool) {
        guard let batch = interruptedBatch, batch.op == write.op else { return show(message) }
        var intents = batch.confirmed
        if confirmed, let issue = write.params["issue"]?.string {
            intents.append(UndoIntent(issue: issue, original: write.op, op: newID()))
            interruptedBatch = nil
        }
        present(message, action: intents.isEmpty ? nil : .undo(intents))
    }

    /// Looks up the original operation. Absent means not saved yet; never resend blindly.
    public func check(_ op: String) async {
        guard let write = pending.first(where: { $0.op == op }) else { return }
        do {
            let _: WriteReceipt = try await engine.call("operation.get", [
                "op": .string(op), "incarnation": .string(write.incarnation)])
            journal.remove(op)
            absent.remove(op)
            reportCheck("The change was saved: \(write.summary).", write: write, confirmed: true)
        } catch let failure as Failure where failure.code == "absent" {
            absent.insert(op)
            reportCheck("The change wasn't saved: \(write.summary). You can send it again.", write: write, confirmed: false)
        } catch {
            show(Words.failure(error))
        }
        pending = journal.load()
        await reload()
    }

    /// Sends the identical recorded intent, only after Check again found no receipt.
    public func retry(_ op: String) async {
        guard absent.contains(op), let write = pending.first(where: { $0.op == op }) else { return }
        absent.remove(op)
        switch await dispatch(write, to: engine) {
        case .saved: reportCheck("Saved: \(write.summary).", write: write, confirmed: true)
        case .failed(let error):
            reportCheck("Not saved: \(write.summary). \(Words.failure(error))", write: write, confirmed: false)
            if interruptedBatch?.op == op { interruptedBatch = nil }
        case .uncertain: return
        }
        await reload()
    }

    public func forget(_ op: String) {
        if interruptedBatch?.op == op { interruptedBatch = nil }
        journal.remove(op)
        absent.remove(op)
        pending = journal.load()
    }

    /// A record that was just read. The list shows it too, and its next change starts from it.
    func noticed(_ detail: IssueDetail) {
        guard let index = rows.firstIndex(where: { $0.issue == detail.issue }),
              rows[index].revision != detail.revision else { return }
        var row = detail.row
        row.parentKey = rows[index].parentKey
        row.plan = rows[index].plan
        rows[index] = row
    }

    private func apply(_ patch: [String: Value], to issue: String, revision: String) {
        guard let index = rows.firstIndex(where: { $0.issue == issue }) else { return }
        var row = rows[index]
        for (field, value) in patch {
            switch field {
            case "status": row.status = value.string ?? row.status
            case "priority": row.priority = value.string ?? row.priority
            case "assignee": row.assignee = value.string
            case "due": row.due = value.string
            case "cycle": row.cycle = if case let .integer(number) = value { Int(number) } else { nil }
            case "labels": if case let .array(items) = value { row.labels = items.compactMap(\.string) }
            case "title": row.title = value.string ?? row.title
            default: break
            }
        }
        row.revision = revision
        rows[index] = row
    }

    public func show(_ message: String) { toast = Toast(message: message, action: nil) }
    func present(_ message: String, action: Toast.Action?) { toast = Toast(message: message, action: action) }
    func offer(_ message: String, undo: Toast.Action) { toast = Toast(message: message, action: undo) }
    public func dismissToast() { toast = nil }

    /// The engine's Markdown for one issue. Nothing touches the clipboard here.
    public func markdown(_ row: IssueRow) async throws -> CopyPreview {
        let sequence = viewSequence
        return try await engine.run { try $0.copyPreview(issue: row.issue, expected: row.revision, viewSequence: sequence) }
    }

    /// A private link for members of this workspace. It names two IDs and grants nothing.
    public func link(_ row: IssueRow) -> String { "https://app.formo.la/open#\(engine.workspace)/\(row.issue)" }

    // MARK: Workspace settings

    /// Name and cycles are workspace records; the engine checks the revision.
    public func updateSettings(_ patch: [String: Value], describe: String, conflict: String? = nil) async {
        guard let settings else { return }
        let op = newID()
        let params = engine.write(["expected": .string(settings.revision), "patch": .object(patch)], op: op)
        switch await send("workspace.update", params, op: op, summary: describe, issue: nil) {
        case .saved: show(describe)
        case .failed(let error as Failure) where error.kind == .conflict: show(conflict ?? Words.failure(error))
        case .failed(let error): show(Words.failure(error))
        case .uncertain: break
        }
        self.settings = try? await engine.call("workspace.settings")
    }

    public func rename(_ name: String) async {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, trimmed != settings?.name else { return }
        await updateSettings(["name": .string(trimmed)], describe: "Workspace renamed to \(trimmed)")
    }

    /// A label's color token from the workspace palette; neutral when it has none.
    public func tone(of label: String) -> String { settings?.palette?[label] ?? "neutral" }

    /// Colors a label for everyone in the workspace. The engine keeps the whole palette as
    /// one setting, so the change is sent with the rest of it; neutral removes the entry.
    /// Only the owner device may change workspace settings.
    public func setTone(_ tone: String, for label: String) async {
        guard let settings else { return }
        guard settings.owner else { return show(Words.labelColorOwnerOnly) }
        var palette = settings.palette ?? [:]
        palette[label] = tone == "neutral" ? nil : tone
        guard palette != (settings.palette ?? [:]) else { return }
        await updateSettings(["palette": .object(palette.mapValues(Value.string))],
                             describe: Words.labelColored(label, tone))
    }

    /// Turns cycles on or off, or changes when the first starts and how long each runs.
    /// Turning on without a start begins today. The engine refuses new dates while any
    /// issue is in a cycle, so their dates never move under them.
    public func setCycles(_ enabled: Bool, anchor: String? = nil, length: Int? = nil) async {
        guard let cycles = settings?.cycles else { return }
        let start = anchor ?? cycles.anchor ?? (enabled ? Words.iso(Date()) : nil)
        let length = length ?? cycles.length
        guard (enabled, start, length) != (cycles.enabled, cycles.anchor, cycles.length) else { return }
        await updateSettings(["cycles": .object(["enabled": .bool(enabled), "length": .integer(Int64(length)),
                                                 "anchor": start.map(Value.string) ?? .null])],
                             describe: !enabled ? "Cycles turned off" : cycles.enabled ? "Cycles changed" : "Cycles turned on",
                             conflict: Words.cycleDatesFixed)
    }

    /// The engine's cycles from the current one on, by this Mac's date. Earlier ones are
    /// over and not offered.
    public var cycleChoices: [CycleWindow] {
        guard settings?.cycles.enabled == true else { return [] }
        let today = Words.iso(Date())
        return (settings?.cycleWindows ?? []).filter { $0.end >= today }
    }

    /// The cycle today falls in, if cycles are on and one has started.
    public var currentCycle: CycleWindow? {
        let today = Words.iso(Date())
        return cycleChoices.first { $0.start <= today && today <= $0.end }
    }

    public func window(_ cycle: Int?) -> CycleWindow? {
        cycle.flatMap { number in settings?.cycleWindows?.first { $0.cycle == number } }
    }

    /// Moves issues into a cycle, or out of any. The engine checks the number.
    public func setCycle(_ cycle: Int?, for ids: [String]) async {
        await update(ids, ["cycle": cycle.map { .integer(Int64($0)) } ?? .null]) { row in
            cycle.map { "\(row.key) moved to cycle \($0)" } ?? "\(row.key) is in no cycle"
        }
    }

    // MARK: Creating and deleting

    public enum Created: Equatable { case visible(String), outside(String), failed(String), uncertain(operation: String) }

    public func create(title: String, with prefill: [Prefill] = []) async -> Created {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return .failed(Words.blankTitle) }
        guard canWrite else { return .failed(Words.readOnly) }
        let issue = newID()
        let op = newID()
        var fields: [String: Value] = ["title": .string(trimmed)]
        for value in prefill { fields[value.field] = value.value }
        let params = engine.write(["issue": .string(issue), "fields": .object(fields)], op: op)
        switch await send("issue.create", params, op: op, summary: "Create “\(trimmed)”", issue: nil) {
        case .saved(let receipt):
            await reload()
            if rows.contains(where: { $0.issue == issue }) {
                selection = [issue]
                return .visible(issue)
            }
            toast = Toast(message: "\(receipt.key ?? "Issue") created. \(Words.createdOutside)", action: .open(issue))
            return .outside(issue)
        case .failed(let error): return .failed(Words.failure(error))
        case .uncertain(let op, _): return .uncertain(operation: op)
        }
    }

    public func previewDelete(_ row: IssueRow) async throws -> DeletePreview {
        try await engine.call("issue.deletePreview", ["action": .string("delete"), "issue": .string(row.issue),
                                                       "limit": .integer(100)])
    }

    public func delete(_ row: IssueRow, preview: DeletePreview) async {
        // Its tab goes too. What is written there comes back with the issue.
        if let open = opened(row.issue), await !open.store() { return explain(open) }
        let op = newID()
        let params = engine.write(["issue": .string(row.issue), "expected": .string(row.revision),
                                   "scopeDigest": .string(preview.scopeDigest),
                                   "viewSequence": .string(preview.viewSequence)], op: op)
        switch await send("issue.delete", params, op: op, summary: "Delete \(row.key)", issue: row.issue) {
        case .saved:
            selection.remove(row.issue)
            drop(row.issue)
            let others = preview.items.filter { $0.kind == "issue" && $0.target != row.issue }.count
            let more = preview.next == nil ? "" : " or more"
            let message = others > 0 ? "Moved \(row.key) and \(others)\(more) sub-issue\(others == 1 && more.isEmpty ? "" : "s") to Trash"
                : "Moved \(row.key) to Trash"
            toast = Toast(message: message, action: .undo([UndoIntent(issue: row.issue, original: op, op: newID())]))
        case .failed(let error): show(Words.failure(error))
        case .uncertain: break
        }
        await reload()
    }

    public func trash() async throws -> [IssueRow] {
        var params: [String: Value] = ["view": .string("trash"), "groupBy": .string("none"),
                                       "sortBy": .string("latestChange"), "limit": .integer(100)]
        var rows: [IssueRow] = []
        for _ in 0..<10 {
            let page: ListPage = try await engine.call("issue.list", params)
            rows += page.items
            guard let next = page.next else { trashPartial = false; return rows }
            params["cursor"] = .string(next)
        }
        trashPartial = true
        return rows
    }

    public func restore(_ row: IssueRow) async -> Bool {
        do {
            let preview: DeletePreview = try await engine.call("issue.deletePreview", [
                "action": .string("restore"), "issue": .string(row.issue), "limit": .integer(100)])
            let op = newID()
            let params = engine.write(["issue": .string(row.issue), "expected": .string(row.revision),
                                       "scopeDigest": .string(preview.scopeDigest),
                                       "viewSequence": .string(preview.viewSequence)], op: op)
            switch await send("issue.restore", params, op: op, summary: "Restore \(row.key)", issue: row.issue) {
            case .saved:
                show("Restored \(row.key)")
                await reload()
                return true
            case .failed(let error): show(Words.failure(error))
            case .uncertain: break
            }
        } catch {
            show(Words.failure(error))
        }
        return false
    }

    // MARK: Documents

    /// Every open issue once, as a tab or in a window of its own.
    var every: [IssueDocument] { documents + apart.values.filter { one in !documents.contains { $0 === one } } }

    /// An issue that is open here. Its tab and its own window share it, so nobody types past
    /// themselves.
    public func opened(_ issue: String) -> IssueDocument? { documents.first { $0.id == issue } ?? apart[issue] }

    private func document(_ issue: String) -> IssueDocument {
        if let existing = opened(issue) { return existing }
        let document = IssueDocument(id: issue, workspace: self)
        Task {
            await document.load()
            if document.isGone { await closeGone() }
        }
        return document
    }

    private func add(_ document: IssueDocument) {
        if !documents.contains(where: { $0 === document }) { documents.append(document) }
        activeDocument = document.id
        saveTabs()
    }

    /// Opens an issue as a tab, or shows the tab it has.
    @discardableResult
    public func open(_ issue: String) -> IssueDocument {
        let document = document(issue)
        add(document)
        return document
    }

    /// Opens an issue for a window of its own, which releases it when it closes.
    @discardableResult
    public func hold(_ issue: String) -> IssueDocument {
        let document = document(issue)
        apart[issue] = document
        leaving.remove(issue)
        return document
    }

    /// The issue in a window of its own. None once that window has nothing more to show.
    public func held(_ issue: String) -> IssueDocument? { apart[issue] }

    /// The issue's own window closed. If something there still needs its writer, the issue
    /// goes on as a tab and says why.
    public func release(_ issue: String) async {
        guard let document = apart[issue] else { return }
        leaving.insert(issue)
        let done = await document.finish()
        // It can be back in a window by now.
        guard leaving.remove(issue) != nil else { return }
        apart[issue] = nil
        guard !documents.contains(where: { $0 === document }) else { return }
        guard !done else { return document.isClosed = true }
        add(document)
        explain(document)
    }

    /// The window with the tabs closed. They come back with it, and with them whatever still
    /// needs its writer.
    public func rest() async {
        for document in documents where apart[document.id] == nil { await document.finish() }
    }

    /// The open issue Back returns to, if any.
    public var backTarget: IssueDocument? {
        trail.reversed().lazy.compactMap { id in
            id == self.activeDocument ? nil : self.documents.first { $0.id == id }
        }.first
    }

    /// Returns to the issue shown before this one, like Back in a browser.
    public func goBack() {
        guard let target = backTarget else { return }
        if let index = trail.lastIndex(of: target.id) { trail.removeSubrange(index...) }
        retracing = true
        activeDocument = target.id
        retracing = false
    }

    /// Saves first. A tab with something that needs its writer stays open and says why.
    public func close(_ issue: String) async {
        guard let document = documents.first(where: { $0.id == issue }) else { return }
        if document.isGone {
            await closeGone()
            if opened(issue) != nil { explain(document) }
            return
        }
        // The issue's own window goes on with whatever is typed there.
        if apart[issue] == nil, await !document.finish() { return explain(document) }
        drop(issue)
    }

    /// Brings an issue forward that can't close yet, and says why.
    func explain(_ document: IssueDocument) {
        if documents.contains(where: { $0 === document }) { activeDocument = document.id }
        show(reason(document))
        explained = toast?.id
    }

    /// Why an issue can't close yet, and what to do about it.
    public func reason(_ document: IssueDocument) -> String {
        if document.isGone {
            return "\(document.key) was deleted for good, and Formola couldn't keep your text. Copy it, then press Escape in the text to drop it."
        }
        if document.isInTrash, !document.hasLooseText {
            return "\(document.key) is in Trash with text you haven't saved. Restore it, or press Escape in the text to drop it."
        }
        if !document.hasUnsavedWork, let words = document.commentTrouble { return "\(document.key) can't close yet. \(words)" }
        let words = "\(document.key) has changes that aren't saved yet."
        return document.saveState == .unsaved ? words : "\(words) \(document.saveState.words)"
    }

    /// Hands the engine every letter typed in this workspace. Returns an open issue with
    /// something that only its window has even then.
    func store() async -> IssueDocument? {
        var loose: IssueDocument?
        for document in every where await !document.store() { loose = loose ?? document }
        return loose
    }

    /// Takes a tab away and shows the one from before it.
    private func drop(_ issue: String) {
        if apart[issue] == nil { opened(issue)?.isClosed = true }
        documents.removeAll { $0.id == issue }
        trail.removeAll { $0 == issue }
        if let explained, toast?.id == explained { toast = nil }
        if activeDocument == issue {
            let previous = backTarget?.id ?? documents.last?.id
            retracing = true
            activeDocument = previous
            retracing = false
        }
        saveTabs()
    }
}
