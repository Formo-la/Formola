import Foundation
import Observation
import FormolaProcess

/// One thing this Mac does with a server: what is happening, and what it needs from the
/// person following it. No answer counts as no, and stopping ends it at the next safe point.
@MainActor @Observable
package final class SyncRun: Identifiable {
    package struct SavedKey: Equatable, Sendable {
        package let name: String
        /// The drive keeps no permissions, so whoever holds it can use the key.
        package let portable: Bool
    }

    package enum Question: Equatable, Sendable {
        /// Save the recovery key in a new file, then confirm it is somewhere safe.
        case saveKey(SavedKey?)
        /// Choose the file an earlier key was saved in.
        case findKey
        /// A single-use code from whoever runs the server.
        case ticket
        case words(SyncReview.Words)
        case admission(SyncReview.Admission)
        /// Who gets unsent edits after someone was added.
        case recipients([SyncStatus.Member], unsent: Int)
        case recovery(SyncReview.Recovery)
        case account(SyncReview.Account)
        /// Which signed-in place gives way when all are taken.
        case sessions([AccountSession])
    }

    /// What someone asked for. One refusal means different things in different places.
    package enum Purpose: Equatable, Sendable {
        /// By itself, with nobody to ask.
        case automatic
        /// A switch that shows its own result, such as pausing.
        case quiet
        /// Another device for someone who is here already. Nil for the person at this Mac.
        case device(for: String?)
        case turnOn, person(String), remove, recipients, finish, newKey, checkKey, updateKey, end
        case join, recover, signIn
    }

    package enum Answer: Sendable { case yes, file(URL), text(String) }
    package enum Outcome: Equatable { case done, failed(SyncFailure) }

    package let id = UUID()
    package private(set) var purpose: Purpose
    /// Someone follows this run and can answer. Others decline everything.
    package var attended: Bool { purpose != .automatic }
    package private(set) var step: SyncStep = .working
    /// An invitation was on screen, so what went wrong afterwards is about that one.
    package internal(set) var invited = false
    /// Presentation follows the route. Only the worker determines access.
    package enum Route: Sendable { case live, privateReply, invitation }
    package internal(set) var route = Route.live
    /// A recovery key is in a file of its own, wherever this run went from there and
    /// whether or not anyone said that it is somewhere safe.
    package internal(set) var savedKey = false
    /// Someone here said that the six words match.
    package private(set) var agreed = false
    /// It got done after all, but nobody waited for it. What arrived isn't open.
    package internal(set) var late = false
    /// When the invitation, code or comparison on screen ends.
    package private(set) var deadline: Date?
    package private(set) var question: Question?
    /// The question still waits. One answer each, however fast someone clicks.
    package private(set) var isAsking = false
    /// Why the last answer didn't do.
    package internal(set) var problem: SyncFailure?
    package private(set) var stopping = false
    /// Its window is closed, so how it ends is told elsewhere.
    package private(set) var isLeft = false
    /// Nobody waits for its last page, so it goes as soon as it is over.
    @ObservationIgnored var isDismissed = false
    package private(set) var outcome: Outcome?
    /// What this Mac held when it began.
    @ObservationIgnored var before: SyncStatus?
    /// The devices it is there to remove, and whether a new key goes with that.
    @ObservationIgnored var targets: [String] = []
    @ObservationIgnored var newKey = false
    /// The file of a key that waited here is gone, so nobody has to be told to delete it.
    @ObservationIgnored private(set) var lostKey = false
    /// What was said meanwhile about something else. By the end of this run it may be gone.
    @ObservationIgnored var asides: [String] = []
    /// What this Mac holds since the last thing this run did. Nil while there is no group.
    package internal(set) var status: SyncStatus?
    /// It failed, and this Mac can't read either what it holds now.
    package internal(set) var isUnclear = false
    /// It asked Formola's service and not a server of one's own.
    package internal(set) var hosted = false
    /// Where Formola's relay is, for a run whose key says only on the way which server it needs.
    @ObservationIgnored var relay: String?
    /// That service no longer accepts this Mac's sign-in, so nothing was done.
    package internal(set) var signedOut = false
    /// Who the person agreed to sign in as.
    package private(set) var account: SyncReview.Account?

    /// A selected key remains in memory only during the visible sign-in detour.
    @ObservationIgnored private(set) var selectedKey: URL?
    @ObservationIgnored var reopenKey: URL?

    @ObservationIgnored nonisolated let line: Line

    init(_ purpose: Purpose = .automatic) {
        self.purpose = purpose
        line = Line(attended: purpose != .automatic)
        line.run = self
    }

    package var isOver: Bool { outcome != nil }

    /// What was asked for is true by this Mac's own record. Then only the last answer got
    /// lost, whatever it would have said.
    var isMet: Bool {
        guard !isUnclear, let status, !status.checkpointPending else { return false }
        if purpose == .turnOn { return !status.retired && status.publishedGeneration > 0 }
        guard let before else { return false }
        // Someone already on the way in then is none of this run's.
        let known = before.everyone.map(\.device)
        return switch purpose {
        case .device, .person: status.members.contains { !known.contains($0.device) }
        case .remove: (hasNewKey || !newKey) && !status.members.contains { targets.contains($0.device) }
        case .newKey: hasNewKey
        // Every change that comes through brings a new copy, and one taken back brings none.
        case .finish: status.publishedGeneration > before.publishedGeneration
        case .end: status.retired
        default: false
        }
    }

    /// Another recovery key than before is in use now, and its file is there.
    var hasNewKey: Bool {
        guard let before, let status, !status.keyLost else { return false }
        return (status.keyVersion ?? 0) > (before.keyVersion ?? 0)
    }

    /// Who of those it was there to remove is out of the group now, even if an earlier run
    /// had got that done without hearing of it.
    var out: [SyncStatus.Member] {
        guard purpose == .remove, let before, let status else { return [] }
        return before.everyone.filter { member in
            targets.contains(member.device) && !status.everyone.contains { $0.device == member.device }
        }
    }

    /// The change to the group that waits here now is the one this run was for. One that
    /// someone took back before it began is not.
    var isHalfDone: Bool {
        guard let status, status.checkpointPending, stopping || !status.stopped else { return false }
        return switch (purpose, status.change) {
        case (.device, .adds?), (.person, .adds?): invited
        case (.remove, .removes(let members)?): members.contains { targets.contains($0.device) }
        case (.remove, nil), (.newKey, _): savedKey && status.rotationPending
        case (.finish, _): true
        default: false
        }
    }

    /// It is about the same change that an earlier run left open, so its own page tells
    /// how that one ended.
    func isAbout(_ earlier: SyncStatus) -> Bool {
        switch (purpose, earlier.change) {
        case (.finish, _), (.newKey, nil): true
        case (.remove, .removes(let members)?): members.allSatisfy { targets.contains($0.device) }
        default: false
        }
    }

    /// Why nothing else with the workspace's own server can go on either. Nil when only what
    /// was asked for here didn't work.
    package var impasse: SyncFailure? {
        guard case .failed(let failure)? = outcome, !signedOut, !isUnclear else { return nil }
        let isItsServer = switch purpose {
        case .remove, .recipients, .finish, .newKey, .end: true
        // Between the invitation and the change, a refusal can come from the other device.
        case .device, .person: !invited || status?.checkpointPending == true || failure.reason == .continuity
        default: false
        }
        let reasons: [SyncFailure.Reason] = [.offline, .throttled, .untrusted, .incompatible, .unverified, .crypto, .revoked, .continuity]
        return isItsServer && reasons.contains(failure.reason) ? failure : nil
    }

    /// Turning sync off takes an answer this server doesn't give. Without one, only a copy
    /// of one's own gets this Mac off it.
    package var isCutOff: Bool {
        guard purpose == .end, let impasse else { return false }
        return impasse.reason != .throttled
    }
    /// Where the copy a recovery key opens is, once the key said so.
    package var origin: String? {
        if case .kit(_, let origin, _) = step { return origin }
        return nil
    }

    package func answer(_ answer: Answer) {
        guard isAsking, !stopping else { return }
        isAsking = false
        problem = nil
        if purpose == .recover, question == .findKey, case .file(let url) = answer { selectedKey = url }
        if case .account(let account)? = question, case .yes = answer { self.account = account }
        if case .words? = question, case .yes = answer { agreed = true }
        if case .admission(let grant)? = question, case .yes = answer {
            agreed = true
            invited = grant.label != nil
        }
        line.reply(answer)
    }

    /// Declines what is asked. The run ends without doing it.
    package func decline() {
        guard isAsking else { return }
        isAsking = false
        line.reply(nil)
    }

    /// The file of the new key it asks for is gone. It goes on by making another one.
    package func loseKey() {
        guard purpose == .finish, question == .findKey, isAsking else { return }
        (purpose, lostKey) = (.newKey, true)
        decline()
    }

    /// Ends it at the next safe point. What the server hasn't taken yet is taken back.
    package func stop() {
        guard !isOver, !stopping else { return }
        stopping = true
        line.stop()
    }

    /// Its window closed, or Formola quits. What someone agreed to goes on by itself,
    /// without another question. What still waits for a person here or elsewhere ends.
    package func leave() {
        // A switch such as pausing never belonged to a window.
        guard !isOver, !stopping, !isLeft, purpose != .quiet else { return }
        let agreed = switch purpose {
        case .turnOn, .remove, .recipients, .finish, .newKey, .end: true
        case .device, .person: step == .adding || step == .sending
        default: false
        }
        guard agreed else { return stop() }
        isLeft = true
        line.leave()
    }

    /// Holds `queue` while the worker does this for the person following along.
    func perform<T: Sendable>(on queue: DispatchQueue,
                              _ body: @escaping @Sendable (Line) throws -> T) async -> Result<T, SyncFailure> {
        let line = line
        do { return .success(try await blocking(on: queue) { try body(line) }) }
        catch { return .failure(error as? SyncFailure ?? SyncFailure(.unknown)) }
    }

    func end(_ failure: SyncFailure?) {
        question = nil
        isAsking = false
        deadline = nil
        outcome = failure.map(Outcome.failed) ?? .done
        line.stop()
    }

    fileprivate func show(_ step: SyncStep, until end: Date?) {
        guard !isOver else { return }
        self.step = step
        if case .invited = step { invited = true }
        if let relay, let origin { hosted = origin == relay }
        deadline = end
    }

    fileprivate func ask(_ question: Question?, _ problem: SyncFailure?, until end: Date?) {
        guard !isOver else { return }
        self.question = question
        isAsking = question != nil
        // Use the same checked file reader. A missing, replaced or invalid file
        // must lead back to the picker, never to an automatic retry loop.
        if question == .findKey, let url = reopenKey {
            reopenKey = nil
            if problem == nil { answer(.file(url)) }
        }
        if let problem { self.problem = problem }
        if let end { deadline = end }
    }
}

/// The worker's end of a run. It waits on the worker's own thread while a person decides.
final class Line: SyncDialogue, @unchecked Sendable {
    fileprivate weak var run: SyncRun?
    private let attended: Bool
    private let lock = NSCondition()
    private var reply: SyncRun.Answer??
    private var over = false
    private var alone = false
    private var last: SyncStep?

    /// A minute less than the worker waits for a person, so a question never outlives it.
    private static let patience = 19 * 60

    fileprivate init(attended: Bool) { self.attended = attended }

    private func main(_ body: @escaping @MainActor (SyncRun) -> Void) {
        DispatchQueue.main.async { [weak self] in
            MainActor.assumeIsolated {
                if let run = self?.run { body(run) }
            }
        }
    }

    fileprivate func reply(_ answer: SyncRun.Answer?) {
        lock.withLock {
            reply = .some(answer)
            lock.signal()
        }
    }

    fileprivate func stop() {
        lock.withLock {
            over = true
            lock.signal()
        }
    }

    fileprivate func leave() {
        lock.withLock {
            alone = true
            lock.signal()
        }
    }

    var stopped: Bool { lock.withLock { over } }

    /// Holds the worker until someone answers, stops or runs out of time.
    private func ask(_ question: SyncRun.Question, after problem: SyncFailure? = nil, seconds: Int? = nil) -> SyncRun.Answer? {
        guard attended, !lock.withLock({ over || alone }) else { return nil }
        let end = Date(timeIntervalSinceNow: Double(seconds ?? Self.patience))
        lock.withLock { reply = nil }
        // Only a time the other side set as well is one to show.
        main { $0.ask(question, problem, until: seconds == nil ? nil : end) }
        defer { main { $0.ask(nil, nil, until: nil) } }
        lock.lock()
        defer { lock.unlock() }
        while true {
            if over { return nil }
            // An answer counts, also when the window closed right after it.
            if let reply { return reply }
            if alone { return nil }
            if !lock.wait(until: end) { return nil }
        }
    }

    private func agreed(_ question: SyncRun.Question, seconds: Int? = nil) -> Bool {
        if case .yes = ask(question, seconds: seconds) { return true }
        return false
    }

    // The same step comes again and again so the worker knows someone is there.
    func step(_ step: SyncStep) -> Bool {
        if step.timeless != last?.timeless {
            last = step
            let end = step.end
            main { $0.show(step, until: end) }
        }
        return !stopped
    }

    func save(_ kit: NewKit) -> Bool {
        var saved: SyncRun.SavedKey?
        var problem: SyncFailure?
        while true {
            switch ask(.saveKey(saved), after: problem) {
            case .file(let file):
                do {
                    saved = SyncRun.SavedKey(name: file.lastPathComponent, portable: try kit.save(to: file))
                    problem = nil
                    main { $0.savedKey = true }
                } catch { problem = error as? SyncFailure ?? SyncFailure(.storage) }
            case .yes where saved != nil: return true
            default: return false
            }
        }
    }

    func savedKit(after problem: SyncFailure?) -> URL? {
        if case .file(let file) = ask(.findKey, after: problem) { return file }
        return nil
    }

    /// Asks again right away for a code that was cut off on the way. No server knows it.
    func ticket() -> String? {
        var problem: SyncFailure?
        while case .text(let typed) = ask(.ticket, after: problem) {
            let code = typed.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if code.utf8.count == 64, code.allSatisfy(\.isHexDigit) { return code }
            problem = SyncFailure(.invalid)
        }
        return nil
    }

    func review(_ review: SyncReview) -> Bool {
        switch review {
        case .admission(let grant): agreed(.admission(grant))
        case .words(let words): agreed(.words(words), seconds: words.seconds)
        case .recipients(let recipients): agreed(.recipients(recipients.members, unsent: recipients.unsent))
        case .recovery(let recovery): agreed(.recovery(recovery))
        case .account(let account): agreed(.account(account))
        }
    }

    /// The same question asked by the app itself, about edits held back earlier.
    func confirm(_ members: [SyncStatus.Member], unsent: Int) -> Bool { agreed(.recipients(members, unsent: unsent)) }

    func choose(_ sessions: [AccountSession]) -> String? {
        if case .text(let id) = ask(.sessions(sessions)) { return id }
        return nil
    }
}

extension SyncStep {
    /// The step without its countdown.
    fileprivate var timeless: SyncStep {
        switch self {
        case .invited(let invitation, let code, _): .invited(invitation: invitation, code: code, seconds: 0)
        case .arrived: .arrived(seconds: 0)
        case .greeting: .greeting(seconds: 0)
        case .answered: .answered(seconds: 0)
        default: self
        }
    }

    fileprivate var end: Date? {
        switch self {
        case .invited(_, _, let seconds), .arrived(let seconds), .greeting(let seconds), .answered(let seconds):
            Date(timeIntervalSinceNow: Double(seconds))
        case .code(_, _, let expires): Date(timeIntervalSince1970: Double(expires))
        default: nil
        }
    }
}
