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
    /// Fields someone typed in that aren't saved yet.
    private var dirty: Set<DraftField> = []
    /// Of these, the ones whose last letters the engine doesn't have yet.
    private var unstored: Set<DraftField> = []
    /// Fields with text in the engine's draft. It knows what each of them replaces.
    private var kept: Set<DraftField> = []
    /// What the writer saw in a field, until the engine has the first of their text.
    private var seen: [DraftField: DraftSeen] = [:]
    /// Fields where something else stands by now than their writer saw. They choose.
    public private(set) var staleFields: Set<DraftField> = []
    /// Fields where an input method is still putting letters together.
    private var composing: Set<DraftField> = []
    private var editing: String?
    private var inputTasks: [DraftField: Task<Void, Never>] = [:]
    private var pauseTasks: [DraftField: Task<Void, Never>] = [:]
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
    /// Another device can move it to Trash while it is open here.
    public var isInTrash: Bool { detail.map { $0.life != "live" } ?? false }
    /// It was even emptied from Trash.
    private(set) var isGone = false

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
    /// A field with newer letters stays as it is.
    private func show(_ checkpoint: DraftCheckpoint) {
        adopt(checkpoint)
        for field in DraftField.allCases where !unstored.contains(field) {
            guard let draft = checkpoint.draft, kept.contains(field) else { restore(field); continue }
            dirty.insert(field)
            if field == .title { title = draft.title } else { body = draft.body }
        }
        saveState = resting
    }

    /// How the text stands while nothing is being saved.
    private var resting: SaveState {
        if pendingOp != nil { return .uncertain }
        return dirty.isEmpty ? .saved : staleFields.isEmpty ? .unsaved : .stale
    }

    /// Re-reads after another change. Never replaces text the person is editing.
    public func refresh() async {
        let fresh: IssueDetail
        do {
            fresh = try await engine.call("issue.get", ["issue": .string(id)])
        } catch {
            isGone = (error as? Failure)?.code == "absent"
            return
        }
        let returns = isInTrash && fresh.life == "live"
        detail = fresh
        workspace.noticed(fresh)
        if !dirty.contains(.title) { title = fresh.title }
        if !dirty.contains(.body) { body = fresh.body }
        // It is back, so what was typed meanwhile can be saved.
        if returns { goOn() }
        await loadRelated()
    }

    /// Takes the issue out of Trash again, for everyone.
    public func putBack() async {
        guard let detail else { return }
        _ = await workspace.restore(detail.row)
        await refresh()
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
        if begins { seen[field] = shown(field) }
        unstored.insert(field)
        if composing { self.composing.insert(field) } else { self.composing.remove(field) }
        lastEdit[field] = nowMilliseconds()
        saveState = resting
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

    /// Whatever isn't saved yet is, after a pause.
    private func goOn() {
        for field in dirty { edit(field, composing: composing.contains(field)) }
    }

    /// Nothing of this field is stored or saved by itself any more, until someone types.
    private func rest(_ field: DraftField) {
        inputTasks.removeValue(forKey: field)?.cancel()
        pauseTasks.removeValue(forKey: field)?.cancel()
    }

    private func text(_ field: DraftField) -> String { field == .title ? title : body }

    /// What stands in a field, as this window shows it to whoever isn't typing there.
    private func shown(_ field: DraftField) -> DraftSeen {
        let text = field == .title ? detail?.title : detail?.body
        return DraftSeen(text ?? "", observed: detail?.observed?[field.rawValue])
    }

    /// Shows the stored text of a field, and forgets what was typed there.
    private func restore(_ field: DraftField) {
        dirty.remove(field)
        unstored.remove(field)
        composing.remove(field)
        seen[field] = nil
        if field == .title { title = detail?.title ?? title } else { body = detail?.body ?? body }
    }

    /// Takes in where the engine's draft stands, from every reply about it.
    private func adopt(_ checkpoint: DraftCheckpoint) {
        let draft = checkpoint.draft
        let waits = Set(draft?.unsaved ?? [])
        // A text that no longer waits was saved. Letters typed since go on from it.
        for field in kept.subtracting(waits) {
            seen[field] = DraftSeen((field == .title ? draft?.title : draft?.body) ?? "")
        }
        generation = checkpoint.generation
        kept = waits
        staleFields = Set(draft?.stale ?? [])
        pendingOp = draft?.pending?["op"]?.string
    }

    private func checkpoint(_ field: DraftField, composing: Bool) async {
        await turns.take {
            if await self.write(field, composing: composing) { self.saveState = self.resting }
        }
    }

    /// Stores what was typed. The engine takes it whatever happened to the issue meanwhile.
    private func write(_ field: DraftField, composing: Bool) async -> Bool {
        guard detail != nil, dirty.contains(field) else { return false }
        let (typed, known) = (text(field), staleFields)
        let (at, session) = (lastEdit[field] ?? 1, editing)
        guard await tell({ .input(generation: $0, over: self.seen[field], field: field, text: typed, composing: composing,
                                  editedAt: at, session: session) }) else { return false }
        seen[field] = nil
        if text(field) == typed { unstored.remove(field) }
        // Whoever has to choose sees what stands there now.
        if !staleFields.isSubset(of: known) { await refresh() }
        return true
    }

    /// Forgets what the engine has of a field.
    private func forget(_ field: DraftField) async -> Bool {
        rest(field)
        guard generation != nil else { return true }
        return await tell { .escape(generation: $0 ?? "", field: field) }
    }

    /// Sends one draft command. Another window of this person or a lost answer can have moved
    /// the draft on, so it is read once more then.
    private func tell(_ action: (String?) -> DraftAction) async -> Bool {
        let issue = id
        for last in [false, true] {
            let next = action(generation)
            do {
                adopt(try await engine.run { try $0.draft(issue: issue, next) })
                return true
            } catch let failure as Failure where failure.code == "stale" && !last {
                await reread()
            } catch {
                fail(error)
                return false
            }
        }
        return false
    }

    /// Commits a field on blur, Return in the title, a pause or close.
    public func commit(_ field: DraftField, _ trigger: DraftTrigger) async {
        await turns.take { await self.commitNow(field, trigger) }
    }

    private func commitNow(_ field: DraftField, _ trigger: DraftTrigger, tries: Int = 3) async {
        // What is saved now still belongs to this stretch of typing. The next one is new.
        defer { if trigger == .blur || trigger == .close { editing = nil } }
        guard dirty.contains(field) else { return }
        rest(field)
        // Whatever becomes of saving it, the engine has every letter first.
        if unstored.contains(field) {
            guard await write(field, composing: false) else { return }
        }
        guard let generation else { return }
        if field == .title, title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            saveState = .failed(Words.blankTitle)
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
            if pendingOp == nil {
                await refresh()
                // The engine can decline a save: it came too early, or something else stands
                // there than the writer saw.
                if !kept.contains(field), text(field) == submitted { restore(field) }
                workspace.signal()
            }
            saveState = resting
        } catch let failure as Failure where failure.code == "stale" && tries > 1 {
            // Something changed just now. The engine knows whether it matters to this text.
            await reread()
            unstored.insert(field)
            await commitNow(field, trigger, tries: tries - 1)
        } catch let failure as Failure where failure.code == "conflict" {
            // Several versions stand there, and the writer saw them. Text written over them
            // settles it, but never because someone paused while typing.
            await reread()
            if trigger != .pause, !staleFields.contains(field), let shown = conflicts.first(where: { $0.field == field.rawValue }) {
                _ = await choose(shown, field, submitted, over: submitted)
            } else {
                await refresh()
                saveState = resting
            }
        } catch let failure as Failure where failure.code == "absent" {
            // It is in Trash, or gone for good. The engine keeps the text either way.
            await refresh()
            if isInTrash { saveState = resting } else { fail(failure) }
        } catch {
            fail(error)
        }
    }

    /// Keeps `value` in a field that can also be typed in, on every device. What was typed
    /// there before gives way once that is saved. What is typed meanwhile goes on from it.
    func settle(_ conflict: Conflict, in field: DraftField, with value: String) async -> Bool {
        let typed = text(field)
        return await turns.take { await self.choose(conflict, field, value, over: typed) }
    }

    private func choose(_ conflict: Conflict, _ field: DraftField, _ value: String, over typed: String) async -> Bool {
        rest(field)
        saveState = .saving
        guard await decide(conflict, .string(value)) else {
            saveState = resting
            if !unstored.isEmpty { goOn() }
            return false
        }
        // What the engine kept of this field is settled with that. What was typed since
        // goes on from it.
        _ = await forget(field)
        seen[field] = DraftSeen(value)
        await refresh()
        if text(field) == typed { restore(field) }
        saveState = resting
        goOn()
        return true
    }

    /// The text stays, and the engine has all of it that got there.
    private func fail(_ error: Error) {
        switch error {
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
            guard self.dirty.contains(field), await self.forget(field) else { return }
            self.restore(field)
            self.saveState = self.resting
        }
    }

    /// Puts my text over what this window shows as the latest, and saves it. The engine asks
    /// again if that isn't the latest any more.
    public func keepDraft() async {
        await turns.take {
            for field in self.staleFields {
                self.seen[field] = self.shown(field)
                self.unstored.insert(field)
            }
            for field in DraftField.allCases { await self.commitNow(field, .blur) }
        }
    }

    /// Drops my text wherever something else stands by now, and shows that.
    public func useLatest() async {
        await turns.take {
            let given = self.staleFields
            for field in given {
                guard await self.forget(field) else { return }
            }
            await self.refresh()
            given.forEach(self.restore)
            self.saveState = self.resting
            self.goOn()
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
                self.fail(error)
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
                self.fail(error)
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
