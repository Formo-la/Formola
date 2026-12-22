import Foundation
import Observation
import FormolaProcess

/// One workspace and the server that keeps its encrypted copy. The worker owns every rule
/// and every key. This decides when to ask it, shows what it said, and carries a person's
/// answers. Nothing here runs, and nothing leaves this Mac, until someone turns sync on.
@MainActor @Observable
package final class SyncModel {
    package enum State: Equatable {
        /// This build carries no sync component.
        case unavailable
        case reading
        case off
        /// A first set-up stopped before anything was kept or sent.
        case halted
        case on(SyncStatus)
        /// Set up, but this Mac can't read its own side of it.
        case blocked(SyncFailure)
    }

    package private(set) var state: State = .reading
    /// What a person asked for and is following.
    package private(set) var run: SyncRun?
    /// The run that happens by itself.
    package private(set) var background: SyncRun?
    /// Why the last run by itself, or a quiet request, didn't do what it should.
    package private(set) var problem: SyncFailure?
    /// When this Mac last read everything the server had.
    package private(set) var checked: Date?
    /// For a minute after that. Then the time says it.
    package private(set) var justChecked = false
    /// Edits on this Mac the server hasn't confirmed.
    package private(set) var waiting = 0
    package private(set) var conflicts: SyncStatus.Conflicts?

    @ObservationIgnored weak var workspace: WorkspaceModel?
    @ObservationIgnored private let worker: SyncWorker?
    @ObservationIgnored private weak var account: AccountModel?
    @ObservationIgnored package let place: WorkspaceIdentity
    @ObservationIgnored private let queue: DispatchQueue
    @ObservationIgnored private let file: URL
    @ObservationIgnored private let clock = ContinuousClock.now
    @ObservationIgnored private var schedule = SyncSchedule()
    @ObservationIgnored private var held = (paused: false, out: false)
    @ObservationIgnored private var approved = false
    @ObservationIgnored private var newFaces = false
    @ObservationIgnored private var head: String?
    @ObservationIgnored private var timer: Task<Void, Never>?
    @ObservationIgnored private var minute: Task<Void, Never>?
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var errand: Task<Void, Never>?
    @ObservationIgnored private var closing = false

    init(worker: SyncWorker?, account: AccountModel?, capabilities: Capabilities, profile: URL) {
        self.worker = worker
        self.account = account
        place = WorkspaceIdentity(capabilities)
        queue = DispatchQueue(label: "la.formo.sync.\(capabilities.workspace)")
        file = SyncRecord.file(capabilities.workspace, in: profile)
        if worker == nil { state = .unavailable }
    }

    package var status: SyncStatus? {
        if case .on(let status) = state { return status }
        return nil
    }
    /// The first copy never reached the server, so nobody else can be added yet.
    package var isUnfinished: Bool { status.map { $0.publishedGeneration == 0 && !$0.retired } ?? false }
    package var isShared: Bool { status.map { !$0.retired && $0.publishedGeneration > 0 } ?? false }
    /// Formola's service lets this workspace in only with the account it was set up with.
    package var needsSignIn: Bool { status?.account.map { $0 != account?.signedIn?.id } ?? false }
    /// Who is signed in instead of the account this workspace belongs to.
    package var otherAccount: AccountFacts.Identity? { needsSignIn ? account?.signedIn : nil }
    /// This Mac may talk to the server. Otherwise only what stays here is on offer.
    package var isConnected: Bool { isShared && status?.unlinked == false && !needsSignIn }
    /// Someone new would get this Mac's unsent edits. A person decides that.
    package var needsRecipientReview: Bool {
        guard let status, !status.retired, !status.unlinked else { return false }
        return status.recipientReviewHead != nil || status.progress?.state == .review
    }

    // MARK: Asking the worker

    private var now: UInt64 {
        let (seconds, attos) = clock.duration(to: .now).components
        return UInt64(seconds) * 1000 + UInt64(attos / 1_000_000_000_000_000)
    }

    private func ask(_ action: SyncAction, server: SyncServer? = nil, _ run: SyncRun) async -> Result<SyncStatus, SyncFailure> {
        guard let worker else { return .failure(SyncFailure(.unavailable)) }
        let (place, attended) = (place, run.attended)
        let result = await run.perform(on: queue) {
            try worker.perform(action, in: place, server: server, attended: attended, with: $0)
        }
        switch result {
        case .success(let status):
            run.status = status
            take(status)
        // Whatever went wrong, what this Mac holds now is the truth to show.
        case .failure(let failure) where action != .status:
            await refresh()
            if run.hosted { await account?.explain(failure, to: run) }
        case .failure: break
        }
        return result
    }

    /// Reads what this Mac keeps about the workspace. Contacts nobody.
    private func refresh() async {
        guard let worker else { return }
        let place = place
        switch await SyncRun().perform(on: queue, { _ in try worker.isEnrolled(place) }) {
        case .success(true): break
        case .success(false): return state = .off
        case .failure(let failure): return state = .blocked(failure)
        }
        if case .failure(let failure) = await ask(.status, SyncRun()) {
            state = failure.reason == .waiting ? .halted : .blocked(failure)
        }
    }

    private func take(_ status: SyncStatus) {
        if case .on(let earlier) = state, earlier.members != status.members { newFaces = true }
        state = .on(status)
        waiting = status.pending
        if let conflicts = status.conflicts { self.conflicts = conflicts }
        if status.paused != held.paused { schedule.signal(status.paused ? .pause : .resume, at: now) }
        let out = status.unlinked || status.retired
        if out != held.out { schedule.signal(out ? .signOut : .relink, at: now) }
        held = (status.paused, out)
        remember(status)
    }

    private func remember(_ status: SyncStatus) {
        SyncRecord(checked: checked, handle: status.handle, origin: status.origin, hosted: status.hosted,
                   ended: status.retired).keep(at: file)
    }

    /// The open workspace reads what a run brought. Someone new in the group is no change
    /// in its feed.
    private func show() async {
        guard !closing, let workspace else { return }
        if newFaces {
            newFaces = false
            await workspace.loadShared()
        }
        await workspace.catchUp()
    }

    /// Opening a workspace is looking at it, so an enrolled one then checks its server once.
    func load() async {
        checked = SyncRecord.kept(at: file)?.checked
        await refresh()
        signal(waiting > 0 ? .startWithWork : .focus)
    }

    /// Reads it again, such as after the person unlocked their keychain.
    package func retry() async {
        problem = nil
        await load()
    }

    /// After the person settled a conflict, wherever sync stands.
    func recount() async {
        if status != nil, background == nil, errand == nil { await refresh() }
    }

    /// Someone signed in. A workspace that waited for that account goes on by itself.
    func signedIn() {
        guard status?.hosted == true, !needsSignIn else { return }
        if [.authentication, .expired].contains(problem?.reason) { problem = nil }
        signal(waiting > 0 ? .startWithWork : .focus)
    }

    /// Before this Mac's account signs out, so that nothing is on its way with it.
    func settleDown() async {
        guard status?.hosted == true || run?.hosted == true else { return }
        background?.stop()
        run?.stop()
        await job?.value
        await errand?.value
    }

    // MARK: Runs by themselves

    private func signal(_ event: SyncSchedule.Event) {
        guard isShared, !needsSignIn, !closing else { return }
        // Asking again by itself helps with some problems only. The rest wait for a person.
        if event != .syncNow, problem?.mayPass == false { return }
        schedule.signal(event, at: now)
        arm()
    }

    private func arm() {
        timer?.cancel()
        timer = nil
        guard !closing, background == nil, run?.isOver ?? true, errand == nil, let due = schedule.due else { return }
        let delay = due > now ? due - now : 0
        timer = Task { [weak self] in
            if delay > 0 { try? await Task.sleep(for: .milliseconds(delay)) }
            guard !Task.isCancelled else { return }
            self?.begin()
        }
    }

    private func begin() {
        timer = nil
        guard !closing, background == nil, schedule.begin(at: now) else { return arm() }
        let once = approved
        approved = false
        let current = SyncRun()
        current.hosted = status?.hosted ?? false
        background = current
        job = Task {
            var result: Result<SyncStatus, SyncFailure>
            // Everything known, in stages someone can stop.
            repeat { result = await ask(.sync(once: once), current) }
            while !current.stopping && (try? result.get())?.progress?.state == .more
            settle(result)
            current.end(nil)
            background = nil
            job = nil
            schedule.finish(at: now)
            await show()
            arm()
        }
    }

    private func settle(_ result: Result<SyncStatus, SyncFailure>) {
        switch result {
        case .success(let status):
            problem = nil
            if status.progress?.state == .current { verified(status) }
        case .failure(let failure) where [.cancelled, .paused].contains(failure.reason): break
        case .failure(let failure):
            problem = failure
            switch failure.reason {
            // One more try when the server said it would be welcome, and none before.
            case .throttled:
                schedule.hold(until: now + UInt64(max(failure.seconds ?? 60, 1)) * 1000)
                schedule.signal(.reconnect, at: now)
            case .limit: schedule.hold(until: now + 600_000)
            default: break
            }
        }
    }

    private func verified(_ status: SyncStatus) {
        checked = Date()
        justChecked = true
        remember(status)
        minute?.cancel()
        minute = Task { [weak self] in
            try? await Task.sleep(for: .seconds(60))
            guard !Task.isCancelled else { return }
            self?.justChecked = false
        }
    }

    /// Any edit on this Mac, whoever made it, reaches the store's own queue first.
    func noticed(_ status: WorkspaceStatus) {
        guard self.status != nil, let pending = status.pending.flatMap(Int.init) else { return }
        waiting = pending
        guard isShared, pending > 0, status.head != head else { return }
        head = status.head
        signal(.commit)
    }

    /// The edits the server hasn't confirmed, oldest first, as far as one look needs.
    package func waitingChanges() async -> [WaitingChange] {
        guard let workspace, workspace.engine.supports("sync.pending"),
              let page: Paged<WaitingChange> = try? await workspace.pages("sync.pending", [:], limit: 1) else { return [] }
        return page.items
    }

    /// The actions a glance offers that need no page of their own. The rest open one.
    package func perform(_ action: SyncGlance.Action) -> Bool {
        switch action {
        case .syncNow: syncNow()
        case .stop: stopSyncing()
        case .resume: Task { await setPaused(false) }
        case .reconnect: Task { await reconnect() }
        case .tryAgain: if case .blocked = state { Task { await retry() } } else { syncNow() }
        case .turnOn, .finishSetUp, .signIn, .reviewRecipients, .finishChange, .separate, .open: return false
        }
        return true
    }

    /// Someone looks at Formola again.
    package func focused() { signal(.focus) }
    /// The network is back.
    package func reconnected() { signal(.reconnect) }

    /// While paused this is one run and changes nothing else.
    package func syncNow() {
        guard let status else { return }
        if status.paused {
            guard schedule.once(at: now) else { return }
            approved = true
            arm()
        } else { signal(.syncNow) }
    }

    package func stopSyncing() { background?.stop() }

    // MARK: What a person asks for

    /// Runs by themselves give way, and wait until this is over. Nil while something else
    /// the person asked for is still open.
    private func attend(_ purpose: SyncRun.Purpose,
                        _ body: @escaping @MainActor (SyncRun) async -> SyncFailure?) -> SyncRun? {
        guard worker != nil, !closing, run?.isOver ?? true, errand == nil else { return nil }
        let current = SyncRun(purpose)
        current.hosted = status?.hosted ?? false
        run = current
        timer?.cancel()
        background?.stop()
        errand = Task {
            await job?.value
            let failure = await body(current)
            current.end(failure)
            if failure == nil { problem = nil }
            errand = nil
            await show()
            arm()
        }
        return current
    }

    private func attend(_ purpose: SyncRun.Purpose, _ action: SyncAction) -> SyncRun? {
        attend(purpose) { await self.ask(action, $0).failure }
    }

    /// Forgets a finished run once its sheet is closed, and stops an open one.
    package func dismiss(_ run: SyncRun) {
        run.stop()
        if self.run === run, run.isOver { self.run = nil }
    }

    /// Prepares an encrypted copy, has its key saved, and sends it. A set-up that already
    /// has a saved key goes on from there, unless the person starts `again` with a new one.
    package func turnOn(_ server: SyncServer?, label: String, again: Bool = false) -> SyncRun? {
        attend(.turnOn) { run in
            if case .hosted? = server { run.hosted = true }
            if again || !self.isUnfinished, let failure = await self.ask(.enroll(label: label), server: server, run).failure { return failure }
            while true {
                guard let failure = await self.ask(.activate, run).failure else { break }
                // A used, old or mistyped code. Ask for another one right away.
                guard [.authentication, .revoked].contains(failure.reason), !run.hosted,
                      self.isUnfinished, !run.stopping else { return failure }
                run.problem = SyncFailure(.authentication)
            }
            if let status = self.status { self.verified(status) }
            // Edits made while the copy was on its way.
            if self.waiting > 0 { self.signal(.commit) }
            return nil
        }
    }

    /// Lets one more device in. `person` is nil for someone new. An account code is what
    /// they read out when Formola's service admits people.
    package func add(person: String?, name: String, account: String? = nil) -> SyncRun? {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        // People read it out in groups.
        let account = account.map { $0.filter { !$0.isWhitespace }.lowercased() }
        return attend(person == nil ? .person(name) : .device(name), .invite(person: person, name: name, recipient: account))
    }

    /// Each device leaves in a step of its own. A new key goes with the last one, so
    /// nobody who left can open what is written afterwards.
    package func remove(_ devices: [String], newKey: Bool) -> SyncRun? {
        attend(.remove) { run in
            for device in devices {
                let last = device == devices.last
                if let failure = await self.ask(.remove(device: device, rotate: newKey && last), run).failure { return failure }
            }
            return nil
        }
    }

    /// Shows who would get the edits held back on this Mac, and sends them after a yes.
    package func reviewRecipients() -> SyncRun? {
        attend(.recipients) { run in
            guard let status = self.status else { return SyncFailure(.conflict) }
            guard let head = status.recipientReviewHead else {
                guard let generation = status.progress?.generation else { return nil }
                return await self.ask(.adopt(generation: generation), run).failure
            }
            let agreed = await run.perform(on: self.queue) { $0.confirm(status.members, unsent: status.pending) }
            guard case .success(true) = agreed else { return SyncFailure(.cancelled) }
            return await self.ask(.confirmRecipients(generation: status.publishedGeneration, head: head), run).failure
        }
    }

    /// Completes a change to the group that an earlier run couldn't.
    package func finish() -> SyncRun? { attend(.finish, .finish) }
    package func newKey() -> SyncRun? { attend(.newKey, .rotateKit) }
    /// Compares a saved key with this workspace. Contacts nobody.
    package func checkKey() -> SyncRun? { attend(.checkKey, .checkKit) }
    /// Writes the same key to a new file that also vouches for the newest copy.
    package func updateKey() -> SyncRun? { attend(.updateKey, .updateKit) }
    /// Ends sync for every device. Each keeps its own full copy.
    package func end() -> SyncRun? { attend(.end, .retire) }

    /// Local, except that connecting again asks the server for proof of this device's place.
    private func quietly(_ action: SyncAction) async {
        guard let quiet = attend(.quiet, action) else { return }
        await errand?.value
        if case .failed(let failure)? = quiet.outcome, failure.reason != .cancelled { problem = failure }
        if run === quiet { run = nil }
    }

    /// Edits stay on this Mac while paused, and go out on resuming.
    package func setPaused(_ paused: Bool) async { await quietly(.pause(paused)) }
    /// This Mac stops talking to the server. Its place in the group stays.
    package func disconnect() async { await quietly(.signOut) }
    package func reconnect() async { await quietly(.relink) }

    /// Before the workspace closes. Runs stop at their next safe point.
    func stop() async {
        closing = true
        timer?.cancel()
        minute?.cancel()
        background?.stop()
        run?.stop()
        let (queue, work) = (queue, [job, errand].compactMap { $0 })
        let (ended, end) = AsyncStream<Void>.makeStream()
        Task {
            for task in work { await task.value }
            try? await blocking(on: queue) {}
            end.finish()
        }
        let limit = Task {
            try? await Task.sleep(for: .seconds(10))
            end.finish()
        }
        for await _ in ended {}
        limit.cancel()
    }
}

extension SyncFailure {
    /// Whether the next edit or look may simply try again.
    var mayPass: Bool {
        [.offline, .throttled, .limit, .unknown, .storage, .conflict, .review, .paused, .cancelled].contains(reason)
    }
}

/// One edit on its way: where and what kind, never what it says.
package struct WaitingChange: Decodable, Equatable, Sendable, Identifiable {
    package let op, method, kind: String
    package let issue, key: String?
    package let changed: [String]
    package var id: String { op }
}

extension Result {
    var failure: Failure? {
        if case .failure(let failure) = self { return failure }
        return nil
    }
}

/// What this Mac remembers about a synced workspace between launches: when it last matched
/// the server, and where its copy is. No keys, names or content.
struct SyncRecord: Codable, Equatable {
    var checked: Date?
    let handle, origin: String
    let hosted, ended: Bool

    static func file(_ workspace: String, in profile: URL) -> URL { profile.appendingPathComponent("sync-\(workspace).json") }

    static func kept(at file: URL) -> SyncRecord? {
        (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(SyncRecord.self, from: $0) }
    }

    func keep(at file: URL) {
        guard Self.kept(at: file) != self, let data = try? JSONEncoder().encode(self) else { return }
        guard (try? data.write(to: file, options: .atomic)) != nil else { return }
        try? FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: file.path)
    }
}
