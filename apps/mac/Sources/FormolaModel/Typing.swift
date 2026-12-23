import Foundation
import FormolaProcess

/// Where text is typed on an issue. A comment has an identity of its own before it is sent.
enum Place: Hashable {
    case field(DraftField), comment(String)
}

/// One stretch of typing in the title or the description.
struct Typing {
    /// Tells it from the next one, after an Escape or once it goes on from something else.
    private(set) var id = newID()
    /// What stood there when it began.
    var seen: DraftSeen { didSet { (id, told) = (newID(), false) } }
    /// The engine knows that of the text it has.
    var told = false
    /// An input method is still putting letters together.
    var composing = false
    /// When the last letter came. A text that was found in the engine has none.
    var at: UInt64 = 0
    /// What they chose here where several versions competed. The field can say it by now,
    /// although no answer came.
    var chosen: String?
}

/// The main actor can receive replies out of order. Timestamp them on the serial queue.
struct DraftReply: Sendable {
    let checkpoint: DraftCheckpoint
    let receivedAt: UInt64
}

/// The engine gets every letter soon and keeps it through a crash, a change from another
/// device or a lost answer. Only saving it may have to wait. What this window has and what
/// the engine last said about it are the whole state. Everything else follows from them.
extension IssueDocument {
    // MARK: How the text stands

    public var saveState: SaveState {
        if isSaving { return .saving }
        if lost { return .uncertain }
        if !staleFields.isEmpty { return .stale }
        if !trouble.isEmpty {
            // Field priority and comment identity are stable across translations.
            if let message = trouble[.field(.title)] ?? trouble[.field(.body)] { return .failed(message) }
            let first = trouble.keys.lazy.compactMap { if case .comment(let id) = $0 { id } else { nil } }.min()
            if let first, let message = trouble[.comment(first)] { return .failed(message) }
        }
        return typing.isEmpty ? .saved : .unsaved
    }

    /// The title or the description has text that isn't saved.
    public var hasUnsavedWork: Bool { !typing.isEmpty || isSaving || lost }

    /// Some of what was typed here is only in this window.
    public var hasLooseText: Bool { places.contains { isLoose($0) } }

    /// Fields where something else stands by now than their writer saw. They choose, as soon
    /// as this window can show them what it is.
    public var staleFields: Set<DraftField> {
        Set(typing.keys.filter { isElsewhere(.field($0)) || isOvertaken($0) && !unread.contains($0) })
    }

    /// The engine says that something else was saved there meanwhile.
    private func isOvertaken(_ field: DraftField) -> Bool {
        typing[field]?.told == true && kept?.draft?.stale.contains(field) == true
    }

    /// What stands in a field by now, for whoever has to choose.
    public func latest(_ field: DraftField) -> String {
        isElsewhere(.field(field)) ? waiting(.field(field)) ?? "" : shown(field).text
    }

    private var places: [Place] {
        DraftField.allCases.filter { typing[$0] != nil }.map(Place.field)
            + ([replyID].compactMap { $0 } + edits.keys).map(Place.comment)
    }

    /// What this window has at a place that isn't saved or sent.
    func typed(_ place: Place) -> String? {
        switch place {
        case .field(let field): typing[field] == nil ? nil : text(field)
        case .comment(let comment): note(comment)?.text
        }
    }

    /// What the engine has there.
    func waiting(_ place: Place) -> String? {
        guard let draft = kept?.draft else { return nil }
        switch place {
        case .field(let field): return draft.unsaved.contains(field) ? (field == .title ? draft.title : draft.body) : nil
        case .comment(let comment): return draft.notes.first { $0.comment == comment }?.text
        }
    }

    private func isOwn(_ text: String, at place: Place) -> Bool { own[place]?.contains(text) == true }

    /// Another running copy of Formola has a different text there. Nobody replaces it unseen.
    func isElsewhere(_ place: Place) -> Bool {
        guard let typed = typed(place), let waiting = waiting(place) else { return false }
        return typed != waiting && !isOwn(waiting, at: place)
    }

    /// This window let go of it, and the engine still has it.
    func isDropped(_ place: Place) -> Bool {
        typed(place) == nil && waiting(place).map { isOwn($0, at: place) } == true
    }

    private func isLoose(_ place: Place) -> Bool {
        switch place {
        case .field(let field):
            guard let typed = typing[field] else { return false }
            return !typed.told || waiting(place) != text(field)
                || !typed.composing && kept?.draft?.composing.contains(field) == true
        case .comment(let comment):
            guard let note = note(comment) else { return false }
            return kept?.draft?.notes.contains(note) != true
        }
    }

    private func text(_ field: DraftField) -> String { field == .title ? title : body }

    private func set(_ field: DraftField, to text: String) {
        if field == .title { title = text } else { body = text }
    }

    /// What is stored in a field, as this window shows it to whoever isn't typing there.
    private func shown(_ field: DraftField) -> DraftSeen {
        DraftSeen((field == .title ? detail?.title : detail?.body) ?? "", observed: detail?.observed?[field.rawValue])
    }

    // MARK: Typing

    /// Takes in what someone types in the title or the description. A pause of two seconds
    /// saves it, except while an input method is still putting letters together.
    public func edit(_ field: DraftField, composing: Bool = false) {
        guard workspace.canWrite else { return }
        let begins = typing[field] == nil
        if begins { typing[field] = Typing(seen: shown(field)) }
        typing[field]?.composing = composing
        typing[field]?.at = nowMilliseconds()
        trouble[.field(field)] = nil
        if session == nil { session = newID() }
        storeSoon(after: begins ? 0 : 250)
        saveSoon(field)
    }

    /// The first letters go to the engine at once, the rest when their writer rests a moment.
    func storeSoon(after milliseconds: Int) {
        storing?.cancel()
        storing = Task { [weak self] in
            if milliseconds > 0 {
                try? await Task.sleep(for: .milliseconds(milliseconds))
                guard !Task.isCancelled else { return }
            }
            await self?.store()
        }
    }

    /// The engine takes a save by itself two seconds after the last letter.
    private func saveSoon(_ field: DraftField) {
        rest(field)
        guard typing[field]?.composing == false else { return }
        pausing[field] = Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(2100))
            guard !Task.isCancelled else { return }
            await self?.commit(field, .pause)
        }
    }

    private func rest(_ field: DraftField) { pausing.removeValue(forKey: field)?.cancel() }

    /// Whatever waits here goes on like something just typed. Text that was only found here
    /// waits for its writer, except where they were told it gets saved.
    func resumeAutosave(promised: Bool = false) {
        scheduleCheckpoint()
        for (field, typed) in typing where promised || typed.at > 0 { saveSoon(field) }
    }

    /// The engine gets whatever it has differently from this window.
    func scheduleCheckpoint() {
        if hasLooseText || own.keys.contains(where: { typed($0) == nil }) { storeSoon(after: 0) }
    }

    /// Shows what is stored wherever nobody types. Typing ends where that is the very text.
    func showStored() {
        guard detail != nil else { return }
        for field in DraftField.allCases {
            let stored = shown(field)
            if plain(text(field)) == stored.text { end(field) }
            guard let typed = typing[field] else {
                set(field, to: stored.text)
                continue
            }
            // What they typed since they chose goes on from their own choice.
            if typed.chosen == stored.text, detail?.conflicts.contains(.string(field.rawValue)) == false {
                typing[field]?.seen = stored
                typing[field]?.chosen = nil
            }
        }
    }

    private func end(_ field: DraftField) {
        rest(field)
        typing[field] = nil
        trouble[.field(field)] = nil
    }

    /// Forgets what was typed in a field, and shows the stored text again.
    private func drop(_ field: DraftField) {
        end(field)
        if detail != nil { set(field, to: shown(field).text) }
    }

    /// Shows text that waits in the engine: from before Formola stopped, or from another
    /// running copy. Its writer saves it or drops it.
    func takeOver() {
        for field in DraftField.allCases where typing[field] == nil && !isDropped(.field(field)) {
            waiting(.field(field)).map { takeOver($0, in: field) }
        }
    }

    private func takeOver(_ text: String, in field: DraftField) {
        typing[field] = Typing(seen: shown(field), told: true)
        own[.field(field)] = [text]
        set(field, to: text)
    }

    // MARK: What the engine has

    /// Asks the engine about the text, or tells it something new.
    func requestDraft(_ ask: @escaping @Sendable (Session) throws -> DraftCheckpoint) async throws -> DraftReply {
        try await engine.run { DraftReply(checkpoint: try ask($0), receivedAt: DispatchTime.now().uptimeNanoseconds) }
    }

    /// Never let a late reply replace a newer checkpoint.
    func adopt(_ response: DraftReply) {
        guard response.receivedAt > lastDraftReplyAt else { return }
        lastDraftReplyAt = response.receivedAt
        adopt(response.checkpoint)
    }

    /// Compare the checkpoint with the edits owned by this window.
    func adopt(_ checkpoint: DraftCheckpoint) {
        let known = DraftField.allCases.filter(isOvertaken)
        kept = checkpoint
        let stale = checkpoint.draft?.stale ?? []
        unread = unread.union(stale.filter { !known.contains($0) }).intersection(stale)
        lost = false
        for (place, texts) in own {
            let waiting = waiting(place)
            if waiting == nil { own[place] = nil }
            switch place {
            case .field(let field) where waiting == nil: released(field, texts)
            // Nobody typed it in this window, so it goes on with whoever does.
            case .field(let field) where typing[field]?.at == 0 && !texts.contains(waiting ?? ""): takeOver(waiting ?? "", in: field)
            case .comment(let comment) where waiting.map(texts.contains) != true: follow(comment, to: waiting)
            default: break
            }
        }
    }

    /// Shows what another running copy made of the text of a comment that was only found here.
    /// Nil once it was sent, saved or dropped there.
    private func follow(_ comment: String, to text: String?) {
        if comment == replyID, replyIsFound {
            reply = text ?? ""
            (replyID, replyIsFound) = (text == nil ? nil : comment, text != nil)
        } else if edits[comment]?.isFound == true {
            if let text { edits[comment]?.text = text } else { edits[comment] = nil }
        } else { return }
        if let text { own[.comment(comment)] = [text] }
    }

    /// The engine let go of these texts of a field. Letters typed since go on from the one
    /// that was saved. If another running copy dropped them, they go on from the same as before.
    private func released(_ field: DraftField, _ texts: Set<String>) {
        guard let typed = typing[field] else { return }
        let stands = kept?.draft.map { field == .title ? $0.title : $0.body } ?? shown(field).text
        if texts.contains(where: { plain($0) == stands }) {
            typing[field]?.seen = DraftSeen(stands)
        } else if typed.at == 0 {
            drop(field)
        } else { typing[field]?.told = false }
    }

    /// Asks where the text stands. That also settles a save whose answer was lost.
    private func reread() async throws {
        let issue = id
        adopt(try await requestDraft { try $0.settledDraft(issue: issue) })
    }

    /// Some text was only found here. It belongs to another running copy as much as to this
    /// one, and it goes on with whoever types, sends or saves it there.
    private var follows: Bool {
        typing.values.contains { $0.at == 0 } || replyIsFound || edits.values.contains(where: \.isFound)
    }

    /// What the engine has by now of text that was only found here. While something typed here
    /// is on its way there, the answer to that is the later response.
    func readSharedDraft(at revision: String) async -> DraftReply? {
        // An arrival can change the observed versions during active editing,
        // before any pause. Ask Rust about that checkpoint on this revision.
        let advanced = !typing.isEmpty && kept?.draft.map { $0.base != revision } == true
        guard follows || advanced else { return nil }
        let issue = id
        let response = try? await requestDraft { try $0.settledDraft(issue: issue) }
        return isTelling ? nil : response
    }

    /// Asks again what became of a save whose answer was lost.
    func settle() async {
        guard lost else { return }
        await turns.take {
            try? await self.reread()
            self.showStored()
            await self.look()
        }
    }

    /// Reads what stands by now where something else was saved, for whoever has to choose.
    private func look() async {
        if !unread.isEmpty { await refresh() }
    }

    /// Nothing may be unclear about an earlier save before anything else happens to the text.
    private func clear() async throws {
        guard lost || kept?.draft?.pending != nil else { return }
        try await reread()
        await refresh()
    }

    /// Sends one command. Another running copy or a lost answer can have moved the text on.
    /// Then `command` says what is still to be done, if anything is.
    private func tell(_ command: (String?) -> DraftAction?) async throws {
        let issue = id
        isTelling = true
        defer { isTelling = false }
        for last in [false, true] {
            guard let next = command(kept?.generation) else { return }
            do {
                return adopt(try await requestDraft { try $0.draft(issue: issue, next) })
            } catch let failure as Failure where failure.code == "stale" && !last {
                try await reread()
            }
        }
    }

    /// Gives the engine what is typed at one place. It takes any text, whatever happened to
    /// the issue meanwhile.
    func write(_ place: Place) async throws {
        guard isLoose(place) else { return }
        switch place {
        case .field(let field): try await write(field)
        case .comment(let comment): try await write(comment)
        }
    }

    private func write(_ field: DraftField) async throws {
        guard detail != nil, let stretch = typing[field]?.id else { return }
        let place = Place.field(field)
        var sent: String?
        try await tell { generation in
            guard let typed = self.typing[field], !self.isElsewhere(place) else { return nil }
            let text = self.text(field)
            sent = text
            self.own[place, default: []].insert(text)
            return .input(generation: generation, over: typed.told ? nil : typed.seen, field: field, text: text,
                          composing: typed.composing, editedAt: typed.at, session: self.session)
        }
        if let sent, waiting(place) == sent {
            own[place] = [sent]
            if typing[field]?.id == stretch { typing[field]?.told = true }
        }
    }

    private func write(_ comment: String) async throws {
        let place = Place.comment(comment)
        try await tell { generation in
            guard let note = self.note(comment), !self.isElsewhere(place) else { return nil }
            self.own[place, default: []].insert(note.text)
            return .note(generation: generation, note)
        }
        if let text = waiting(place), isOwn(text, at: place) { own[place] = [text] }
        // Another running copy goes on with this very reply, so here it is one of its own.
        if comment == replyID, isElsewhere(place) {
            let next = newID()
            (replyID, own[place]) = (next, nil)
            try await write(.comment(next))
        }
    }

    /// Takes what this window let go of out of the engine too.
    private func forget(_ place: Place) async throws {
        try await clear()
        try await tell { generation in
            guard let generation, self.isDropped(place) else { return nil }
            return switch place {
            case .field(let field): .escape(generation: generation, field: field)
            case .comment(let comment): .drop(generation: generation, comment: comment)
            }
        }
        if typed(place) == nil { own[place] = nil }
    }

    /// Hands the engine every letter typed here, without saving any of it. False when only
    /// this window has some of it even then.
    @discardableResult
    func store() async -> Bool {
        guard !isClosed, hasLooseText || own.keys.contains(where: { typed($0) == nil }) else { return true }
        return await turns.take {
            // A text that moved is in its new place before it goes from the old one. While one
            // place is stored, there can be news about another.
            for _ in 0..<2 where self.hasLooseText {
                for place in self.places { await self.attempt(place) { try await self.write(place) } }
            }
            for place in self.own.keys where self.typed(place) == nil {
                await self.attempt(place) { try await self.forget(place) }
            }
            return !self.hasLooseText
        }
    }

    private func attempt(_ place: Place, _ work: () async throws -> Void) async {
        let engine = engine
        do {
            try await work()
            trouble[place] = nil
        } catch { await failed(error, at: place, with: engine) }
        await look()
    }

    /// Whatever went wrong, the text stays in this window, and the engine has what got there.
    private func failed(_ error: Error, at place: Place, with engine: Engine) async {
        let failure = error as? Failure
        var unknown = failure?.outcome == "unknown"
        if case ProcessFailure.unknown = error { unknown = true }
        if unknown {
            lost = true
            return workspace.stopped(engine)
        }
        if typed(place) != nil { trouble[place] = reason(error, at: place) }
        if case ProcessFailure.unavailable = error { return workspace.stopped(engine) }
        // It certainly didn't happen. The engine says what it has of the text now.
        try? await reread()
        // Something else had it for a moment.
        guard failure?.code == "busy" else { return }
        storeSoon(after: 2100)
        if case .field(let field) = place, typing[field] != nil { saveSoon(field) }
    }

    private func reason(_ error: Error, at place: Place) -> String {
        var refused = ["invalid", "limit"].contains((error as? Failure)?.code)
        if case ProcessFailure.invalid = error { refused = true }
        guard refused else { return Words.failure(error) }
        // Everything typed on an issue shares one entry in the engine.
        let text = typed(place) ?? ""
        if (error as? Failure)?.code == "limit", reply.utf8.count > text.utf8.count, place != replyID.map(Place.comment) { return Words.crowded }
        return refusal(of: text, at: place)
    }

    /// Why the engine doesn't take a text. It only says that it doesn't, and nobody sees the
    /// characters that can be the reason.
    func refusal(of text: String, at place: Place) -> String {
        if place == .field(.title), isBlank(text) { return Words.blankTitle }
        guard text != pasted(text, oneLine: place == .field(.title)) else { return Words.refusedText }
        return place == .field(.title) ? Words.refusedTitle : Words.refusedCharacters
    }

    // MARK: Saving

    /// Saves a field when its writer leaves it, presses Return in the title, pauses or closes.
    public func commit(_ field: DraftField, _ trigger: DraftTrigger) async {
        guard !isClosed else { return }
        await turns.take {
            await self.attempt(.field(field)) {
                do { try await self.save(field, trigger) } catch let failure as Failure where failure.code == "limit" {
                    // Everything typed on an issue shares one entry. Another text can be shorter by now.
                    for other in self.places where other != .field(field) { try await self.write(other) }
                    try await self.save(field, trigger)
                }
            }
        }
    }

    private func save(_ field: DraftField, _ trigger: DraftTrigger) async throws {
        // What is saved now still belongs to this stretch of typing. The next one is new.
        defer { if trigger == .blur || trigger == .close { session = nil } }
        // Letters typed since a pause have a pause of their own to come.
        if trigger != .pause { rest(field) }
        // Leaving a field ends what an input method began there, and so does Return.
        if trigger == .blur || trigger == .enter { typing[field]?.composing = false }
        let place = Place.field(field)
        for last in [false, false, true] {
            // Whatever becomes of saving it, the engine has every letter first.
            try await clear()
            try await write(place)
            guard typing[field] != nil, let text = waiting(place), !isElsewhere(place),
                  let generation = kept?.generation else { return }
            isSaving = true
            defer { isSaving = false }
            let issue = id
            do {
                adopt(try await requestDraft {
                    try $0.commitDraft(issue: issue, generation: generation, field: field, trigger: trigger, now: nowMilliseconds())
                })
                await refresh()
                workspace.signal()
                // Another running copy was still saving. Its answer comes first.
                if kept?.draft?.pending == nil { return }
            } catch let failure as Failure where failure.outcome == "unchanged" && ["stale", "conflict", "absent"].contains(failure.code) {
                let conflict = conflicts.first { $0.field == field.rawValue }
                try await reread()
                // Something changed just now. The engine knows whether it matters to this text.
                if failure.code == "stale", !last { continue }
                if failure.code == "conflict", trigger != .pause, !isElsewhere(place), !isOvertaken(field), let conflict {
                    // Several versions stand there, and the writer saw them. Text written over
                    // them settles it, but never because someone paused while typing.
                    _ = try await choose(conflict, field, text, over: text)
                    return
                }
                await refresh()
                // In Trash it waits until the issue is back.
                if failure.code == "stale" || failure.code == "absent" && !isInTrash { throw failure }
                return
            }
        }
    }

    /// Keeps `value` in a field that can also be typed in, on every device. What was typed
    /// there before gives way once that is saved. What is typed meanwhile goes on from it.
    func settle(_ conflict: Conflict, in field: DraftField, with value: String) async -> Bool {
        let typed = text(field)
        return await turns.take {
            var done = false
            await self.attempt(.field(field)) { done = try await self.choose(conflict, field, value, over: typed) }
            return done
        }
    }

    private func choose(_ conflict: Conflict, _ field: DraftField, _ value: String, over typed: String) async throws -> Bool {
        rest(field)
        isSaving = true
        defer { isSaving = false }
        typing[field]?.chosen = plain(value)
        let done = await decide(conflict, .string(value))
        if done {
            typing[field]?.seen = DraftSeen(value)
            await refresh()
            if text(field) == typed { drop(field) }
        }
        resumeAutosave()
        return done
    }

    /// Escape shows the stored text again, at once. Letters typed after it begin anew.
    public func escape(_ field: DraftField) async {
        guard typing[field] != nil else { return }
        drop(field)
        await store()
    }

    /// Puts my text over what this window shows as the latest, and saves it. The engine asks
    /// again if that isn't the latest any more.
    public func keepDraft() async {
        for field in staleFields {
            let place = Place.field(field)
            if isElsewhere(place), let theirs = waiting(place) {
                own[place, default: []].insert(theirs)
                typing[field]?.told = false
            } else { typing[field]?.seen = shown(field) }
        }
        for field in DraftField.allCases { await commit(field, .blur) }
    }

    /// Drops my text wherever something else stands by now, and shows that.
    public func useLatest() async {
        for field in staleFields {
            if isElsewhere(.field(field)), let theirs = waiting(.field(field)) {
                takeOver(theirs, in: field)
            } else { drop(field) }
        }
        await store()
        await refresh()
        resumeAutosave()
    }

    /// Closing and quitting follow the same rule as leaving a field. False when something
    /// still waits for its writer, or when only this window has it.
    @discardableResult
    public func finish() async -> Bool {
        for field in DraftField.allCases { await commit(field, .close) }
        await store()
        // Nothing waits any more, so the engine needn't keep a copy of the text.
        await turns.take {
            guard self.typing.isEmpty, self.kept?.draft?.settled == true, let generation = self.kept?.generation else { return }
            let issue = self.id
            if let left = try? await self.requestDraft({ try $0.draft(issue: issue, .discard(generation: generation)) }) {
                self.adopt(left)
            }
        }
        return !hasUnsavedWork && !hasLooseText
    }
}

/// Text as the engine stores it.
func plain(_ text: String) -> String {
    text.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n")
}

func isBlank(_ text: String) -> Bool { trimmed(text).isEmpty }

func trimmed(_ text: String) -> String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

/// Text from elsewhere as a field can keep it. The characters nobody sees that come along, such
/// as the colors of a terminal, would keep all of it from being saved. A title is one line.
public func pasted(_ text: String, oneLine: Bool) -> String {
    let kept = String(String.UnicodeScalarView(plain(text).unicodeScalars.compactMap { one in
        if one == "\u{85}" { return "\n" }
        return one.properties.generalCategory == .control && one != "\n" && one != "\t" ? nil : one
    }))
    guard oneLine else { return kept }
    return kept.split { $0.isNewline || $0 == "\t" }.joined(separator: " ")
}
