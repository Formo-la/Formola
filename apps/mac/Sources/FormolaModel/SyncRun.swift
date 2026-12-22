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
        case turnOn, device(String), person(String), remove, recipients, finish, newKey, checkKey, updateKey, end
        case join, recover, signIn
    }

    package enum Answer: Sendable { case yes, file(URL), text(String) }
    package enum Outcome: Equatable { case done, failed(SyncFailure) }

    package let id = UUID()
    package let purpose: Purpose
    /// Someone follows this run and can answer. Others decline everything.
    package var attended: Bool { purpose != .automatic }
    package private(set) var step: SyncStep = .working
    /// An invitation was on screen, so what went wrong afterwards is about that one.
    package private(set) var invited = false
    /// When the invitation, code or comparison on screen ends.
    package private(set) var deadline: Date?
    package private(set) var question: Question?
    /// The question still waits. One answer each, however fast someone clicks.
    package private(set) var isAsking = false
    /// Why the last answer didn't do.
    package internal(set) var problem: SyncFailure?
    package private(set) var stopping = false
    package private(set) var outcome: Outcome?
    /// What the server last confirmed to this run.
    package internal(set) var status: SyncStatus?
    /// It asked Formola's service and not a server of one's own.
    package internal(set) var hosted = false
    /// Where Formola's relay is, for a run whose key says only on the way which server it needs.
    @ObservationIgnored var relay: String?
    /// That service no longer accepts this Mac's sign-in, so nothing was done.
    package internal(set) var signedOut = false
    /// Who the person agreed to sign in as.
    package private(set) var account: SyncReview.Account?

    @ObservationIgnored nonisolated let line: Line

    init(_ purpose: Purpose = .automatic) {
        self.purpose = purpose
        line = Line(attended: purpose != .automatic)
        line.run = self
    }

    package var isOver: Bool { outcome != nil }
    /// Where the copy a recovery key opens is, once the key said so.
    package var origin: String? {
        if case .kit(_, let origin, _) = step { return origin }
        return nil
    }

    package func answer(_ answer: Answer) {
        guard isAsking, !stopping else { return }
        isAsking = false
        problem = nil
        if case .account(let account)? = question, case .yes = answer { self.account = account }
        line.reply(answer)
    }

    /// Declines what is asked. The run ends without doing it.
    package func decline() {
        guard isAsking else { return }
        isAsking = false
        line.reply(nil)
    }

    package func stop() {
        guard !isOver, !stopping else { return }
        stopping = true
        line.stop()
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
    private var last: SyncStep?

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

    var stopped: Bool { lock.withLock { over } }

    /// Holds the worker until someone answers, stops or runs out of time.
    private func ask(_ question: SyncRun.Question, after problem: SyncFailure? = nil, seconds: Int? = nil) -> SyncRun.Answer? {
        guard attended, !stopped else { return nil }
        let end = seconds.map { Date(timeIntervalSinceNow: Double($0)) }
        lock.withLock { reply = nil }
        main { $0.ask(question, problem, until: end) }
        defer { main { $0.ask(nil, nil, until: nil) } }
        lock.lock()
        defer { lock.unlock() }
        while true {
            if over { return nil }
            if let reply { return reply }
            guard let end else {
                lock.wait()
                continue
            }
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

    func ticket() -> String? {
        if case .text(let code) = ask(.ticket) { return code.trimmingCharacters(in: .whitespacesAndNewlines) }
        return nil
    }

    func review(_ review: SyncReview) -> Bool {
        switch review {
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
