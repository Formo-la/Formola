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
    /// When the server takes changes again, if it asked for a break and said for how long.
    package private(set) var welcome: Date?
    /// Where the group stood when this Mac last asked its server.
    package private(set) var progress: SyncStatus.Progress?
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
    /// Formola's own break. Unlike one the server asked for, a person's click ends it.
    @ObservationIgnored private var rest: UInt64 = 0
    /// This Mac came back by itself after a break, and no run has got through since.
    @ObservationIgnored private var cameBack = false
    /// Something a person asked for interrupted the run by itself.
    @ObservationIgnored private var interrupted = false
    /// When this Mac's own side last stood in the way.
    @ObservationIgnored private var refused: UInt64?
    @ObservationIgnored private var second: Task<Void, Never>?
    @ObservationIgnored private var held = (paused: false, out: false)
    @ObservationIgnored private var approved = false
    @ObservationIgnored private var newFaces = false
    /// Who was in the group when nothing here was last held back from someone new.
    @ObservationIgnored private var known: [String]?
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
    /// It has a group on a server, whether or not this Mac can use it now.
    package var isSetUp: Bool {
        if case .blocked = state { return true }
        return status?.retired == false
    }
    /// Formola's service lets this workspace in only with the account it was set up with.
    /// Nothing is said about that before this Mac has read who is signed in.
    package var needsSignIn: Bool {
        guard let needed = status?.account, let account, account.isRead else { return false }
        return needed != account.signedIn?.id
    }
    /// Who is signed in instead of the account this workspace belongs to.
    package var otherAccount: AccountFacts.Identity? { needsSignIn ? account?.signedIn : nil }
    /// This Mac may talk to the server. Otherwise only what stays here is on offer.
    package var isConnected: Bool { isShared && status?.unlinked == false && !needsSignIn }
    /// Someone new would get this Mac's unsent edits. A person decides that.
    package var needsRecipientReview: Bool {
        guard let status, !status.retired, !status.unlinked else { return false }
        return status.recipientReviewHead != nil || progress?.state == .review
    }
    /// A device that came after this Mac last sent without asking.
    package func isNew(_ device: String) -> Bool { known.map { !$0.contains(device) } ?? false }
    /// Someone follows a run of theirs. Nothing else can start until it is over.
    package var isBusy: Bool { run?.isOver == false }
    package var canPause: Bool { isShared && status?.unlinked == false && !isBusy }
    /// Why nothing syncs. Without the account's keys a workspace on Formola's service waits too.
    package var obstacle: SyncFailure? {
        problem ?? (status?.hosted == true && account?.isRead == false ? account?.problem : nil)
    }

    // MARK: Asking the worker

    private var now: UInt64 {
        let (seconds, attos) = clock.duration(to: .now).components
        return UInt64(seconds) * 1000 + UInt64(attos / 1_000_000_000_000_000)
    }

    private func ask(_ action: SyncAction, server: SyncServer? = nil, _ run: SyncRun) async -> Result<SyncStatus, SyncFailure> {
        guard let worker else { return .failure(SyncFailure(.unavailable)) }
        let place = place
        let result = await run.perform(on: queue) { try worker.perform(action, in: place, server: server, with: $0) }
        switch result {
        case .success(let status):
            run.status = status
            // Reading what this Mac keeps says nothing new about the server.
            if action != .status { progress = status.progress }
            take(status)
        // Whatever went wrong, what this Mac holds now is the truth to show.
        case .failure(let failure) where action != .status:
            await refresh()
            run.status = status
            if case .blocked = state { run.isUnclear = true }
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
        // The workspace says that it is shared. Without its keys it isn't one that never was.
        case .success(false) where workspace?.status?.sync == .unknown: return block(SyncFailure(.continuity))
        case .success(false): return state = .off
        case .failure(let failure): return block(failure)
        }
        if case .failure(let failure) = await ask(.status, SyncRun()) {
            if failure.reason == .waiting { state = .halted } else { block(failure) }
        }
    }

    private func block(_ failure: SyncFailure) {
        if failure.isOnThisMac { refused = now }
        state = .blocked(failure)
        // An earlier run of this Mac ends within a minute.
        if failure.reason == .busy, !closing { again(in: 5) }
    }

    private func take(_ status: SyncStatus) {
        if case .on(let earlier) = state {
            if earlier.members != status.members { newFaces = true }
            // Whoever follows a run about that very change reads there how it went.
            let told = run.map { !$0.isOver && $0.isAbout(earlier) } ?? false
            if !told, let news = SyncWords.settled(earlier, status) { workspace?.show(news) }
        }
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
        if status.recipientReviewHead == nil, progress?.state != .review { known = status.members.map(\.device) }
        SyncRecord(checked: checked, handle: status.handle, origin: status.origin, hosted: status.hosted,
                   ended: status.retired, devices: known).keep(at: file)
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
        await workspace.loadKept(announcing: true)
    }

    /// Opening a workspace is looking at it, so an enrolled one then checks its server once.
    func load() async {
        let record = SyncRecord.kept(at: file)
        (checked, known) = (record?.checked, record?.devices)
        await refresh()
        if status?.hosted == true { await account?.load() }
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
        guard isShared, !needsSignIn, !closing, status?.hosted == false || account?.isRead == true else { return }
        // Asking again by itself helps with some problems only. The rest wait for a person.
        guard event == .syncNow || problem?.mayPass(at: event) ?? true else { return }
        schedule.signal(event, at: now)
        arm()
    }

    private func arm() {
        timer?.cancel()
        timer = nil
        guard !closing, background == nil, !isBusy, errand == nil, let wanted = schedule.due else { return }
        let due = max(wanted, rest)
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
            repeat {
                result = await ask(.sync(once: once), current)
                if result.failure == nil { cameBack = false }
            } while !current.stopping && (try? result.get())?.progress?.state == .more
            settle(result)
            current.end(nil)
            background = nil
            job = nil
            // It goes on where it was as soon as what interrupted it is over.
            if interrupted, (try? result.get())?.progress?.state != .current { schedule.signal(.reconnect, at: now) }
            interrupted = false
            schedule.finish(at: now)
            // What came up meanwhile can't pass either while this stands in the way.
            if problem?.mayPass(at: .commit) == false { schedule.forget() }
            await show()
            arm()
        }
    }

    private func settle(_ result: Result<SyncStatus, SyncFailure>) {
        switch result {
        case .success(let status):
            problem = nil
            welcome = nil
            if status.progress?.state == .current { verified(status) }
            // The owner's device may only be in the middle of something. One more try by
            // itself, and then the next edit or look asks again.
            if status.progress?.state != .held || waiting == 0 {
                second?.cancel()
                second = nil
            } else if second == nil { again(in: 120) }
        case .failure(let failure) where [.cancelled, .paused].contains(failure.reason): break
        case .failure(let failure):
            problem = failure
            if failure.isOnThisMac { refused = now }
            switch failure.reason {
            case .throttled:
                // One more try when the server said it would be welcome, and none before. If
                // it asks for another break then, the next edit or look has to come first.
                guard let seconds = failure.seconds, !cameBack else { return (welcome, rest) = (nil, now + 600_000) }
                cameBack = true
                welcome = Date(timeIntervalSinceNow: Double(seconds))
                schedule.hold(until: now + UInt64(seconds) * 1000)
                schedule.signal(.reconnect, at: now)
            case .limit: rest = now + 600_000
            // An earlier run of this Mac ends within a minute.
            case .busy:
                rest = now + 5_000
                schedule.signal(.reconnect, at: now)
            default: break
            }
        }
    }

    private func again(in seconds: Double) {
        second?.cancel()
        second = Task { [weak self] in
            try? await Task.sleep(for: .seconds(seconds))
            guard !Task.isCancelled, let self else { return }
            if case .blocked = state { await retry() } else { signal(.reconnect) }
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
        case .turnOn, .turnOff, .finishSetUp, .signIn, .reviewRecipients, .finishChange, .newKey, .separate, .open: return false
        }
        return true
    }

    /// Someone looks at Formola again.
    package func focused() { look(.focus) }
    /// The network is back.
    package func reconnected() { look(.reconnect) }

    private func look(_ event: SyncSchedule.Event) {
        // macOS asks for the keychain in a window of its own. When that closes, Formola
        // comes forward, and nobody wants to be asked right again.
        if let refused, now < refused + 60_000 { return }
        guard case .blocked(let failure) = state else { return withAccount(event) { await $0.look() } }
        if failure.mayPass(at: event) { Task { await retry() } }
    }

    /// A workspace on Formola's service needs to know first who is signed in here.
    private func withAccount(_ event: SyncSchedule.Event, _ read: @escaping @MainActor (AccountModel) async -> Void) {
        guard status?.hosted == true, let account, !account.isRead else { return signal(event) }
        Task {
            await read(account)
            signal(event)
        }
    }

    /// While paused this is one run and changes nothing else.
    package func syncNow() {
        guard let status else { return }
        (rest, cameBack) = (0, false)
        if status.paused {
            guard schedule.once(at: now) else { return }
            approved = true
            arm()
        } else { withAccount(.syncNow) { await $0.load() } }
        if let welcome, welcome.timeIntervalSinceNow > 1 { workspace?.show(SyncWords.welcome(welcome, server ?? "The server")) }
    }

    package func stopSyncing() { background?.stop() }

    // MARK: What a person asks for

    /// Runs by themselves give way, and wait until this is over. Nil while something else
    /// the person asked for is still open.
    private func attend(_ purpose: SyncRun.Purpose,
                        _ body: @escaping @MainActor (SyncRun) async -> SyncFailure?) -> SyncRun? {
        guard worker != nil, !closing, !isBusy, errand == nil else { return nil }
        let current = SyncRun(purpose)
        current.hosted = status?.hosted ?? false
        run = current
        timer?.cancel()
        interrupted = background?.stopping == false
        background?.stop()
        errand = Task {
            await job?.value
            current.before = status
            let answer = await body(current)
            let failure = current.isMet ? nil : answer
            current.end(failure)
            if failure == nil { problem = nil }
            errand = nil
            if current.isLeft { tell(current) } else if current.isDismissed, run === current { run = nil }
            // While a change to the group is half made, nobody else can send anything. One
            // that someone stopped needs no file, only the server's answer.
            if let status, status.checkpointPending, !status.rotationPending || status.stopped { signal(.commit) }
            await show()
            arm()
        }
        return current
    }

    private func attend(_ purpose: SyncRun.Purpose, _ action: SyncAction) -> SyncRun? {
        attend(purpose) { await self.ask(action, $0).failure }
    }

    /// Nobody has its window open any more.
    private func tell(_ run: SyncRun) {
        if self.run === run { self.run = nil }
        guard let workspace, let ending = SyncWords.ending(of: run, in: workspace.name) else { return }
        // What worked needs no more than its name. What didn't needs the reason too.
        workspace.show(run.outcome == .done ? "\(ending.title)." : "\(ending.title). \(ending.detail)")
    }

    /// Its window closed. Nobody is shown how it ended when that opens again.
    package func dismiss(_ run: SyncRun) {
        run.leave()
        run.isDismissed = true
        if self.run === run, run.isOver { self.run = nil }
    }

    /// Prepares an encrypted copy, has its key saved, and sends it. A set-up that already
    /// has a saved key goes on from there, unless the person starts `again` with a new one.
    package func turnOn(_ server: SyncServer?, label: String, again: Bool = false) -> SyncRun? {
        attend(.turnOn) { run in
            // The server chosen now, and not the one an earlier group was on.
            if let server { run.hosted = server.isHosted }
            if again || !self.isUnfinished, let failure = await self.ask(.enroll(label: label), server: server, run).failure { return failure }
            while true {
                guard let failure = await self.ask(.activate, run).failure, !run.isMet else { break }
                // A used, old or mistyped code. Ask for another one right away.
                guard [.authentication, .revoked].contains(failure.reason), !run.hosted,
                      self.isUnfinished, !run.stopping else { return failure }
                run.problem = SyncFailure(.authentication)
            }
            if let status = self.status { self.verified(status) }
            self.problem = nil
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
        // Only the owner's own Mac invites.
        let owner = status?.members.first { $0.owner }?.person
        return attend(person == nil ? .person(name) : .device(for: person == owner ? nil : name),
                      .invite(person: person, name: name, recipient: account))
    }

    /// Each device leaves in a step of its own. A new key goes with the last one, so
    /// nobody who left can open what is written afterwards.
    package func remove(_ devices: [String], newKey: Bool) -> SyncRun? {
        attend(.remove) { run in
            (run.targets, run.newKey) = (devices, newKey)
            let labels = (self.status?.members ?? []).reduce(into: [:]) { $0[$1.device] = $1.label }
            for device in devices {
                let last = device == devices.last
                if let failure = await self.ask(.remove(device: device, rotate: newKey && last), run).failure { return failure }
                run.removed.append(labels[device])
            }
            return nil
        }
    }

    /// Shows who would get the edits held back on this Mac, and sends them after a yes.
    package func reviewRecipients() -> SyncRun? {
        attend(.recipients) { run in
            let failure = await self.review(run)
            if failure == nil { self.goOn() }
            return failure
        }
    }

    private func review(_ run: SyncRun) async -> SyncFailure? {
        guard let status else { return SyncFailure(.conflict) }
        guard let head = status.recipientReviewHead else {
            guard let generation = progress?.generation else { return nil }
            return await ask(.adopt(generation: generation), run).failure
        }
        let agreed = await run.perform(on: queue) { $0.confirm(status.members, unsent: status.pending) }
        guard case .success(true) = agreed else { return SyncFailure(.cancelled) }
        return await ask(.confirmRecipients(generation: status.publishedGeneration, head: head), run).failure
    }

    /// Completes a change to the group that an earlier run couldn't. It needs the file of a
    /// new key that came with it, or makes another one if that file got lost.
    package func finish() -> SyncRun? {
        attend(.finish) { run in
            var failure = await self.ask(.finish, run).failure
            if run.purpose == .newKey { failure = await self.ask(.rotateKit, run).failure }
            if failure == nil || run.isMet { self.goOn() }
            return failure
        }
    }

    /// Nothing holds this Mac's edits back any more, so they go out now.
    private func goOn() {
        problem = nil
        signal(.syncNow)
    }

    /// Also when the file of a new key that isn't in use yet got lost.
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

    /// Before the workspace closes. Runs by themselves stop at their next safe point. What a
    /// person decided gets a few seconds to finish, and otherwise goes on next time.
    func stop() async {
        closing = true
        timer?.cancel()
        minute?.cancel()
        second?.cancel()
        background?.stop()
        run?.leave()
        let (queue, work) = (queue, [job, errand].compactMap { $0 })
        await atMost(10) {
            for task in work { await task.value }
            try? await blocking(on: queue) {}
        }
    }
}

extension SyncFailure {
    /// Whether this can be over by itself when `event` happens. Everything else waits
    /// until a person says so.
    func mayPass(at event: SyncSchedule.Event) -> Bool {
        switch reason {
        case .offline, .throttled, .limit, .unknown, .storage, .conflict, .review, .paused, .cancelled, .busy, .waiting: true
        // Another network, an unlocked keychain or a repaired server. Edits bring none of them.
        case .untrusted, .incompatible, .locked, .unavailable, .domain, .invalid, .large: event != .commit
        default: false
        }
    }

    /// Its protected storage, its worker or its disk, and nothing about the server.
    var isOnThisMac: Bool { [.locked, .unavailable, .storage].contains(reason) }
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
/// the server, where its copy is and which devices were in the group. No keys, names or content.
struct SyncRecord: Codable, Equatable {
    var checked: Date?
    let handle, origin: String
    let hosted, ended: Bool
    var devices: [String]?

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
