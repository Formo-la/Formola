import Foundation
import Observation
import FormolaProcess

/// Opens Formola: the last workspace when there is one, otherwise the first-run choice.
@MainActor @Observable
public final class AppModel {
    public enum Phase: Equatable {
        case starting
        case firstRun
        case opening(String)
        case open
        case failed(String)
    }

    public private(set) var phase: Phase = .starting
    public private(set) var registrations: [Registration] = []
    public private(set) var unavailable: [String] = []
    public private(set) var workspace: WorkspaceModel?
    public private(set) var busy = false
    public private(set) var notice: String?
    public let appearance: AppearanceModel
    public let general: DevicePreference<GeneralPreferences>
    public let shortcuts: DevicePreference<ShortcutPreferences>
    /// How this person and this Mac introduce themselves in workspaces made or joined later.
    public let introduction: DevicePreference<ProfilePreferences>
    /// The optional Formola account of this Mac. Apart from the person in a workspace.
    package let account: AccountModel
    package let personalHandoff: (any PersonalHandoff)?
    /// A workspace on its way here, from another device or from a recovery key.
    package internal(set) var arrival: SyncRun?
    @ObservationIgnored var arriving: Task<Void, Never>?
    /// What the system calls this Mac.
    package let computer: String

    /// Nil when this build carries no sync component.
    let sync: SyncWorker?
    let profile: URL
    private let installation: UncheckedBox<Installation>?
    private let refusal: String?
    private let queue = DispatchQueue(label: "la.formo.registry")
    /// Workspaces open and close one after another, however fast someone switches. Two at
    /// once would leave one of them running with no window to show it.
    @ObservationIgnored let turns = Turns()
    @ObservationIgnored private var quitting = false

    /// `profile` is a private per-person directory outside the workspace root. `computer`
    /// is what the system calls this Mac.
    public convenience init(installation: Installation, profile: URL, computer: String = "This Mac") {
        self.init(installation, refusal: nil, profile: profile, computer: computer, sync: nil, service: nil)
    }

    /// `service` is where Formola's own accounts and relay run, once they do.
    package convenience init(installation: Installation, profile: URL, computer: String = "This Mac",
                             sync: SyncWorker?, service: SyncServer? = nil, personalHandoff: (any PersonalHandoff)? = nil) {
        self.init(installation, refusal: nil, profile: profile, computer: computer, sync: sync, service: service,
                  personalHandoff: personalHandoff)
    }

    /// The helper couldn't be verified. Formola opens no workspace and says why.
    public convenience init(refused error: Error, profile: URL) {
        self.init(nil, refusal: Words.failure(error), profile: profile, computer: "This Mac", sync: nil, service: nil)
    }

    private init(_ installation: Installation?, refusal: String?, profile: URL, computer: String,
                 sync: SyncWorker?, service: SyncServer?, personalHandoff: (any PersonalHandoff)? = nil) {
        self.installation = installation.map(UncheckedBox.init)
        self.refusal = refusal
        self.profile = profile
        self.computer = computer
        self.sync = sync
        self.personalHandoff = sync != nil && service?.isHosted == true ? personalHandoff : nil
        account = AccountModel(worker: sync, server: service)
        appearance = AppearanceModel(directory: profile)
        general = DevicePreference(general: profile)
        shortcuts = DevicePreference(shortcuts: profile)
        introduction = DevicePreference(profile: profile)
        account.arrived = { [weak self] in self?.workspace?.sync.signedIn() }
    }

    /// Runs a blocking registry command off the main thread.
    func registry<T: Sendable>(_ body: @escaping @Sendable (Installation) throws -> T) async throws -> T {
        guard let installation else { throw ProcessFailure.untrusted }
        return try await blocking(on: queue) { try body(installation.value) }
    }

    public func start() async {
        appearance.load()
        general.load()
        shortcuts.load()
        introduction.load()
        if let refusal { return phase = .failed(refusal) }
        await finishInterrupted()
        // macOS may ask before Formola can read its keys. The issues don't wait for that.
        Task { await account.load() }
        do {
            let page = try await registry { try $0.list(limit: 100) }
            absorb(page)
            if let selected = page.selected, let registration = registrations.first(where: { $0.workspace == selected }) {
                await open(registration)
            } else {
                phase = .firstRun
            }
        } catch {
            phase = .failed(Words.failure(error))
        }
    }

    private func absorb(_ page: RegistryPage) {
        registrations = page.items.compactMap { if case let .ready(entry) = $0 { entry } else { nil } }
        unavailable = page.items.compactMap { if case let .unavailable(id, _) = $0 { id } else { nil } }
    }

    public func refreshRegistry() async {
        if let page = try? await registry({ try $0.list(limit: 100) }) { absorb(page) }
    }

    /// Creates a local workspace. No account, repository or team is needed.
    public func create(name: String) async {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return notice = "Enter a name for the workspace." }
        if await register({ try $0.create(name: trimmed) }) { await workspace?.introduce(introduction.values) }
    }

    /// A separate workspace with sample issues, created only on this explicit choice.
    public func openSample() async {
        await register { try $0.syntheticSample() }
    }

    /// The first-run picker never replaces a live session or its drafts.
    /// A copy always receives a new local identity from the Rust registry.
    public func importCopy(from source: URL, archive: Bool) async {
        guard !busy, phase == .firstRun, workspace == nil else { return }
        await register { try $0.openCopy(archive ? .archive : .portable, from: source) }
    }

    /// Returns true once the new workspace is the open one.
    @discardableResult
    private func register(_ body: @escaping @Sendable (Installation) throws -> Registration) async -> Bool {
        guard !busy, await mayLeave() else { return false }
        busy = true
        notice = nil
        defer { busy = false }
        do {
            let registration = try await registry(body)
            await refreshRegistry()
            return await open(registration)
        } catch ProcessFailure.unknown {
            await refreshRegistry()
            notice = "Formola couldn't confirm the new workspace. Check your workspace list before trying again."
        } catch {
            notice = Words.failure(error)
        }
        return false
    }

    /// Opens an export or archive as a new workspace from inside an open one, which closes
    /// first. If the copy can't open, the previous workspace comes back and says why.
    public func openCopy(from source: URL, archive: Bool) async {
        guard !busy else { return }
        let previous = workspace.flatMap { current in registrations.first { $0.workspace == current.engine.workspace } }
        await closeToFirstRun()
        await importCopy(from: source, archive: archive)
        guard workspace == nil, let previous else { return }
        let reason = notice
        await open(previous)
        if let reason, let workspace { workspace.show(reason) }
    }

    /// Hands the engine every letter typed in the open workspace. Returns an open issue with
    /// something that only its window has even then.
    func secure() async -> IssueDocument? {
        guard let workspace else { return nil }
        let loose = await workspace.store()
        guard loose != nil, workspace.disconnected, await reconnect(workspace) else { return loose }
        return await workspace.store()
    }

    /// The open workspace closes only once nothing typed there would be lost.
    private func mayLeave() async -> Bool {
        guard let loose = await secure() else { return true }
        workspace?.explain(loose)
        return false
    }

    /// An open issue with text that would be lost if Formola quit now, whatever it tried.
    public func looseEnd() async -> IssueDocument? {
        await atMost(5) { _ = await self.secure() }
        return workspace?.every.first(where: \.hasLooseText)
    }

    /// Selects and opens a workspace, closing the previous session first.
    @discardableResult
    public func open(_ registration: Registration) async -> Bool { await turns.take { await self.enter(registration) } }

    /// The same for a step that has its turn already.
    @discardableResult
    func enter(_ registration: Registration) async -> Bool {
        guard !quitting else { return false }
        if let workspace, workspace.engine.workspace == registration.workspace, !workspace.disconnected { return true }
        guard await mayLeave() else { return false }
        phase = .opening(registration.name)
        notice = nil
        await close()
        do {
            let id = registration.workspace
            _ = try await registry { try $0.select(workspace: id) }
            guard let installation else { throw ProcessFailure.untrusted }
            let engine = try await Engine.open(installation, workspace: id, incarnation: registration.incarnation)
            let model = WorkspaceModel(engine: engine, registration: registration, profile: profile, worker: sync, account: account)
            workspace = model
            phase = .open
            await model.start()
            return true
        } catch {
            phase = registrations.isEmpty ? .firstRun : .failed(Words.failure(error))
            notice = Words.failure(error)
            return false
        }
    }

    /// Saves what is typed and ends the session. What has to wait is still there next time.
    func close() async {
        guard let current = workspace else { return }
        for document in current.every { await document.finish() }
        await current.stop()
        workspace = nil
    }

    /// Closes the open workspace and shows the first-run choices.
    public func closeToFirstRun() async {
        await turns.take {
            guard await self.mayLeave() else { return }
            await self.close()
            self.notice = nil
            self.phase = .firstRun
        }
    }

    /// Reopens after the helper stopped. Pending writes are checked against the
    /// original operation, never resent automatically.
    public func reopen() async {
        if let workspace { return await turns.take { await self.reconnect(workspace) } }
        guard let registration = registrations.first else { return await start() }
        await open(registration)
    }

    /// Gives the open workspace a new helper. Everything on screen stays, with every letter
    /// typed since the last one stopped.
    @discardableResult
    private func reconnect(_ workspace: WorkspaceModel) async -> Bool {
        guard let installation, workspace === self.workspace else { return false }
        do {
            let last = workspace.engine
            await workspace.goOn(with: try await Engine.open(installation, workspace: last.workspace, incarnation: last.incarnation))
            return true
        } catch {
            workspace.show(Words.failure(error))
            return false
        }
    }

    /// Saves a plaintext portable copy to a new file the person chose. Rust refuses to
    /// overwrite. A lost reply means checking the destination before trying again.
    public func export(to destination: URL) async -> String {
        guard let id = workspace?.engine.workspace else { return "Open a workspace first." }
        do {
            try await registry { try $0.saveCopy(.portable, workspace: id, to: destination) }
            return "Exported to \(destination.lastPathComponent). It's plain text, so keep it private."
        } catch ProcessFailure.unknown {
            return "Formola couldn't confirm the export. Check \(destination.lastPathComponent) before trying again."
        } catch {
            return Words.failure(error)
        }
    }

    /// Commits every open draft before the app quits, and stops what still talks to a server.
    /// What is on its way to a safe point gets a few seconds to reach it, and no more.
    public func finish() async {
        quitting = true
        arrival?.stop()
        let work: [Task<Void, Never>?] = [Task { await account.stop() }, Task { _ = await turns.take { await self.close() } }, arriving]
        await atMost(12) { for task in work { await task?.value } }
    }
}

/// A device-local preference record under DATA-08: values stay on this Mac, a malformed
/// record falls back to defaults, and reset restores them.
@MainActor @Observable
public final class DevicePreference<Settings: Codable & Sendable & Equatable> {
    public private(set) var values: Settings
    public private(set) var problem: String?
    private var snapshot: DevicePreferences<Settings>.Snapshot?
    private let store: DevicePreferences<Settings>
    private let label: String

    init(_ store: DevicePreferences<Settings>, defaults: Settings, label: String) {
        self.store = store
        values = defaults
        self.label = label
    }

    func load() {
        do {
            let snapshot = try store.load()
            self.snapshot = snapshot
            values = snapshot.values
            switch snapshot.state {
            case .current: problem = nil
            case .malformed: problem = "\(label) settings couldn't be read. Reset them to choose again."
            case .incompatible: problem = "These \(label.lowercased()) settings need a newer version of Formola."
            }
        } catch {
            problem = "\(label) changed for this session only."
        }
    }

    /// Returns true when the choice was stored.
    @discardableResult
    public func update(_ change: (inout Settings) -> Void) -> Bool {
        var next = values
        change(&next)
        values = next
        guard let snapshot else {
            problem = "\(label) changed for this session only."
            return false
        }
        do {
            self.snapshot = try store.save(next, replacing: snapshot)
            problem = nil
            return true
        } catch {
            problem = "\(label) changed for this session only."
            return false
        }
    }

    public func reset() {
        guard let snapshot else { return }
        do {
            let fresh = try store.reset(replacing: snapshot)
            self.snapshot = fresh
            values = fresh.values
            problem = nil
        } catch {
            problem = "Formola couldn't reset \(label.lowercased()). Your current choices still apply."
        }
    }
}

public typealias AppearanceModel = DevicePreference<Appearance>

extension DevicePreference where Settings == Appearance {
    convenience init(directory: URL) { self.init(.appearance(in: directory), defaults: Appearance(), label: "Appearance") }
    public var compact: Bool { values.density == .compact }
    public var reduceMotion: Bool { values.motion == .reduce }
    public var systemFace: Bool { values.face == .system }
}

extension DevicePreference where Settings == GeneralPreferences {
    convenience init(general directory: URL) { self.init(.general(in: directory), defaults: GeneralPreferences(), label: "General") }
    /// Off until the person turns it on.
    public var quickCapture: Bool { values.quickCapture == true }
}

extension DevicePreference where Settings == ShortcutPreferences {
    convenience init(shortcuts directory: URL) {
        self.init(.shortcuts(in: directory), defaults: ShortcutPreferences(), label: "Shortcuts")
    }
}
