import Foundation
import FormolaProcess

/// An own comment while its author changes it.
public struct CommentEdit: Equatable, Sendable {
    public internal(set) var text: String
    /// What it said when they began, and which versions of it they saw if some competed.
    var over: String
    var observed: String?
    /// What they asked to save since then, the latest last. The comment can say any of it by
    /// now, although no answer came.
    var asked: [String] = []
    /// What it said before that. A list of comments can be older than their last save.
    var past: Set<String> = []
    /// It was only found in the engine, so it goes on with whoever changes it in another
    /// running copy.
    var isFound = false
    /// Tells this stretch of changing it from the next one, after a Cancel.
    let id = newID()

    var isChanged: Bool { text != over || !asked.isEmpty }

    /// Their own text stands there now.
    mutating func rebase(from saved: String) {
        past.insert(over)
        (over, observed, asked) = (saved, nil, [])
    }
}

/// The discussion and what someone writes for it. A reply waits in the engine like any other
/// text, under the identity its comment will have. So it outlives its tab, and sending it a
/// second time after a lost answer never posts it twice.
extension IssueDocument {
    /// The text that waits for one comment. Nothing waits while it says the same as before.
    func note(_ comment: String) -> DraftNote? {
        if comment == replyID { return isBlank(reply) ? nil : DraftNote(comment: comment, text: reply) }
        guard let edit = edits[comment], edit.isChanged else { return nil }
        return DraftNote(comment: comment, text: edit.text, over: edit.over, observed: edit.observed, asked: edit.asked.last)
    }

    // MARK: Replying

    /// A comment is on its way.
    public var sending: Bool { pressed != nil }

    /// The first letter of a reply chooses the comment it will be.
    func replied(after earlier: String) {
        replyIsFound = false
        if replyID == nil, !reply.isEmpty { replyID = newID() }
        if let replyID { trouble[.comment(replyID)] = nil }
        storeSoon(after: earlier.isEmpty ? 0 : 250)
    }

    /// Sends the reply as it stands now. It stays in its field until it is there, and what is
    /// typed meanwhile is the next one.
    public func send() async {
        let text = sendable(reply)
        guard detail != nil, !text.isEmpty, !sending else { return }
        guard !isInTrash else { return workspace.show(Words.sendInTrash) }
        pressed = text
        defer { pressed = nil }
        await turns.take { await self.post() }
    }

    /// Posts what they pressed Send for, as far as it isn't there already.
    private func post(last: Bool = false) async {
        guard let waiting = replyID, !isBlank(reply) else { return }
        // If its answer gets lost, this says which comment it is. That is a new one from here on
        // if another running copy goes on with this very reply.
        try? await write(.comment(waiting))
        guard let detail, let comment = replyID, let text = pressed, !text.isEmpty else { return }
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(detail.revision),
                                   "comment": .string(comment), "body": .string(text)], op: op)
        switch await workspace.send("comment.create", params, op: op, summary: "Comment on \(detail.key)", issue: id) {
        case .saved:
            if replyID == comment { posted(text) }
            await refresh()
        case .failed(let error as Failure) where error.kind == .stale && !last:
            // Something else changed on the issue. A comment goes with any of it, and an earlier
            // try can turn out to have worked.
            await refresh()
            await post(last: true)
        case .failed(let error as Failure) where error.kind == .conflict:
            // This very comment is there already, with this text or an earlier one.
            await refresh()
            guard replyID == comment else { return last ? () : await post(last: true) }
            replyID = newID()
            workspace.show("Part of this may be there already. Look before you send it again.")
        case .failed(let error): workspace.show((error as? Failure)?.kind == .invalid ? refusal(of: text, at: .comment(comment)) : Words.failure(error))
        case .uncertain: break
        }
    }

    /// The comment this reply was to be is there. Whatever it doesn't say yet is the next one.
    private func posted(_ there: String) {
        guard let id = replyID else { return }
        // Nobody typed it here. Then it is another running copy that goes on with the rest.
        let isTheirs = replyIsFound
        pressed = pressed.map { isTheirs ? "" : rest(of: $0, after: there) }
        reply = isTheirs ? "" : rest(of: reply, after: there)
        replyID = isBlank(reply) ? nil : following(id)
    }

    // MARK: Changing a comment

    /// Only the author can edit or delete a comment; the engine refuses anyone else.
    public func mine(_ comment: Comment) -> Bool { comment.author == workspace.me?.person }

    public func change(_ comment: Comment) {
        guard workspace.canWrite, mine(comment), edits[comment.comment] == nil, let body = comment.body else { return }
        edits[comment.comment] = CommentEdit(text: body, over: body, observed: comment.versions)
    }

    public func type(_ text: String, in comment: Comment) {
        guard let earlier = edits[comment.comment], earlier.text != text else { return }
        edits[comment.comment]?.text = text
        edits[comment.comment]?.isFound = false
        trouble[.comment(comment.comment)] = nil
        storeSoon(after: earlier.isChanged ? 250 : 0)
    }

    /// Forgets what was typed there. A save that still waits for its turn doesn't happen.
    public func cancel(_ comment: Comment) {
        edits[comment.comment] = nil
        trouble[.comment(comment.comment)] = nil
        storeSoon(after: 0)
    }

    /// What an own comment says by now, if its author saw something else when they began to
    /// change it. They choose.
    public func latest(_ comment: Comment) -> String? {
        guard let edit = edits[comment.comment] else { return nil }
        let place = Place.comment(comment.comment), body = comment.body ?? ""
        if isElsewhere(place) { return waiting(place) }
        guard comment.versions == nil else { return edit.observed == comment.versions ? nil : body }
        return edit.over == body || edit.past.contains(body) ? nil : body
    }

    /// Why a comment under change needs its author, if one does.
    var commentTrouble: String? {
        if comments.contains(where: { latest($0) != nil }) { return "A comment you are changing says something else by now. Choose which text to keep." }
        return trouble.first { if case .comment = $0.key { true } else { false } }?.value
    }

    /// Goes on with what stands there now, and drops what this person typed.
    public func useLatest(_ comment: Comment) {
        let place = Place.comment(comment.comment)
        if isElsewhere(place), let theirs = waiting(place) {
            own[place] = [theirs]
            edits[comment.comment]?.text = theirs
            edits[comment.comment]?.isFound = true
        } else {
            edits[comment.comment] = nil
            change(comment)
            storeSoon(after: 0)
        }
    }

    /// Puts what this person typed over what stands there now, and saves it.
    public func keepMine(_ comment: Comment) async {
        let place = Place.comment(comment.comment)
        if isElsewhere(place), let theirs = waiting(place) { own[place, default: []].insert(theirs) }
        edits[comment.comment]?.over = comment.body ?? ""
        edits[comment.comment]?.observed = comment.versions
        await save(comment)
    }

    /// Saves a changed comment as it stands now, but never over something its author didn't see.
    public func save(_ comment: Comment) async {
        guard let edit = edits[comment.comment] else { return }
        await turns.take { await self.put(edit.text, in: comment.comment, of: edit.id) }
    }

    /// `stretch` is the one in which they pressed Save.
    private func put(_ typed: String, in id: String, of stretch: String, last: Bool = false) async {
        guard edits[id]?.id == stretch, let detail, let comment = comments.first(where: { $0.comment == id }) else { return }
        let text = plain(sendable(typed))
        guard !text.isEmpty else { return workspace.show("A comment can't be empty. Delete it instead.") }
        // If its answer gets lost, the engine has the text, and what was to be saved.
        if edits[id]?.asked.last != text { edits[id]?.asked.append(text) }
        saved[id] = text
        try? await write(.comment(id))
        guard let edit = edits[id], edit.id == stretch, latest(comment) == nil else { return }
        guard comment.versions != nil || text != comment.body else {
            changed(to: typed, in: id, of: stretch)
            return scheduleCheckpoint()
        }
        var params: [String: Value] = ["body": .string(text)]
        if comment.versions != nil { params["observed"] = .object(["content": .string(edit.observed ?? "")]) }
        switch await ask("comment.update", comment, params, detail, summary: "Edit a comment on \(detail.key)") {
        case .saved:
            changed(to: typed, in: id, of: stretch)
            await refresh()
        case .failed(let error as Failure) where error.kind == .stale && !last:
            // Something else changed on the issue, or the comment itself. Then they choose.
            await refresh()
            await put(typed, in: id, of: stretch, last: true)
        case .failed(let error):
            edits[id]?.asked.removeAll { $0 == text }
            workspace.show((error as? Failure)?.kind == .invalid ? refusal(of: text, at: .comment(id)) : Words.failure(error))
        case .uncertain: break
        }
    }

    /// The comment says that by now. What was typed meanwhile goes on from there.
    private func changed(to typed: String, in id: String, of stretch: String) {
        guard var edit = edits[id], edit.id == stretch else { return }
        edit.rebase(from: plain(sendable(typed)))
        edits[id] = edit.text == typed ? nil : edit
    }

    private func ask(_ method: String, _ comment: Comment, _ extra: [String: Value], _ detail: IssueDetail,
                     summary: String) async -> WorkspaceModel.WriteOutcome {
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(comment.revision),
                                   "comment": .string(comment.comment), "issueRevision": .string(detail.revision)]
            .merging(extra) { new, _ in new }, op: op)
        return await workspace.send(method, params, op: op, summary: summary, issue: id)
    }

    // MARK: What the discussion says by now

    /// Compares what is typed here with the comments that are there.
    func compare(_ found: Paged<Comment>) {
        comments = found.items
        // No index on an ordinary refresh. When recovering several edits, use
        // just this bounded page and preserve the first occurrence across pages.
        let notes = foundNotes ? [] : kept?.draft?.notes ?? []
        guard replyID != nil || !edits.isEmpty || !notes.isEmpty else {
            if kept != nil { foundNotes = true }
            return scheduleCheckpoint()
        }
        let byID = Dictionary(comments.lazy.map { ($0.comment, $0) }, uniquingKeysWith: { first, _ in first })
        while let id = replyID, let there = byID[id] { posted(there.body ?? "") }
        var orphans: [DraftNote] = []
        for (id, edit) in edits {
            let comment = byID[id]
            if let comment, comment.life == "live", let body = comment.body {
                edits[id] = reconcile(edit, from: comment, body)
            } else if comment != nil || !found.partial {
                edits[id] = nil
                if edit.text != edit.over { orphans.append(DraftNote(comment: id, text: edit.text)) }
            }
        }
        if !foundNotes, kept != nil {
            foundNotes = true
            orphans += takeOver(notes, byID: byID, partial: found.partial)
        }
        if !orphans.isEmpty {
            // The comment they were changing is gone. What they typed isn't.
            write(on: orphans.map { DraftNote(comment: following($0.comment), text: $0.text) })
            workspace.show("A comment you were changing was deleted. Your text is in the reply.")
        }
        scheduleCheckpoint()
    }

    /// How the change of a comment goes on from what that says by now. Nil once it says the same.
    private func reconcile(_ edit: CommentEdit, from comment: Comment, _ body: String) -> CommentEdit? {
        var next = edit
        if !edit.isChanged {
            (next.text, next.over, next.observed) = (body, body, comment.versions)
        } else if comment.versions == nil {
            if body == plain(sendable(edit.text)) { return nil }
            // It was their own save that got there, even if its answer never arrived.
            if edit.asked.contains(body) || saved[comment.comment] == body { next.rebase(from: body) }
        }
        return next
    }

    /// Shows replies and changed comments that wait in the engine: from before Formola
    /// stopped or their tab closed, or from another running copy. Returns what was meant for
    /// comments that are gone.
    private func takeOver(_ notes: [DraftNote], byID: [String: Comment], partial: Bool) -> [DraftNote] {
        var (replies, orphans): ([DraftNote], [DraftNote]) = ([], [])
        // What was left of a text has a name of its own by then. The engine can have both, when
        // Formola stopped before it let go of the first one.
        let pending = Set(notes.map(\.comment))
        for note in notes where self.note(note.comment) == nil && !isDropped(.comment(note.comment)) {
            let comment = byID[note.comment]
            // Nobody can say yet what became of a comment this list doesn't reach.
            if note.over != nil, comment == nil, partial { continue }
            own[.comment(note.comment)] = [note.text]
            if let over = note.over {
                let edit = CommentEdit(text: note.text, over: over, observed: note.observed,
                                       asked: note.asked.map { [$0] } ?? [], isFound: true)
                if let comment, comment.life == "live", let body = comment.body {
                    edits[note.comment] = reconcile(edit, from: comment, body)
                } else if !pending.contains(following(note.comment)) { orphans.append(note) }
            } else if let left = unsentPart(of: note, byID: byID), left == note || !pending.contains(left.comment) { replies.append(left) }
        }
        let isAlone = isBlank(reply) && replies.count == 1
        write(on: replies)
        replyIsFound = isAlone && notes.contains(replies[0])
        return orphans
    }

    /// What of a reply isn't there yet. It can have got there before Formola stopped, all of it
    /// or up to a point.
    private func unsentPart(of note: DraftNote, byID: [String: Comment]) -> DraftNote? {
        var (id, text) = (note.comment, note.text)
        while let there = byID[id] {
            (id, text) = (following(id), rest(of: text, after: there.body ?? ""))
        }
        return isBlank(text) ? nil : DraftNote(comment: id, text: text)
    }

    /// Adds texts to the reply. What someone types there right now, or is sending, stays where
    /// it is.
    private func write(on notes: [DraftNote]) {
        guard let first = notes.first else { return }
        let texts = notes.map(\.text)
        if isBlank(reply) { replyID = first.comment }
        reply = (isBlank(reply) ? texts : [reply] + texts).joined(separator: "\n\n")
    }

    // MARK: Comments that are there

    public func delete(_ comment: Comment) async {
        guard let detail else { return }
        switch await ask("comment.delete", comment, [:], detail, summary: "Delete a comment on \(detail.key)") {
        case .saved(let receipt):
            await refresh()
            workspace.offer("Comment deleted", undo: .restoreComment(issue: id, comment: comment.comment,
                                                                     revision: receipt.commentRevision ?? receipt.revision))
        case .failed(let error): workspace.show(Words.failure(error))
        case .uncertain: break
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
        case .failed(let error): workspace.show(Words.failure(error))
        case .uncertain: break
        }
    }

    /// Adds or removes this person's +1 on a comment.
    public func react(_ comment: Comment) async {
        guard let detail, let me = workspace.me else { return }
        let on = !comment.plusOne.contains(me.person)
        switch await ask("comment.react", comment, ["plusOne": .bool(on)], detail, summary: on ? "+1 on a comment" : "Remove +1") {
        case .saved: await refresh()
        case .failed(let error): workspace.show(Words.failure(error))
        case .uncertain: break
        }
    }
}

extension Comment {
    /// Which versions of its text stand side by side, as a digest. Nil while there is one.
    var versions: String? { conflicts.contains("content") ? observed?["content"] ?? "" : nil }
}

/// A comment as it is sent: without empty lines around it, and with the first line as far in
/// as its writer put it.
func sendable(_ text: String) -> String {
    let text = withoutEmptyStart(Substring(text))
    return String(text[..<(text.lastIndex { !$0.isWhitespace }.map(text.index(after:)) ?? text.startIndex)])
}

/// What is left of a text once the first part of it is sent. All of it if it says something
/// else by now.
func rest(of text: String, after sent: String) -> String {
    let (whole, sent) = (withoutEmptyStart(Substring(plain(text))), plain(sent))
    guard whole.hasPrefix(sent) else { return text }
    return String(withoutEmptyStart(whole.dropFirst(sent.count).drop { $0 == " " || $0 == "\t" }))
}

private func withoutEmptyStart(_ text: Substring) -> Substring {
    var text = text
    while let end = text.firstIndex(where: \.isNewline), text[..<end].allSatisfy(\.isWhitespace) {
        text = text[text.index(after: end)...]
    }
    return text.allSatisfy(\.isWhitespace) ? "" : text
}
