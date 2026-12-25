import Foundation
import FormolaProcess

/// Workspaces that come from another device or a recovery key, and copies that stay here
/// on their own when they can't follow their group any more.
extension AppModel {
    /// Whether this build can sync at all.
    package var canSync: Bool { sync != nil }

    /// Reopen the pending request. Only explicit replacement retires an unexpired request.
    package func requestDevice(hosted: Bool, replace: Bool = false) async -> Result<DeviceRequest, SyncFailure> {
        if hosted { await account.load() }
        let label = deviceName
        let server = hosted ? account.server : nil
        if hosted && (server == nil || account.signedIn == nil) { return .failure(SyncFailure(.authentication)) }
        return await setup { try $0.requestDevice(label: label, server: server, replace: replace, with: $1) }
    }

    /// Checking a pending invitation needs no new material from its sender.
    package func pendingInvite() async -> Result<PendingInvite?, SyncFailure> {
        await setup { try $0.pendingInvite(with: $1) }
    }

    package func cancelInvite() async -> Result<Void, SyncFailure> {
        await setup { try $0.cancelInvite(with: $1) }
    }

    package func apply(invitation: String, server: SyncServer, replace: Bool = false) async -> Result<PendingInvite, SyncFailure> {
        let label = deviceName
        guard !server.isHosted || account.signedIn != nil else { return .failure(SyncFailure(.authentication)) }
        return await setup { try $0.apply(invitation: invitation, label: label, server: server, replace: replace, with: $1) }
    }

    /// What an invitation names, read on this Mac alone.
    package func read(invitation: String) async -> Result<InvitationFacts, SyncFailure> {
        await setup { try $0.read(invitation: invitation, with: $1) }
    }

    /// Whether Formola's sync runs at this address. Sends nothing about anyone.
    package func check(server address: String) async -> Result<ServerCheck, SyncFailure> {
        await setup { try $0.check(server: address, with: $1) }
    }

    private func setup<T: Sendable>(_ body: @escaping @Sendable (SyncWorker, Line) throws -> T) async -> Result<T, SyncFailure> {
        guard let sync else { return .failure(SyncFailure(.unavailable)) }
        return await SyncRun().perform(on: Self.setups) { try body(sync, $0) }
    }

    private static let setups = DispatchQueue(label: "la.formo.setup")
    private static let arrivals = DispatchQueue(label: "la.formo.arrivals")

    /// Brings a workspace from another device onto this Mac and opens it.
    package func join(_ invitation: String, at server: SyncServer, route: SyncRun.Route = .live) -> SyncRun? {
        let label = deviceName
        let run = arrive(.join, server) { try $0.join(invitation: invitation, label: label, server: server, with: $1) }
        run?.route = route
        return run
    }

    /// Opens the encrypted copy a saved key fits as a new workspace. The one it came from
    /// stays as it is.
    package func recover(reusing previous: SyncRun? = nil) -> SyncRun? {
        let service = account.signedIn == nil ? nil : account.server
        let run = arrive(.recover, service) { try $0.recover(server: service, with: $1) }
        run?.reopenKey = previous?.selectedKey
        return run
    }

    private func arrive(_ purpose: SyncRun.Purpose, _ server: SyncServer?,
                        _ body: @escaping @Sendable (SyncWorker, Line) throws -> Registration) -> SyncRun? {
        guard let sync, arrival?.isOver ?? true else { return nil }
        let run = SyncRun(purpose)
        // A recovery key names its own server, whoever is signed in.
        if purpose == .recover, case .hosted(_, let relay)? = account.server { run.relay = relay }
        else if case .hosted? = server { run.hosted = true }
        arrival = run
        arriving = Task {
            switch await run.perform(on: Self.arrivals, { try body(sync, $0) }) {
            case .success(let registration):
                await refreshRegistry()
                // It is here, whatever else happened. Nobody who stopped it wants it opened.
                let opened = run.stopping ? false : await open(registration)
                run.late = !opened
                run.end(nil)
                if run.isDismissed, run.late, let ending = SyncWords.ending(of: run, in: registration.name) {
                    workspace?.show("\(registration.name) came in after all. \(ending.detail)")
                }
            case .failure(let failure):
                if run.hosted { await account.explain(failure, to: run) }
                run.end(failure)
            }
            if run.isDismissed, arrival === run { arrival = nil }
        }
        return run
    }

    /// Its window closed, or went on to something else.
    package func dismissArrival(_ run: SyncRun) {
        run.stop()
        run.isDismissed = true
        if arrival === run, run.isOver { arrival = nil }
    }

    // MARK: A copy of its own

    /// Keeps this Mac's copy as a workspace of its own, with everything in it, sent or not.
    /// Its place in the group is free for a new invitation. Returns what stood in the way.
    package func separate(_ workspace: String) async -> String? { await turns.take { await self.leaveGroup(workspace) } }

    private func leaveGroup(_ workspace: String) async -> String? {
        guard let sync, let registration = registrations.first(where: { $0.workspace == workspace })
        else { return Words.gone }
        let wasOpen = self.workspace?.engine.workspace == workspace
        let unsure = "Formola isn't sure a change in \(registration.name) was saved. Check it in the workspace first."
        guard Journal(directory: profile, workspace: workspace).load().isEmpty else { return unsure }
        if wasOpen {
            if let loose = await secure() { return self.workspace?.reason(loose) }
            await close()
        }
        do {
            let kept = try await registry { installation in
                let session = try installation.connect(workspace: workspace, expectedIncarnation: registration.incarnation)
                defer { session.close() }
                guard let capabilities = session.capabilities else { throw ProcessFailure.unavailable }
                let place = WorkspaceIdentity(capabilities)
                session.close()
                return try sync.separate(place)
            }
            moved(from: workspace, to: kept.workspace)
            await refreshRegistry()
            if wasOpen { await enter(kept) }
            self.workspace?.show("\(kept.name) is a workspace of your own now. Only this Mac has it.")
            return nil
        } catch {
            await refreshRegistry()
            if wasOpen { await enter(registration) }
            guard (error as? Failure)?.code == "busy" else { return Words.failure(error) }
            return "\(registration.name) is still open somewhere else, such as a terminal. Close it there, then try again."
        }
    }

    /// The same workspace under a new identity keeps its tabs and views on this Mac.
    private func moved(from old: String, to new: String) {
        for kind in ["tabs", "view"] {
            try? FileManager.default.moveItem(at: profile.appendingPathComponent("\(kind)-\(old).json"),
                                              to: profile.appendingPathComponent("\(kind)-\(new).json"))
        }
        try? FileManager.default.removeItem(at: SyncRecord.file(old, in: profile))
    }

    /// Formola was quit while a workspace was arriving or leaving its group.
    func finishInterrupted() async {
        guard let sync, let finished = try? await registry({ _ in try sync.finishInterrupted() }) else { return }
        for step in finished { step.replaced.map { moved(from: $0, to: step.registration.workspace) } }
    }

    // MARK: The account and the workspaces here

    /// What this Mac remembers about each workspace that syncs, or did.
    private var records: [(registration: Registration, record: SyncRecord)] {
        registrations.compactMap { one in SyncRecord.kept(at: SyncRecord.file(one.workspace, in: profile)).map { (one, $0) } }
    }

    /// Workspaces of this Mac with a copy on a server, by the name the server knows them under.
    package var shared: [String: Registration] {
        records.reduce(into: [:]) { found, one in if !one.record.ended { found[one.record.handle] = one.registration } }
    }

    /// How many workspaces this account reaches that aren't on this Mac. Nil while nobody knows.
    /// One whose sync was turned off here is nowhere else either.
    package var elsewhere: Int? {
        guard account.signedIn != nil, let found = account.facts?.workspaces else { return nil }
        let here = Set(records.map(\.record.handle))
        return found.count { !here.contains($0.handle) }
    }

    /// A workspace here goes on by itself once its account signs in, with whatever waits in it.
    package var waitsForAccount: Bool {
        account.signedIn == nil && records.contains { $0.record.hosted && !$0.record.ended }
    }

    /// Ends this Mac's session. Without it nothing here reaches Formola's server, and the
    /// same account can go on later. Issues stay here. Returns whether the service
    /// confirmed that the session ended.
    package func signOut() async -> Bool? {
        await workspace?.sync.settleDown()
        return await account.signOut()
    }
}
