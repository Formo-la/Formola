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

    public nonisolated let id: String
    public private(set) var detail: IssueDetail?
    public private(set) var plan: [IssueRow] = []
    public private(set) var discussion: [Entry] = []
    public private(set) var saveState: SaveState = .saved
    public private(set) var failure: String?
    public var title = ""
    public var body = ""
    public var reply = ""
    public private(set) var sending = false

    unowned let workspace: WorkspaceModel
    private var generation: String?
    private var base: String?
    private var editing: String?
    private var inputTask: Task<Void, Never>?
    private var pauseTask: Task<Void, Never>?
    private var dirty: Set<DraftField> = []
    private var lastEdit: UInt64 = 0

    init(id: String, workspace: WorkspaceModel) {
        self.id = id
        self.workspace = workspace
    }

    private var engine: Engine { workspace.engine }
    public var key: String { detail?.key ?? "" }

    // MARK: Loading

    /// Reads the record and any surviving draft. A draft from before a crash wins
    /// over the stored text until the person commits or escapes it.
    public func load() async {
        do {
            let detail: IssueDetail = try await engine.call("issue.get", ["issue": .string(id)])
            let issue = id
            let checkpoint = try await engine.run { try $0.reconcileDraft(issue: issue) }
            self.detail = detail
            generation = checkpoint.generation
            if let draft = checkpoint.draft {
                title = draft.title
                body = draft.body
                base = draft.base
                if !draft.settled {
                    if draft.title != detail.title { dirty.insert(.title) }
                    if draft.body != detail.body { dirty.insert(.body) }
                }
                saveState = draft.pending != nil ? .uncertain : (dirty.isEmpty ? .saved : .unsaved)
            } else {
                title = detail.title
                body = detail.body
                base = detail.revision
                saveState = .saved
            }
            failure = nil
            await loadRelated()
        } catch {
            failure = Words.failure(error)
        }
    }

    /// Re-reads after another change. Never replaces text the person is editing.
    public func refresh() async {
        guard let fresh: IssueDetail = try? await engine.call("issue.get", ["issue": .string(id)]) else { return }
        let previous = detail
        detail = fresh
        if !dirty.contains(.title), saveState == .saved || previous?.title == title { title = fresh.title }
        if !dirty.contains(.body), saveState == .saved || previous?.body == body { body = fresh.body }
        if dirty.isEmpty { base = fresh.revision }
        await loadRelated()
    }

    private func loadRelated() async {
        async let plan: Page<IssueRow>? = try? engine.call("plan.list", ["issue": .string(id), "limit": .integer(100)])
        async let comments: Page<Comment>? = try? engine.call("comment.list", ["issue": .string(id), "limit": .integer(100)])
        async let history: Page<HistoryEvent>? = try? engine.call("issue.history", ["issue": .string(id), "limit": .integer(100)])
        self.plan = await plan?.items ?? []
        discussion = Self.interleave(comments: await comments?.items ?? [], history: await history?.items ?? [])
    }

    /// Orders comments by their first recorded event. Comments older than the loaded
    /// history come first, in the engine's order.
    static func interleave(comments: [Comment], history: [HistoryEvent]) -> [Entry] {
        let events = history.sorted { (Int($0.sequence) ?? 0, Int($0.ordinal) ?? 0) < (Int($1.sequence) ?? 0, Int($1.ordinal) ?? 0) }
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

    public var progressText: String? {
        guard let plan = detail?.plan, plan.total > 0 else { return nil }
        return "\(plan.done) of \(plan.total) planned done"
    }

    // MARK: Editing title and description

    /// Captures input immediately and checkpoints it in the background. A pause of
    /// two seconds commits, except while an input method is composing.
    public func edit(_ field: DraftField, composing: Bool = false) {
        guard workspace.canWrite else { return }
        dirty.insert(field)
        lastEdit = nowMilliseconds()
        if saveState != .stale { saveState = .unsaved }
        if editing == nil { editing = newID() }
        inputTask?.cancel()
        inputTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled else { return }
            await self?.checkpoint(field, composing: composing)
        }
        pauseTask?.cancel()
        guard !composing else { return }
        // The engine accepts a pause commit two seconds after the last keystroke.
        pauseTask = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(2100))
            guard !Task.isCancelled else { return }
            await self?.commit(field, .pause)
        }
    }

    private func checkpoint(_ field: DraftField, composing: Bool) async {
        guard let detail else { return }
        let text = field == .title ? title : body
        let action = DraftAction.input(generation: generation, base: base ?? detail.revision, field: field, text: text,
                                       composing: composing, editedAt: max(lastEdit, 1), session: editing)
        let issue = id
        do {
            let result = try await engine.run { try $0.draft(issue: issue, action) }
            generation = result.generation
            base = result.draft?.base ?? base
        } catch {
            fail(error)
        }
    }

    /// Commits a field on blur, Return in the title, a pause or close.
    public func commit(_ field: DraftField, _ trigger: DraftTrigger) async {
        if trigger == .blur || trigger == .close { editing = nil }
        guard dirty.contains(field), saveState != .stale else { return }
        if inputTask != nil {
            inputTask?.cancel()
            inputTask = nil
            await checkpoint(field, composing: false)
        }
        pauseTask?.cancel()
        guard let generation else { return }
        if field == .title, title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            saveState = .failed(Words.blankTitle)
            return
        }
        saveState = .saving
        let issue = id
        let submitted = field == .title ? title : body
        do {
            let result = try await engine.run {
                try $0.commitDraft(issue: issue, generation: generation, field: field, trigger: trigger, now: nowMilliseconds())
            }
            self.generation = result.generation
            if result.draft?.pending != nil {
                saveState = .uncertain
                return
            }
            // Saved only when the stored record now holds what was submitted. The engine
            // can decline a commit, for example a pause that came too early.
            await refresh()
            let stored = field == .title ? detail?.title : detail?.body
            let current = field == .title ? title : body
            if stored == submitted, current == submitted { dirty.remove(field) }
            saveState = dirty.isEmpty ? .saved : .unsaved
            workspace.signal()
        } catch let failure as Failure where failure.code == "stale" {
            saveState = .stale
            await refresh()
        } catch {
            fail(error)
        }
    }

    private func fail(_ error: Error) {
        switch error {
        case ProcessFailure.unknown: saveState = .uncertain
        case let failure as Failure where failure.code == "stale": saveState = .stale
        case let failure as Failure where failure.code == "invalid" && dirty.contains(.title)
            && title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty:
            saveState = .failed(Words.blankTitle)
        default: saveState = .failed(Words.rolledBack)
        }
    }

    /// Escape restores the uncommitted field to its last confirmed value.
    public func escape(_ field: DraftField) async {
        guard dirty.contains(field), let generation else { return }
        inputTask?.cancel()
        pauseTask?.cancel()
        let issue = id
        do {
            let result = try await engine.run { try $0.draft(issue: issue, .escape(generation: generation, field: field)) }
            self.generation = result.generation
            dirty.remove(field)
            if field == .title { title = detail?.title ?? title } else { body = detail?.body ?? body }
            saveState = dirty.isEmpty ? .saved : .unsaved
        } catch {
            fail(error)
        }
    }

    /// After a stale revision: keep my text on top of the latest version.
    public func keepDraft() async {
        guard let detail else { return }
        base = detail.revision
        saveState = .unsaved
        for field in dirty { await checkpoint(field, composing: false) }
        for field in dirty { await commit(field, .enter) }
    }

    /// After a stale revision: drop my text and show the latest version.
    public func useLatest() async {
        guard let generation else { return }
        let issue = id
        do {
            let result = try await engine.run { try $0.draft(issue: issue, .discard(generation: generation)) }
            self.generation = result.generation
            dirty = []
            title = detail?.title ?? title
            body = detail?.body ?? body
            base = detail?.revision
            saveState = .saved
        } catch {
            fail(error)
        }
    }

    /// After a lost reply: ask the engine whether the saved intent happened.
    public func checkAgain() async {
        let issue = id
        do {
            let result = try await engine.run { try $0.reconcileDraft(issue: issue) }
            generation = result.generation
            if result.draft?.pending == nil {
                dirty = []
                saveState = .saved
                await refresh()
            } else {
                saveState = .uncertain
            }
        } catch {
            fail(error)
        }
    }

    /// Close and Quit use the same commit rule as blur.
    public func finish() async {
        for field in [DraftField.title, .body] where dirty.contains(field) { await commit(field, .close) }
    }

    public var hasUnsavedWork: Bool { !dirty.isEmpty || saveState == .saving || saveState == .uncertain }

    // MARK: Discussion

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
