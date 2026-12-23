import Foundation
import Observation
import FormolaProcess

/// One open issue: its record, its plan and its discussion. `Typing.swift` has what someone
/// types here, and `Notes.swift` what they write in the discussion.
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
    public internal(set) var detail: IssueDetail?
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
    public private(set) var failure: String?

    public var title = ""
    public var body = ""
    /// The next comment of this person, as far as it is written.
    public var reply = "" {
        didSet { if reply != oldValue { replied(after: oldValue) } }
    }
    /// Own comments being changed, by comment.
    public internal(set) var edits: [String: CommentEdit] = [:]
    /// What this window last asked to save in a comment. The list on screen can be older, and a
    /// Cancel can have come too late.
    var saved: [String: String] = [:]
    /// Where someone types in the title or the description.
    var typing: [DraftField: Typing] = [:]
    /// The comment the reply will be.
    var replyID: String?
    /// Nobody typed it in this window. It waited in the engine.
    var replyIsFound = false
    /// What they pressed Send for, as far as it isn't there yet. Nil while nothing is sent.
    var pressed: String?
    /// Every comment that was loaded, a deleted one too.
    var comments: [Comment] = []
    /// Whether this window has what waited in the engine for the discussion.
    var foundNotes = false
    /// The last look at the discussion failed, so what shows can be old.
    public private(set) var discussionUnread = false

    /// The title of the next sub-issue, as far as it is written, and whether its field shows.
    public var subIssue = ""
    public var isAddingSubIssue = false

    /// Last adopted checkpoint and reply time on the serial helper queue.
    var kept: DraftCheckpoint?
    var lastDraftReplyAt: UInt64 = 0
    /// Fields that changed elsewhere, until this window has read what stands there.
    var unread: Set<DraftField> = []
    /// The last save needs reconciliation on reopen.
    var lost = false
    /// Text of this window is on its way to the engine.
    var isTelling = false
    /// Texts of this window that the engine may have, by place. Any other text there was
    /// typed in another running copy of Formola.
    var own: [Place: Set<String>] = [:]
    /// Why the text of a place couldn't be kept or saved.
    var trouble: [Place: String] = [:]
    var isSaving = false
    /// What is typed without leaving the field in between shows as one change in the history.
    var session: String?
    var storing: Task<Void, Never>?
    var pausing: [DraftField: Task<Void, Never>] = [:]
    /// Saves and everything else about text run one at a time.
    let turns = Turns()
    /// No tab and no window shows it any more. The engine had every letter by then, and
    /// whatever is still under way here must not bring one of them back.
    var isClosed = false

    /// Strong, so a load or save still running when the workspace closes finds it. The
    /// workspace lets go of its documents when it stops, which ends the cycle.
    let workspace: WorkspaceModel

    init(id: String, workspace: WorkspaceModel) {
        self.id = id
        self.workspace = workspace
    }

    var engine: Engine { workspace.engine }
    public var key: String { detail?.key ?? "" }
    /// Another device can move it to Trash while it is open here.
    public var isInTrash: Bool { detail.map { $0.life != "live" } ?? false }
    /// It was even emptied from Trash.
    public private(set) var isGone = false

    // MARK: Loading

    /// Reads the record and everything that waits in the engine for it. Text from before a
    /// crash shows instead of the stored one until the person saves or drops it. Loads run in
    /// turn with saves, and never replace a field someone has started typing in.
    public func load() async {
        await turns.take { await self.read() }
    }

    /// The same with a new helper. Whatever failed with the last one is tried again.
    func resume() async {
        trouble = [:]
        await load()
        await store()
    }

    private func read() async {
        do {
            let issue = id
            let response = try await requestDraft { try $0.settledDraft(issue: issue) }
            let detail: IssueDetail = try await engine.call("issue.get", ["issue": .string(id)])
            self.detail = detail
            isGone = false
            failure = nil
            adopt(response)
            takeOver()
            showStored()
            await loadRelated()
            resumeAutosave()
        } catch {
            isGone = (error as? Failure)?.code == "absent"
            failure = Words.unread(error)
        }
    }

    /// Reads it again after another change. Never replaces text the person is typing.
    public func refresh() async {
        let fresh: IssueDetail
        do {
            fresh = try await engine.call("issue.get", ["issue": .string(id)])
        } catch {
            isGone = (error as? Failure)?.code == "absent"
            return
        }
        let returns = isInTrash && fresh.life == "live"
        let found = await readSharedDraft(at: fresh.revision)
        (detail, failure) = (fresh, nil)
        if let found { adopt(found) }
        workspace.noticed(fresh)
        showStored()
        // It is back, so whatever waited for that is saved now.
        if returns { resumeAutosave(promised: true) }
        await loadRelated()
    }

    /// Takes the issue out of Trash again, for everyone.
    public func putBack() async {
        guard let detail else { return }
        _ = await workspace.restore(detail.row)
        await refresh()
    }

    private func loadRelated() async {
        // A choice is actionable only after its alternatives arrived for
        // this revision. An older refresh cannot release a newer decision.
        let revision = detail?.revision
        defer {
            if let detail, detail.revision == revision {
                unread = unread.filter { field in
                    detail.conflicts.contains(.string(field.rawValue))
                        && !conflicts.contains { $0.field == field.rawValue }
                }
            }
        }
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
        if let plan: Paged<IssueRow> = try? await workspace.pages("plan.list", scope) {
            planSequence = plan.viewSequence ?? planSequence
            // Older v2 helpers lack row progress. Keep that compatibility read
            // behind one adapter and retire it with support for those helpers.
            self.plan = await withProgress(plan.items)
        }
        for issue in children.keys { await loadChildren(of: issue) }
        let comments: Paged<Comment>? = try? await workspace.pages("comment.list", scope)
        let history: Paged<HistoryEvent>? = try? await workspace.pages("issue.history", scope)
        // What was read before stays when a look fails. An empty discussion would be wrong.
        discussionUnread = comments == nil || history == nil
        guard let comments else { return }
        if let history {
            discussionPartial = comments.partial || history.partial
            discussion = Self.interleave(comments: comments.items, history: history.items)
        }
        compare(comments)
        await loadConflicts(comments.items, history?.items ?? [])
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

    // MARK: Plan

    /// Adds what is written in the field of a new sub-issue. The field empties at once, so a
    /// second Return can't make a second copy and the next title has room. The title comes back
    /// if it wasn't saved.
    public func addSubIssue() async {
        let title = subIssue
        guard !isBlank(title) else { return }
        subIssue = ""
        _ = await addSubIssue(title: title)
    }

    /// A sub-issue is an issue whose parent is this one, placed after the last sibling.
    func addSubIssue(title: String) async -> Bool {
        let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty, let detail else {
            if subIssue.isEmpty { subIssue = title }
            return false
        }
        let last = plan.compactMap { $0.rank.flatMap(Int64.init) }.max()
        let op = newID()
        let params = engine.write(["issue": .string(newID()), "fields": .object([
            "title": .string(trimmed), "parent": .string(id), "rank": .string(String((last ?? -1024) + 1024))])], op: op)
        switch await workspace.send("issue.create", params, op: op, summary: "Add a sub-issue to \(detail.key)", issue: nil) {
        case .saved:
            await refresh()
            workspace.signal()
            return true
        case .failed(let error):
            if subIssue.isEmpty { subIssue = title }
            workspace.show(Words.failure(error))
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
        case .failed(let error): workspace.show(Words.failure(error))
        case .uncertain: break
        }
    }
}
