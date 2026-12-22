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
    /// What the service said when someone last looked.
    package private(set) var facts: AccountFacts?
    package private(set) var run: SyncRun?
    package private(set) var problem: SyncFailure?
    /// The public name GitHub gave at this sign-in. Offered for a workspace, stored nowhere.
    package private(set) var proposedName: String?

    @ObservationIgnored private let worker: SyncWorker?
    @ObservationIgnored private let queue = DispatchQueue(label: "la.formo.account")
    @ObservationIgnored private var errand: Task<Void, Never>?

    init(worker: SyncWorker?, server: SyncServer?) {
        self.worker = worker
        self.server = worker == nil ? nil : server
    }

    private func ask<T: Sendable>(_ run: SyncRun? = nil,
                                  _ body: @escaping @Sendable (SyncWorker, SyncServer, Line) throws -> T) async -> T? {
        guard let worker, let server else { return nil }
        let result = await (run ?? SyncRun()).perform(on: queue) { try body(worker, server, $0) }
        problem = result.failure
        return try? result.get()
    }

    private func take(_ found: AccountFacts?) {
        guard let found else { return }
        identity = found.account
        if found.available != nil || found.workspaces != nil { facts = found }
    }

    /// From this Mac alone. Sends nothing.
    package func load() async { take(await ask { worker, _, line in try worker.account(.show(ask: false), with: line) }) }

    /// Asks the service what this account can reach, only when someone looks.
    package func refresh() async {
        take(await ask { try $0.account(.show(ask: true), server: $1, with: $2) })
    }

    /// GitHub proves who is asking. The person checks that name before this Mac keeps anything.
    package func signIn() -> SyncRun? {
        guard server != nil, run?.isOver ?? true else { return nil }
        let current = SyncRun(.signIn)
        run = current
        errand = Task {
            take(await ask(current) { try $0.account(.signIn, server: $1, with: $2) })
            if problem == nil {
                proposedName = current.account?.name
                await refresh()
                current.end(nil)
            } else { current.end(problem) }
        }
        return current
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
        facts = nil
        proposedName = nil
    }

    /// Before Formola quits. A sign-in stops at its next safe point.
    func stop() async {
        run?.stop()
        await errand?.value
    }
}
