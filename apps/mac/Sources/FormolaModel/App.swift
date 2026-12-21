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

    private let installation: UncheckedBox<Installation>?
    private let profile: URL
    private let refusal: String?
    private let queue = DispatchQueue(label: "la.formo.registry")

    /// `profile` is a private per-person directory outside the workspace root.
    public init(installation: Installation, profile: URL) {
        self.installation = UncheckedBox(installation)
        self.profile = profile
        refusal = nil
        appearance = AppearanceModel(directory: profile)
        general = DevicePreference(general: profile)
        shortcuts = DevicePreference(shortcuts: profile)
    }

    /// The helper couldn't be verified. Formola opens no workspace and says why.
    public init(refused error: Error, profile: URL) {
        installation = nil
        self.profile = profile
        refusal = Words.failure(error)
        appearance = AppearanceModel(directory: profile)
        general = DevicePreference(general: profile)
        shortcuts = DevicePreference(shortcuts: profile)
    }

    /// Runs a blocking registry command off the main thread.
    private func registry<T: Sendable>(_ body: @escaping @Sendable (Installation) throws -> T) async throws -> T {
        guard let installation = self.installation else { throw ProcessFailure.untrusted }
        return try await withCheckedThrowingContinuation { continuation in
            queue.async { continuation.resume(with: Result { try body(installation.value) }) }
        }
    }

    public func start() async {
        appearance.load()
        general.load()
        shortcuts.load()
        if let refusal { return phase = .failed(refusal) }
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
        await register { try $0.create(name: trimmed) }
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

    private func register(_ body: @escaping @Sendable (Installation) throws -> Registration) async {
        guard !busy else { return }
        busy = true
        notice = nil
        defer { busy = false }
        do {
            let registration = try await registry(body)
            await refreshRegistry()
            await open(registration)
        } catch ProcessFailure.unknown {
            await refreshRegistry()
            notice = "Formola couldn't confirm the new workspace. Check your workspace list before trying again."
        } catch {
            notice = Words.failure(error)
        }
    }

    /// Opens an export or archive as a new workspace from inside an open one. The open
    /// workspace closes first, keeping its drafts. If the copy can't open, the previous
    /// workspace comes back and says why.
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

    /// Selects and opens a workspace, closing the previous session first.
    public func open(_ registration: Registration) async {
        phase = .opening(registration.name)
        notice = nil
        if let current = workspace {
            for document in current.documents { await document.finish() }
            current.stop()
            workspace = nil
        }
        do {
            let id = registration.workspace
            _ = try await registry { try $0.select(workspace: id) }
            guard let installation else { throw ProcessFailure.untrusted }
            let engine = try await Engine.open(installation, workspace: id, incarnation: registration.incarnation)
            let model = WorkspaceModel(engine: engine, registration: registration, profile: profile)
            workspace = model
            phase = .open
            await model.start()
        } catch {
            phase = registrations.isEmpty ? .firstRun : .failed(Words.failure(error))
            notice = Words.failure(error)
        }
    }

    /// Leaves the current workspace open on disk and shows the first-run choices.
    public func closeToFirstRun() async {
        if let current = workspace {
            for document in current.documents { await document.finish() }
            current.stop()
            workspace = nil
        }
        notice = nil
        phase = .firstRun
    }

    /// Reopens after the helper stopped. Pending writes are checked against the
    /// original operation, never resent automatically.
    public func reopen() async {
        guard let id = workspace?.engine.workspace ?? registrations.first?.workspace,
              let registration = registrations.first(where: { $0.workspace == id }) else { return await start() }
        await open(registration)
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

    /// Commits every open draft before the app quits.
    public func finish() async {
        guard let workspace else { return }
        for document in workspace.documents { await document.finish() }
        workspace.stop()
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
