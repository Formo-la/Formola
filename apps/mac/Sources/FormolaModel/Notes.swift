import Foundation
import FormolaProcess

/// An own comment while its author changes it.
public struct CommentEdit: Equatable, Sendable {
    public internal(set) var text: String
    /// What it said when they began, and which versions of it they saw if some compete.
    var over: String
    var observed: String?
}

/// The discussion and what someone writes for it. A reply waits in the engine like any other
/// text, under the identity its comment will have. So it outlives its tab, and sending it a
/// second time after a lost answer never posts it twice.
extension IssueDocument {
    /// The text that waits for one comment. Nothing waits while it says the same as before.
    func note(_ comment: String) -> DraftNote? {
        if comment == replyID { return isBlank(reply) ? nil : DraftNote(comment: comment, text: reply) }
        guard let edit = edits[comment], edit.text != edit.over else { return nil }
        return DraftNote(comment: comment, text: edit.text, over: edit.over)
    }

    // MARK: Replying

    /// The first letter of a reply chooses the comment it will be.
    func replied(after earlier: String) {
        if replyID == nil, !reply.isEmpty { replyID = newID() }
        if let replyID { trouble[.comment(replyID)] = nil }
        storeSoon(after: earlier.isEmpty ? 0 : 250)
    }

    /// Sends the reply as it stands now. It stays in its field until it is there, and what is
    /// typed meanwhile is the next one.
    public func send() async {
        let (text, comment) = (trimmed(reply), replyID)
        guard detail != nil, !text.isEmpty, !sending else { return }
        sending = true
        defer { sending = false }
        // An earlier try can turn out to have worked. Then only the rest is left.
        await turns.take { await self.post(comment == self.replyID ? text : trimmed(self.reply)) }
    }

    private func post(_ text: String, last: Bool = false) async {
        guard let waiting = replyID, !isBlank(reply) else { return }
        // If its answer gets lost, this says which comment it is. That is a new one from here on
        // if another running copy goes on with this very reply.
        try? await write(.comment(waiting))
        guard let detail, let comment = replyID else { return }
        let op = newID()
        let params = engine.write(["issue": .string(id), "expected": .string(detail.revision),
                                   "comment": .string(comment), "body": .string(text)], op: op)
        switch await workspace.send("comment.create", params, op: op, summary: "Comment on \(detail.key)", issue: id) {
        case .saved:
            if replyID == comment { posted(text) }
            await refresh()
        case .failed(Words.stale) where !last:
            // Something else changed on the issue. A comment goes with any of it.
            await refresh()
            await post(text, last: true)
        case .failed(Words.needsReview):
            // This very comment is there already, with this text or an earlier one.
            await refresh()
            guard replyID == comment else { return }
            replyID = newID()
            workspace.show("Part of this may be there already. Look before you send it again.")
        case .failed(let message): workspace.show(message == Words.refusedValue ? Words.refusedText : message)
        case .uncertain: break
        }
    }

    /// The reply is there. What was typed after it is the next one.
    private func posted(_ text: String) {
        reply = remainder(of: reply, after: text)
        replyID = reply.isEmpty ? nil : newID()
    }

    /// All of it if it says something else by now.
    private func remainder(of reply: String, after sent: String) -> String {
        let whole = plain(reply).drop(while: \.isWhitespace)
        return whole.hasPrefix(plain(sent)) ? trimmed(String(whole.dropFirst(plain(sent).count))) : reply
    }

    // MARK: Changing a comment

    /// Only the author can edit or delete a comment; the engine refuses anyone else.
    public func mine(_ comment: Comment) -> Bool { comment.author == workspace.me?.person }

    public func change(_ comment: Comment) {
        guard workspace.canWrite, mine(comment), edits[comment.comment] == nil, let body = comment.body else { return }
        edits[comment.comment] = CommentEdit(text: body, over: body, observed: comment.observed?["content"])
    }

    public func type(_ text: String, in comment: Comment) {
        guard let earlier = edits[comment.comment], earlier.text != text else { return }
        edits[comment.comment]?.text = text
        trouble[.comment(comment.comment)] = nil
        storeSoon(after: earlier.text == earlier.over ? 0 : 250)
    }

    /// Forgets what was typed there.
    public func cancel(_ comment: Comment) {
        edits[comment.comment] = nil
        trouble[.comment(comment.comment)] = nil
        storeSoon(after: 0)
    }

    /// What an own comment says by now, if its author saw something else when they began to
    /// change it. They choose.
    public func latest(_ comment: Comment) -> String? {
        guard let edit = edits[comment.comment] else { return nil }
        let place = Place.comment(comment.comment)
        if isElsewhere(place) { return waiting(place) }
        let same = comment.conflicts.contains("content")
            ? edit.observed == comment.observed?["content"] : edit.over == comment.body
        return same ? nil : comment.body ?? ""
    }

    /// Goes on with what stands there now, and drops what this person typed.
    public func useLatest(_ comment: Comment) {
        let place = Place.comment(comment.comment)
        if isElsewhere(place), let theirs = waiting(place) {
            own[place] = [theirs]
            edits[comment.comment]?.text = theirs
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
        edits[comment.comment]?.observed = comment.observed?["content"]
        await save(comment)
    }

    /// Saves a changed comment as it stands now, but never over something its author didn't see.
    public func save(_ comment: Comment) async {
        guard let typed = edits[comment.comment]?.text else { return }
        await turns.take { await self.put(typed, in: comment.comment) }
    }

    private func put(_ typed: String, in id: String, last: Bool = false) async {
        guard let edit = edits[id], let detail, let comment = comments.first(where: { $0.comment == id }) else { return }
        // If its answer gets lost, the text is still there.
        try? await write(.comment(id))
        guard latest(comment) == nil else { return }
        let text = trimmed(typed)
        let disputed = comment.conflicts.contains("content")
        guard !text.isEmpty else { return workspace.show("A comment can't be empty. Delete it instead.") }
        guard disputed || plain(text) != comment.body else {
            changed(to: typed, in: id)
            return passOn()
        }
        var params: [String: Value] = ["body": .string(text)]
        if disputed { params["observed"] = .object(["content": .string(edit.observed ?? "")]) }
        switch await ask("comment.update", comment, params, detail, summary: "Edit a comment on \(detail.key)") {
        case .saved:
            changed(to: typed, in: id)
            await refresh()
        case .failed(Words.stale) where !last:
            // Something else changed on the issue, or the comment itself. Then they choose.
            await refresh()
            await put(typed, in: id, last: true)
        case .failed(let message): workspace.show(message == Words.refusedValue ? Words.refusedText : message)
        case .uncertain: break
        }
    }

    /// The comment says that by now. What was typed meanwhile goes on from there.
    private func changed(to typed: String, in id: String) {
        guard let edit = edits[id] else { return }
        edits[id] = edit.text == typed ? nil : CommentEdit(text: edit.text, over: plain(trimmed(typed)))
    }

    private func ask(_ method: String, _ comment: Comment, _ extra: [String: Value], _ detail: IssueDetail,
                     summary: String) async -> WorkspaceModel.Outcome {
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
        // A reply that is there was sent, even if its answer never arrived.
        if let sent = comments.first(where: { $0.comment == replyID }) { posted(sent.body ?? "") }
        var orphans: [String] = []
        for (id, edit) in edits {
            let comment = comments.first { $0.comment == id }
            if let comment, comment.life == "live", let body = comment.body {
                if edit.text == edit.over {
                    edits[id] = CommentEdit(text: body, over: body, observed: comment.observed?["content"])
                } else if body == plain(trimmed(edit.text)) { edits[id] = nil }
            } else if comment != nil || !found.partial {
                edits[id] = nil
                if edit.text != edit.over { orphans.append(edit.text) }
            }
        }
        if !foundNotes, let kept {
            foundNotes = true
            orphans += takeOver(kept.draft?.notes ?? [], partial: found.partial)
        }
        if !orphans.isEmpty {
            // The comment they were changing is gone. What they typed isn't.
            reply = (isBlank(reply) ? orphans : [reply] + orphans).joined(separator: "\n\n")
            workspace.show("A comment you were changing was deleted. Your text is in the reply.")
        }
        passOn()
    }

    /// Shows replies and changed comments that wait in the engine: from before Formola
    /// stopped or their tab closed, or from another running copy. Returns what was meant for
    /// comments that are gone.
    private func takeOver(_ notes: [DraftNote], partial: Bool) -> [String] {
        var (replies, orphans): ([String], [String]) = ([], [])
        for note in notes where self.note(note.comment) == nil && !isDropped(.comment(note.comment)) {
            let comment = comments.first { $0.comment == note.comment }
            // Nobody can say yet what became of a comment this list doesn't reach.
            if note.over != nil, comment == nil, partial { continue }
            own[.comment(note.comment)] = [note.text]
            guard let over = note.over else {
                // It can have got there before Formola stopped, all of it or up to a point.
                if comment == nil, replyID == nil { replyID = note.comment }
                let left = comment.map { remainder(of: note.text, after: $0.body ?? "") } ?? note.text
                if !left.isEmpty { replies.append(left) }
                continue
            }
            if comment?.body == plain(trimmed(note.text)) { continue }
            if comment?.life == "live" {
                edits[note.comment] = CommentEdit(text: note.text, over: over)
            } else { orphans.append(note.text) }
        }
        if !replies.isEmpty { reply = (isBlank(reply) ? replies : replies + [reply]).joined(separator: "\n\n") }
        return orphans
    }

    // MARK: Comments that are there

    public func delete(_ comment: Comment) async {
        guard let detail else { return }
        switch await ask("comment.delete", comment, [:], detail, summary: "Delete a comment on \(detail.key)") {
        case .saved(let receipt):
            await refresh()
            workspace.offer("Comment deleted", undo: .restoreComment(issue: id, comment: comment.comment,
                                                                     revision: receipt.commentRevision ?? receipt.revision))
        case .failed(let message): workspace.show(message)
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
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }

    /// Adds or removes this person's +1 on a comment.
    public func react(_ comment: Comment) async {
        guard let detail, let me = workspace.me else { return }
        let on = !comment.plusOne.contains(me.person)
        switch await ask("comment.react", comment, ["plusOne": .bool(on)], detail, summary: on ? "+1 on a comment" : "Remove +1") {
        case .saved: await refresh()
        case .failed(let message): workspace.show(message)
        case .uncertain: break
        }
    }
}
