import Foundation
import Observation
import FormolaProcess

/// The optional Formola account of this Mac. Signing in shows which encrypted workspaces
/// it may reach. It opens none, uploads nothing and changes no name in a workspace.
@MainActor @Observable
package final class AccountModel {
    /// Where Formola's own service runs. Nil until this build knows one.
    package let server: SyncServer?
    /// Who is signed in, as this Mac keeps it.
    package private(set) var identity: AccountFacts.Identity?
    /// This Mac's own record was open once, so it is known who is signed in, if anyone.
    package private(set) var isRead: Bool
    /// The service doesn't accept that sign-in any more. Nothing else is lost.
    package private(set) var hasEnded = false
    /// Who can use the service from here now.
    package var signedIn: AccountFacts.Identity? { hasEnded ? nil : identity }
    /// What the service said when someone last looked.
    package internal(set) var facts: AccountFacts?
    /// Whether this account has as many workspaces of its own there as it can.
    package var ownsItsShare: Bool { (facts?.workspaces?.count { $0.owner } ?? 0) >= 2 }
    /// Whether one more workspace can go there, as far as the service said.
    package var hasRoom: Bool { server != nil && !ownsItsShare && facts?.available != false }
    package private(set) var run: SyncRun?
    package private(set) var problem: SyncFailure?
    /// The public name GitHub gave at this sign-in. Offered for a workspace, stored nowhere.
    package private(set) var proposedName: String?

    @ObservationIgnored private let worker: SyncWorker?
    @ObservationIgnored private let queue = DispatchQueue(label: "la.formo.account")
    @ObservationIgnored private var errand: Task<Void, Never>?
    @ObservationIgnored private var reading: Task<Void, Never>?
    @ObservationIgnored private var sessionVersion = 0
    @ObservationIgnored private var refused: ContinuousClock.Instant?
    /// Workspaces that waited for an account can go on.
    @ObservationIgnored var arrived: @MainActor () -> Void = {}

    init(worker: SyncWorker?, server: SyncServer?) {
        self.worker = worker
        self.server = worker == nil ? nil : server
        isRead = self.server == nil
    }

    private func ask<T: Sendable>(_ run: SyncRun? = nil,
                                  _ body: @escaping @Sendable (SyncWorker, SyncServer, Line) throws -> T) async -> T? {
        guard let worker, let server else { return nil }
        let started = sessionVersion
        let result = await (run ?? SyncRun()).perform(on: queue) { try body(worker, server, $0) }
        guard started == sessionVersion || run != nil else { return nil }
        problem = result.failure
        // Refusing a new sign-in says nothing about the one this Mac has.
        if run == nil, identity != nil, [.authentication, .expired].contains(problem?.reason) {
            clearDetails()
            hasEnded = true
            problem = nil
        }
        return try? result.get()
    }

    private func take(_ found: AccountFacts?) {
        guard let found else { return }
        isRead = true
        if identity != found.account { clearDetails() }
        identity = found.account
        hasEnded = identity.map { Date(timeIntervalSince1970: Double($0.expires)) <= Date() } ?? false
        if hasEnded { clearDetails() }
        else if found.available != nil || found.workspaces != nil { facts = found }
    }

    /// From this Mac alone. Sends nothing. Once is enough, unless the keychain was locked then.
    package func load() async {
        guard !isRead else { return }
        let task = reading ?? Task {
            take(await ask { worker, _, line in try worker.account(.show(ask: false), with: line) })
            if !isRead { refused = .now }
            reading = nil
        }
        reading = task
        await task.value
    }

    /// Someone looks at Formola again, and may have unlocked the keychain meanwhile. The
    /// system asks in a window of its own, so not right after it closed.
    package func look() async {
        if refused.map({ $0.duration(to: .now) > .seconds(60) }) ?? true { await load() }
    }

    /// Asks the service what this account can reach, only when someone looks or after it
    /// refused something. The answer tells whether the sign-in is still good.
    package func refresh() async {
        take(await ask { try $0.account(.show(ask: true), server: $1, with: $2) })
    }

    /// GitHub proves who is asking. The person checks that name before this Mac keeps
    /// anything. A second window follows the sign-in that is already open.
    package func signIn() -> SyncRun? {
        guard server != nil else { return nil }
        if let run, !run.isOver { return run }
        let current = SyncRun(.signIn)
        current.hosted = true
        run = current
        errand = Task {
            take(await ask(current) { try $0.account(.signIn, server: $1, with: $2) })
            if problem == nil {
                proposedName = current.account?.name
                await refresh()
                current.end(nil)
                arrived()
            } else { current.end(problem) }
        }
        return current
    }

    /// Whose server an address is: Formola's own, which knows people by their account, or
    /// somebody's.
    package func server(at origin: String) -> SyncServer {
        if let server, case .hosted(_, origin) = server { return server }
        return .own(origin)
    }

    /// After the service refused this run. It may be the sign-in, and not what was asked.
    func explain(_ failure: SyncFailure, to run: SyncRun) async {
        guard [.authentication, .expired].contains(failure.reason) else { return }
        await refresh()
        run.signedOut = signedIn == nil
    }

    package func dismiss(_ run: SyncRun) {
        run.stop()
        if self.run === run, run.isOver { self.run = nil }
    }

    /// Ends the session of another device or browser.
    package func end(_ session: AccountSession) async {
        take(await ask { try $0.account(.revokeSession(session.id), server: $1, with: $2) })
    }

    /// This Mac forgets the session either way. Returns whether the service confirmed it ended.
    func signOut() async -> Bool? {
        let confirmed = await ask { try $0.endSession(server: $1, with: $2) }
        if confirmed != nil { forget() }
        return confirmed
    }

    /// Nil when the service couldn't be asked. Otherwise what stands in the way, if anything.
    package func close() async -> AccountClosure? {
        let answer = await ask { try $0.closeAccount(server: $1, with: $2) }
        if answer?.closed == true { forget() }
        return answer
    }

    /// The person used the name GitHub gave, or doesn't want it.
    package func forgetProposal() { proposedName = nil }

    private func forget() {
        identity = nil
        hasEnded = false
        clearDetails()
    }

    private func clearDetails() {
        sessionVersion &+= 1
        facts = nil
        proposedName = nil
    }

    /// Before Formola quits. A sign-in stops at its next safe point.
    func stop() async {
        run?.stop()
        await errand?.value
    }
}
