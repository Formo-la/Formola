import Foundation
import Observation
import FormolaProcess

/// One open issue. Title and description go through the engine's draft checkpoints so
/// typing survives a crash, a stale revision or a lost reply.
@MainActor @Observable
public final class IssueDocument: Identifiable {
    public enum SaveState: Equatable {
        case saved, unsaved, saving
        case stale
        case uncertain
        case failed(String)

        public var words: String {
            switch self {
            case .saved: Words.savedHere
            case .unsaved: Words.unsaved
            case .saving: Words.saving
            case .stale: Words.stale
            case .uncertain: Words.lostReply
            case .failed(let message): message
            }
        }
    }

    /// One line of the Discussion: a comment or an attributable change.
    public enum Entry: Identifiable, Equatable {
        case comment(Comment)
        case event(HistoryEvent)
        public var id: String {
            switch self {
            case .comment(let comment): "c" + comment.comment
            case .event(let event): "e" + event.id
            }
        }
    }

    /// The Discussion as shown: comments, and each run of one person's changes as a
    /// single line, so history doesn't crowd out the conversation.
    public enum Line: Identifiable, Equatable {
        case comment(Comment)
        case changes(actor: String, events: [HistoryEvent])
        public var id: String {
            switch self {
            case .comment(let comment): "c" + comment.comment
            case .changes(_, let events): "e" + (events.first?.id ?? "")
            }
        }
    }

    public nonisolated let id: String
    public private(set) var detail: IssueDetail?
    /// The issues above this one, outermost first, for the path and the way back.
    public private(set) var ancestors: [IssueRow] = []
    /// The issue this one is planned under.
    public var parent: IssueRow? { ancestors.last }
    /// Plans of plan items opened in place, by issue, loaded when first expanded.
    public private(set) var children: [String: [IssueRow]] = [:]
    public private(set) var plan: [IssueRow] = []
    private var planSequence = "0"
    public private(set) var discussion: [Entry] = []
    /// More comments or history exist than were loaded.
    public private(set) var discussionPartial = false
    /// Fields two devices changed apart from each other, with every version of each.
    public internal(set) var conflicts: [Conflict] = []
    /// The same for comments, by comment.
    public internal(set) var commentConflicts: [String: Conflict] = [:]
    public private(set) var saveState: SaveState = .saved
    public private(set) var failure: String?
    public var title = ""
    public var body = ""
    public var reply = ""
    public private(set) var sending = false

    /// Strong, so a load or save still running when the workspace closes finds it. The
    /// workspace lets go of its documents when it stops, which ends the cycle.
    let workspace: WorkspaceModel
    private var generation: String?
    /// The revision the engine's draft goes on from.
    private var base: String?
    /// The revision on screen when someone began to type in a field, until the engine has
    /// the first of it. From then on the engine knows which text this one replaces.
    private var seen: [DraftField: String] = [:]
    private var editing: String?
    private var inputTasks: [DraftField: Task<Void, Never>] = [:]
    private var pauseTasks: [DraftField: Task<Void, Never>] = [:]
    private var dirty: Set<DraftField> = []
    private var lastEdit: [DraftField: UInt64] = [:]
    /// Draft calls run one at a time, each reading the newest generation when it starts.
    private let turns = Turns()
    private var pendingOp: String?
    /// True once Check again confirmed the pending intent has no receipt.
    public private(set) var retryable = false

    init(id: String, workspace: WorkspaceModel) {
        self.id = id
        self.workspace = workspace
    }

    private var engine: Engine { workspace.engine }
    public var key: String { detail?.key ?? "" }

    // MARK: Loading

    /// Reads the record and any surviving draft. A draft from before a crash wins
    /// over the stored text until the person commits or escapes it. Loads run in turn
    /// with draft writes, and never replace a field the person has started typing in.
    public func load() async {
        await turns.take { await self.read() }
    }

    private func read() async {
        do {
            let detail: IssueDetail = try await engine.call("issue.get", ["issue": .string(id)])
            let issue = id
            let checkpoint = try await engine.run { try $0.reconcileDraft(issue: issue) }
            self.detail = detail
            show(checkpoint)
            failure = nil
            await loadRelated()
        } catch {
            failure = Words.failure(error)
        }
    }

    /// Shows the text that waits in the engine, and in every other field what is stored now.
    /// A field someone is typing in stays as it is.
    private func show(_ checkpoint: DraftCheckpoint) {
        adopt(checkpoint)
        for field in DraftField.allCases where inputTasks[field] == nil {
            guard let draft = checkpoint.draft, draft.unsaved.contains(field) else { restore(field); continue }
            dirty.insert(field)
            if field == .title { title = draft.title } else { body = draft.body }
        }
        pendingOp = checkpoint.draft?.pending?["op"]?.string
        saveState = resting
    }

    /// How the text stands while nothing is being saved.
    private var resting: SaveState { pendingOp != nil ? .uncertain : dirty.isEmpty ? .saved : .unsaved }

    /// Re-reads after another change. Never replaces text the person is editing.
    public func refresh() async {
        guard let fresh: IssueDetail = try? await engine.call("issue.get", ["issue": .string(id)]) else { return }
        detail = fresh
        workspace.noticed(fresh)
        if !dirty.contains(.title) { title = fresh.title }
        if !dirty.contains(.body) { body = fresh.body }
        await loadRelated()
    }

    private func loadRelated() async {
        let scope: [String: Value] = ["issue": .string(id)]
        // Walk up a bounded number of levels; a missing or unreadable parent ends the path.
        var ancestors: [IssueRow] = []
        var next = detail?.parent
        while let id = next, ancestors.count < 20, !ancestors.contains(where: { $0.issue == id }) {
            guard let parent: IssueDetail = try? await engine.call("issue.get", ["issue": .string(id)]) else { break }
            ancestors.insert(parent.row, at: 0)
            next = parent.parent
        }
        self.ancestors = ancestors
        let plan: Paged<IssueRow>? = try? await workspace.pages("plan.list", scope)
        let comments: Paged<Comment>? = try? await workspace.pages("comment.list", scope)
        let history: Paged<HistoryEvent>? = try? await workspace.pages("issue.history", scope)
        planSequence = plan?.viewSequence ?? planSequence
        // Older v2 helpers lack row progress. Keep that compatibility read
        // behind one adapter and retire it with support for those helpers.
        self.plan = await withProgress(plan?.items ?? [])
        for issue in children.keys { await loadChildren(of: issue) }
        discussionPartial = comments?.partial == true || history?.partial == true
        discussion = Self.interleave(comments: comments?.items ?? [], history: history?.items ?? [])
        await loadConflicts(comments?.items ?? [], history?.items ?? [])
    }

    /// Orders comments by their first recorded event. Comments older than the loaded
    /// history come first, in the engine's order. The issue revision that every comment
    /// write also records, such as a +1, isn't shown as a change of its own: the comment
    /// already shows it.
    static func interleave(comments: [Comment], history: [HistoryEvent]) -> [Entry] {
        let commentOps = Set(history.filter { $0.kind == "comment" }.map(\.op))
        let events = history
            .filter { !($0.kind != "comment" && $0.changed == ["life"] && commentOps.contains($0.op)) }
            .sorted { (Int($0.sequence) ?? 0, Int($0.ordinal) ?? 0) < (Int($1.sequence) ?? 0, Int($1.ordinal) ?? 0) }
        let live = comments.filter { $0.life == "live" }
        var placed: Set<String> = []
        var entries: [Entry] = []
        for event in events {
            if event.kind == "comment" {
                if !placed.contains(event.target), let comment = live.first(where: { $0.comment == event.target }) {
                    placed.insert(event.target)
                    entries.append(.comment(comment))
                }
            } else if !event.changed.isEmpty {
                entries.append(.event(event))
            }
        }
        let earlier = live.filter { !placed.contains($0.comment) }.map(Entry.comment)
        return earlier + entries
    }

    /// Reads one plan item's own plan so it can open in place, with each of its items'
    /// plan progress so deeper levels can open too.
    public func loadChildren(of issue: String) async {
        guard let page: Paged<IssueRow> = try? await workspace.pages("plan.list", ["issue": .string(issue)]) else { return }
        children[issue] = await withProgress(page.items)
    }

    private func withProgress(_ rows: [IssueRow]) async -> [IssueRow] {
        guard rows.first?.plan == nil else { return rows }
        var result = rows
        for index in rows.indices.prefix(200) where rows[index].plan == nil {
            result[index].plan = try? await engine.call("plan.list", ["issue": .string(rows[index].issue), "limit": .integer(1)])
        }
        return result
    }

    public var timeline: [Line] { Self.group(discussion) }

    /// Every recorded change, oldest first, for the history-only view.
    public var history: [HistoryEvent] {
        discussion.compactMap { if case .event(let event) = $0 { event } else { nil } }
    }

    /// Joins adjacent changes by the same person. Creating the issue stays its own line.
    static func group(_ entries: [Entry]) -> [Line] {
        var lines: [Line] = []
        for entry in entries {
            switch entry {
            case .comment(let comment):
                lines.append(.comment(comment))
            case .event(let event):
                if case let .changes(actor, events)? = lines.last, actor == event.actor,
                   !Words.isCreation(event.changed), !events.contains(where: { Words.isCreation($0.changed) }) {
                    lines[lines.count - 1] = .changes(actor: actor, events: events + [event])
                } else {
                    lines.append(.changes(actor: event.actor, events: [event]))
                }
            }
        }
        return lines
    }

    public var progressText: String? {
        guard let plan = detail?.plan, plan.total > 0 else { return nil }
        return "\(plan.done) of \(plan.total) done"
    }

    // MARK: Editing title and description

    /// Captures input immediately and checkpoints it in the background. A pause of
    /// two seconds commits, except while an input method is composing.
    public func edit(_ field: DraftField, composing: Bool = false) {
        guard workspace.canWrite else { return }
        let begins = dirty.insert(field).inserted
        if begins { seen[field] = detail?.revision }
        lastEdit[field] = nowMilliseconds()
        if saveState != .stale { saveState = .unsaved }
        if editing == nil { editing = newID() }
        rest(field)
        inputTasks[field] = Task { [weak self] in
            // The first of it goes to the engine at once.
            if !begins {
                try? await Task.sleep(for: .milliseconds(250))
                guard !Task.isCancelled else { return }
            }
            await self?.checkpoint(field, composing: composing)
        }
        guard !composing else { return }
        // The engine accepts a pause commit two seconds after the last keystroke.
        pauseTasks[field] = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(2100))
            guard !Task.isCancelled else { return }
            await self?.commit(field, .pause)
        }
    }

    /// Nothing of this field is stored or saved by itself any more, until someone types.
    private func rest(_ field: DraftField) {
        inputTasks.removeValue(forKey: field)?.cancel()
        pauseTasks.removeValue(forKey: field)?.cancel()
    }

    private func text(_ field: DraftField) -> String { field == .title ? title : body }

    /// Shows the stored text of a field, and forgets what was typed there.
    private func restore(_ field: DraftField) {
        dirty.remove(field)
        seen[field] = nil
        if field == .title { title = detail?.title ?? title } else { body = detail?.body ?? body }
    }

    /// Takes the generation and base from every draft reply.
    private func adopt(_ checkpoint: DraftCheckpoint) {
        generation = checkpoint.generation
        base = checkpoint.draft?.base
    }

    private func checkpoint(_ field: DraftField, composing: Bool) async {
        _ = await turns.take { await self.write(field, composing: composing) }
    }

    /// Stores what was typed, on top of the issue as this window shows it. While a choice or
    /// an answer is still open, the draft stays where it is and only keeps the text.
    private func write(_ field: DraftField, composing: Bool) async -> Bool {
        guard dirty.contains(field), let detail else { return false }
        let waits = saveState == .stale || pendingOp != nil
        let from = seen[field] ?? (waits ? base : nil) ?? detail.revision
        let action = DraftAction.input(generation: generation, base: from, field: field, text: text(field),
                                       composing: composing, editedAt: lastEdit[field] ?? 1, session: editing)
        let issue = id
        do {
            adopt(try await engine.run { try $0.draft(issue: issue, action) })
            seen[field] = nil
            return true
        } catch {
            await fail(error)
            return false
        }
    }

    /// Takes this issue's draft out of the engine.
    private func drop() async -> Bool {
        guard let generation else { return true }
        let issue = id
        do {
            adopt(try await engine.run { try $0.draft(issue: issue, .discard(generation: generation)) })
            return true
        } catch {
            await fail(error)
            return false
        }
    }

    /// Commits a field on blur, Return in the title, a pause or close.
    public func commit(_ field: DraftField, _ trigger: DraftTrigger) async {
        await turns.take { await self.commitNow(field, trigger) }
    }

    private func commitNow(_ field: DraftField, _ trigger: DraftTrigger, tries: Int = 3) async {
        // What is saved now still belongs to this stretch of typing. The next one is new.
        defer { if trigger == .blur || trigger == .close { editing = nil } }
        guard dirty.contains(field), saveState != .stale else { return }
        let typed = inputTasks[field] != nil
        rest(field)
        if typed || (pendingOp == nil && base != detail?.revision) {
            guard await write(field, composing: false) else { return }
        }
        guard let generation else { return }
        if field == .title, title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            saveState = .failed(Words.blankTitle)
            return
        }
        if let conflict = conflicts.first(where: { $0.field == field.rawValue }) {
            // Other versions wait under this field. Text written over them settles it, but
            // never because someone paused while typing.
            if trigger != .pause { _ = await choose(conflict, field, text(field)) }
            return
        }
        saveState = .saving
        let issue = id
        let submitted = text(field)
        do {
            let result = try await engine.run {
                try $0.commitDraft(issue: issue, generation: generation, field: field, trigger: trigger, now: nowMilliseconds())
            }
            adopt(result)
            pendingOp = result.draft?.pending?["op"]?.string
            if pendingOp != nil {
                saveState = .uncertain
                return
            }
            // What was typed meanwhile goes on from what was just saved.
            seen[field] = base
            await refresh()
            // The engine can decline a commit, for example a pause that came too early.
            if result.draft?.unsaved.contains(field) != true, text(field) == submitted { restore(field) }
            saveState = resting
            workspace.signal()
        } catch let failure as Failure where failure.code == "stale" && tries > 1 {
            // Something about the issue changed just now. Rust knows whether this text did.
            await reread()
            await refresh()
            saveState = .unsaved
            if await write(field, composing: false) { await commitNow(field, trigger, tries: tries - 1) }
        } catch {
            await fail(error)
        }
    }

    /// Keeps `value` in a field that can also be typed in, on every device. What was typed
    /// there before gives way once that is saved. What is typed meanwhile goes on from it.
    func settle(_ conflict: Conflict, in field: DraftField, with value: String) async -> Bool {
        await turns.take { await self.choose(conflict, field, value) }
    }

    private func choose(_ conflict: Conflict, _ field: DraftField, _ value: String) async -> Bool {
        rest(field)
        let (before, typed) = (saveState, text(field))
        saveState = .saving
        guard await decide(conflict, .string(value)) else {
            saveState = before
            if dirty.contains(field) { edit(field) }
            return false
        }
        await refresh()
        if text(field) == typed { restore(field) }
        // What the engine kept of this field is settled with that. The rest goes on from it.
        if let generation {
            let issue = id
            let action = DraftAction.escape(generation: generation, field: field)
            if let left = try? await engine.run({ try $0.draft(issue: issue, action) }) { adopt(left) }
        }
        saveState = resting
        for field in dirty { edit(field) }
        return true
    }

    /// A stale draft keeps its text: re-read the draft so further typing is checkpointed
    /// on its own base, and offer Keep my text or Use latest.
    private func fail(_ error: Error) async {
        switch error {
        case let failure as Failure where failure.code == "stale":
            saveState = .stale
            seen = [:]
            await reread()
            await refresh()
        case ProcessFailure.unknown(let operation):
            pendingOp = operation ?? pendingOp
            saveState = .uncertain
            workspace.connectionLost()
        case let failure as Failure where failure.outcome == "unknown":
            saveState = .uncertain
            workspace.connectionLost()
        case ProcessFailure.unavailable:
            saveState = .failed(Words.failure(error))
            workspace.connectionLost()
        case let failure as Failure where failure.code == "invalid" && dirty.contains(.title)
            && title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty:
            saveState = .failed(Words.blankTitle)
        default:
            saveState = .failed(Words.failure(error))
        }
    }

    private func reread() async {
        let issue = id
        if let current = try? await engine.run({ try $0.draft(issue: issue) }) { adopt(current) }
    }

    /// Escape restores the uncommitted field to its last confirmed value.
    public func escape(_ field: DraftField) async {
        await turns.take {
            guard self.dirty.contains(field) else { return }
            self.rest(field)
            // Escape before the first checkpoint reached the engine: nothing is stored there,
            // so restoring the confirmed text here is the whole of it.
            guard let generation = self.generation else {
                self.restore(field)
                self.saveState = self.resting
                return
            }
            let issue = self.id
            do {
                self.adopt(try await self.engine.run { try $0.draft(issue: issue, .escape(generation: generation, field: field)) })
                self.restore(field)
                self.saveState = self.resting
            } catch {
                await self.fail(error)
            }
        }
    }

    /// After a stale revision: put my text on top of the latest version and save it.
    /// Rust never moves a draft over somebody else's text, so this takes a fresh one.
    public func keepDraft() async {
        await turns.take {
            await self.refresh()
            await self.reread()
            guard await self.drop() else { return }
            self.saveState = self.resting
            for field in self.dirty {
                self.rest(field)
                guard await self.write(field, composing: false) else { return }
            }
            for field in self.dirty { await self.commitNow(field, .blur) }
        }
    }

    /// After a stale revision: drop my text and show the latest version.
    public func useLatest() async {
        await turns.take {
            DraftField.allCases.forEach(self.rest)
            await self.reread()
            guard await self.drop() else { return }
            await self.refresh()
            DraftField.allCases.forEach(self.restore)
            self.saveState = self.resting
        }
    }

    /// After a lost reply: ask the engine whether the saved intent happened. Newer
    /// unsaved text in the draft stays on screen.
    public func checkAgain() async {
        await turns.take {
            let issue = self.id
            do {
                let result = try await self.engine.run { try $0.reconcileDraft(issue: issue) }
                await self.refresh()
                self.show(result)
                self.retryable = self.pendingOp != nil
            } catch {
                await self.fail(error)
            }
        }
    }

    /// After Check again found no receipt: send the same saved intent once more.
    public func sendAgain() async {
        await turns.take {
            guard self.retryable, let op = self.pendingOp, let generation = self.generation else { return }
            let issue = self.id
            do {
                let result = try await self.engine.run { try $0.retryDraft(issue: issue, generation: generation, operation: op) }
                await self.refresh()
                self.show(result)
                self.retryable = false
                self.workspace.signal()
            } catch {
                await self.fail(error)
            }
        }
    }

    /// Close and Quit use the same commit rule as blur. Returns false if work is still unsaved.
    @discardableResult
    public func finish() async -> Bool {
        for field in DraftField.allCases where dirty.contains(field) { await commit(field, .close) }
        // Nothing waits any more, so the engine needn't keep a copy of the text.
        if !hasUnsavedWork {
            await turns.take {
                guard !self.hasUnsavedWork, let generation = self.generation else { return }
                let issue = self.id
                if let left = try? await self.engine.run({ try $0.draft(issue: issue, .discard(generation: generation)) }) {
                    self.adopt(left)
                }
            }
        }
        return !hasUnsavedWork
    }

    public var staleFields: Set<DraftField> { saveState == .stale ? dirty : [] }
    public var hasUnsavedWork: Bool { !dirty.isEmpty || saveState == .saving || saveState == .uncertain }

    // MARK: Plan

    /// A sub-issue is an issue whose parent is this one, placed after the last sibling.
    public func addSubIssue(title: String) async -> Bool {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let detail else { return false }
        let last = plan.compactMap { $0.rank.flatMap(Int64.init) }.max()
        let op = newID()
        let params = engine.write(["issue": .string(newID()), "fields": .object([
            "title": .string(trimmed), "parent": .string(id), "rank": .string(String((last ?? -1024) + 1024))])], op: op)
        switch await workspace.send("issue.create", params, op: op, summary: "Add a sub-issue to \(detail.key)", issue: nil) {
        case .saved:
            await refresh()
            workspace.signal()
            return true
        case .failed(let message):
            workspace.show(message)
            return false
        case .uncertain:
            return false
        }
    }

    /// Moves a sub-issue one place up or down by choosing a rank between its new neighbours.
    public func move(_ item: IssueRow, by offset: Int) async {
        guard let index = plan.firstIndex(where: { $0.issue == item.issue }) else { return }
        let target = index + offset
        guard plan.indices.contains(target) else { return }
        var others = plan
        others.remove(at: index)
        let ranks = others.map { $0.rank.flatMap(Int64.init) }
        let before = target > 0 ? ranks[target - 1] : nil
        let after = target < ranks.count ? ranks[target] : nil
        let rank: Int64?
        switch (before, after) {
        case let (low?, high?): rank = high - low > 1 ? low + (high - low) / 2 : nil
        case let (low?, nil): rank = low + 1024
        case let (nil, high?): rank = high - 1024
        case (nil, nil): rank = 0
        }
        guard let rank else { return workspace.show("Formola can't place it there yet. Move another sub-issue first.") }
        await place(item, parent: .string(id), rank: .string(String(rank)), summary: "Move \(item.key) among the sub-issues")
    }

    /// Takes a sub-issue out of this plan. The issue itself stays.
    public func removeFromPlan(_ item: IssueRow) async {
        await place(item, parent: .null, rank: .null, summary: "Remove \(item.key) as a sub-issue")
    }

    private func place(_ item: IssueRow, parent: Value, rank: Value, summary: String) async {
        let op = newID()
        let params = engine.write(["issue": .string(item.issue), "expected": .string(item.revision), "parent": parent,
                                   "rank": rank, "viewSequence": .string(planSequence)], op: op)
        switch await workspace.send("plan.move", params, op: op, summary: summary, issue: item.issue) {
        case .saved:
            await refresh()
            workspace.signal()
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }

    // MARK: Discussion

    /// Only the author can edit or delete a comment; the engine refuses anyone else.
    public func mine(_ comment: Comment) -> Bool { comment.author == workspace.me?.person }

    public func edit(_ comment: Comment, body: String) async -> Bool {
        let text = body.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, text != comment.body, let detail else { return false }
        return await commentWrite("comment.update", comment, ["body": .string(text)], detail: detail,
                                  summary: "Edit a comment on \(detail.key)") != nil
    }

    public func delete(_ comment: Comment) async {
        guard let detail else { return }
        if let receipt = await commentWrite("comment.delete", comment, [:], detail: detail,
                                            summary: "Delete a comment on \(detail.key)") {
            workspace.offer("Comment deleted", undo: .restoreComment(issue: id, comment: comment.comment,
                                                                     revision: receipt.commentRevision ?? receipt.revision))
        }
    }

    public func restore(comment: String, revision: String) async {
        guard let detail else { return }
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(revision), "comment": .string(comment),
                                   "issueRevision": .string(detail.revision)], op: op)
        switch await workspace.send("comment.restore", params, op: op, summary: "Restore a comment", issue: id) {
        case .saved:
            workspace.show("Comment restored")
            await refresh()
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }

    private func commentWrite(_ method: String, _ comment: Comment, _ extra: [String: Value], detail: IssueDetail,
                              summary: String) async -> WriteReceipt? {
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(comment.revision),
                                   "comment": .string(comment.comment), "issueRevision": .string(detail.revision)]
            .merging(extra) { new, _ in new }, op: op)
        switch await workspace.send(method, params, op: op, summary: summary, issue: id) {
        case .saved(let receipt):
            await refresh()
            return receipt
        case .failed(let message):
            workspace.show(message)
            return nil
        case .uncertain:
            return nil
        }
    }

    /// Adds or removes this person's +1 on a comment.
    public func react(_ comment: Comment) async {
        guard let detail, let me = workspace.me else { return }
        let op = newID()
        let on = !comment.plusOne.contains(me.person)
        let params = engine.write(["issue": .string(id), "expected": .string(comment.revision),
                                   "comment": .string(comment.comment), "issueRevision": .string(detail.revision),
                                   "plusOne": .bool(on)], op: op)
        switch await workspace.send("comment.react", params, op: op, summary: on ? "+1 on a comment" : "Remove +1", issue: id) {
        case .saved: await refresh()
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }

    public func send() async {
        let text = reply.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, let detail, !sending else { return }
        sending = true
        defer { sending = false }
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(detail.revision),
                                   "comment": .string(newID()), "body": .string(text)], op: op)
        switch await workspace.send("comment.create", params, op: op, summary: "Comment on \(detail.key)", issue: id) {
        case .saved:
            reply = ""
            await refresh()
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }
}
