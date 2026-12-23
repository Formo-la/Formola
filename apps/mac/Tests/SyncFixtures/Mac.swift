import Foundation
@testable import FormolaProcess
#if os(macOS)
import Darwin
#else
import Glibc
#endif

/// One protected entry in memory, with the ways a real one can fail.
final class Slot: AnchorStore {
    var anchor: Anchor?
    var error: CustodyFailure?
    var writes = 0
    var race = false
    var afterRead: (() -> Void)?
    var afterWrite: (() throws -> Void)?

    func read() throws -> Anchor? {
        if let error { throw error }
        defer { afterRead?() }
        return anchor
    }

    private func check(_ expected: UUID?) throws {
        if let error { throw error }
        if race { anchor = Anchor(revision: UUID(), bytes: Data([4])) }
        guard expected == anchor?.revision else { throw CustodyFailure.continuity }
    }

    func replace(expected: UUID?, next: Anchor) throws {
        try check(expected)
        anchor = next
        writes += 1
        try afterWrite?()
    }

    func revoke(expected: UUID) throws {
        try check(expected)
        anchor = nil
        error = .revoked
    }
}

/// A keychain nobody else can see. Locked as a whole, like the real one.
final class MemoryVault: Vault, @unchecked Sendable {
    private(set) var entries: [String: Slot] = [:]
    /// Hears about every entry that was written, before whoever wrote it goes on.
    var onWrite: () -> Void = {}
    private let lock = NSLock()

    private func entry(_ key: String) -> Slot {
        lock.withLock {
            if let slot = entries[key] { return slot }
            let slot = Slot()
            slot.afterWrite = { [weak self] in self?.onWrite() }
            entries[key] = slot
            return slot
        }
    }
    func slot(index binding: CustodyBinding) -> Slot { entry("index/" + String(decoding: binding.material, as: UTF8.self)) }
    func slot(anchor id: UUID) -> Slot { entry("anchor/" + id.uuidString) }

    func index(_ binding: CustodyBinding) throws -> any AnchorStore { slot(index: binding) }
    func anchor(_ slot: UUID) throws -> any AnchorStore { self.slot(anchor: slot) }
    func account(_ binding: CustodyBinding) throws -> any AnchorStore {
        entry("account/" + String(decoding: binding.material, as: UTF8.self))
    }
    var writes: Int { lock.withLock { entries.values.reduce(0) { $0 + $1.writes } } }

    /// Nil opens it again.
    func refuse(_ error: CustodyFailure?) { lock.withLock { entries.values.forEach { $0.error = error } } }
    /// As after a reset of the whole keychain.
    func empty() { lock.withLock { entries = [:] } }
}

struct FixtureIdentity: CustodyIdentity {
    let executable: URL
    var fileOK = true
    var processOK = true
    var started: ((Int32) -> Void)?

    func verifiedFile() throws -> URL {
        guard fileOK else { throw CustodyFailure.revoked }
        return executable
    }

    func verifyRunning(_ pid: Int32) throws {
        guard pid > 0, processOK else { throw CustodyFailure.revoked }
        started?(pid)
    }
}

/// Whoever sits in front of a Mac. Says no to everything unless told otherwise.
final class Person: SyncDialogue, @unchecked Sendable {
    var onStep: (SyncStep) -> Bool = { _ in true }
    var onSave: (NewKit) -> Bool = { _ in false }
    var onKit: (SyncFailure?) -> URL? = { _ in nil }
    var onTicket: () -> String? = { nil }
    var onReview: (SyncReview) -> Bool = { _ in false }
    var onChoose: ([AccountSession]) -> String? = { _ in nil }

    func step(_ step: SyncStep) -> Bool { onStep(step) }
    func save(_ kit: NewKit) -> Bool { onSave(kit) }
    func savedKit(after problem: SyncFailure?) -> URL? { onKit(problem) }
    func ticket() -> String? { onTicket() }
    func review(_ review: SyncReview) -> Bool { onReview(review) }
    func choose(_ sessions: [AccountSession]) -> String? { onChoose(sessions) }
}

func privateFolder() throws -> URL {
    guard let resolved = realpath(FileManager.default.temporaryDirectory.path, nil)
    else { throw CustodyFailure.unavailable }
    defer { free(resolved) }
    let folder = URL(fileURLWithPath: String(cString: resolved), isDirectory: true)
        .appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false,
                                            attributes: [.posixPermissions: 0o700])
    return folder
}

/// One computer: its own data, protected entries, private worker and person.
final class Mac: @unchecked Sendable {
    let home: URL
    /// Where its person keeps recovery keys.
    let drawer: URL
    let vault = MemoryVault()
    let person = Person()
    let installation: Installation
    let worker: SyncWorker
    private(set) var pid: Int32 = -1

    /// Keeps its workspaces as a run that isn't over would. Whoever asks for that calls
    /// what it returns to let go.
    func occupy() throws -> () -> Void {
        let files = FileManager.default.enumerator(at: home, includingPropertiesForKeys: nil)?.compactMap { $0 as? URL } ?? []
        let held = try files.filter { $0.path.hasSuffix(".sync") }.map { try FileHandle(forUpdating: $0) }
        guard !held.isEmpty, held.allSatisfy({ flock($0.fileDescriptor, LOCK_EX | LOCK_NB) == 0 }) else { throw CustodyFailure.unavailable }
        return { for file in held { try? file.close() } }
    }

    /// Nil without a worker and a server to test against.
    static var tools: (helper: String, worker: String, relay: String)? {
        let env = ProcessInfo.processInfo.environment
        guard let helper = env["TEST_HELPER"], let worker = env["TEST_SYNC_WORKER"],
              let relay = env["TEST_SYNC_RELAY"] else { return nil }
        return (helper, worker, relay)
    }

    init(helper: String, worker: String) throws {
        home = try privateFolder()
        drawer = try privateFolder()
        installation = Installation(executable: URL(fileURLWithPath: helper), home: home)
        final class Box { var pid: ((Int32) -> Void)? }
        let box = Box()
        let identity = FixtureIdentity(executable: URL(fileURLWithPath: worker)) { box.pid?($0) }
        self.worker = SyncWorker(installation, identity: identity, vault: vault)
        box.pid = { [weak self] in self?.pid = $0 }
    }

    deinit {
        try? FileManager.default.removeItem(at: home)
        try? FileManager.default.removeItem(at: drawer)
    }

    /// Ends the worker of the current run at once, as a crash would.
    func crash() { _ = kill(pid, SIGKILL) }

    func open(_ workspace: String) throws -> Session { try installation.connect(workspace: workspace) }

    func identity(_ workspace: String) throws -> WorkspaceIdentity {
        let session = try open(workspace)
        defer { session.close() }
        guard let capabilities = session.capabilities else { throw ProcessFailure.unavailable }
        return WorkspaceIdentity(capabilities)
    }

    @discardableResult
    func act(_ action: SyncAction, _ workspace: String, server: SyncServer? = nil) throws -> SyncStatus {
        try worker.perform(action, in: identity(workspace), server: server, with: person)
    }

    /// Sets sync up on `relay` with every answer a careful person gives. Returns the key's file.
    func share(_ workspace: String, on relay: Relay, label: String = "Desk") throws -> URL {
        let key = drawer.appendingPathComponent("\(UUID().uuidString).key")
        person.onSave = { (try? $0.save(to: key)) != nil }
        let prepared = try act(.enroll(label: label), workspace, server: relay.server)
        person.onTicket = { try? relay.code("ticket", prepared.handle) }
        try act(.activate, workspace)
        return key
    }

    // MARK: Ordinary work through the engine

    func write(_ workspace: String, _ method: String, _ fields: [String: Value]) throws -> Receipt {
        let session = try open(workspace)
        defer { session.close() }
        var params = fields
        params["op"] = .string(UUID().uuidString.lowercased())
        params["incarnation"] = session.capabilities.map { .string($0.incarnation) }
        return try session.request(method, params, as: Receipt.self)
    }

    func read(_ workspace: String, _ method: String, _ params: [String: Value] = [:]) throws -> Value {
        let session = try open(workspace)
        defer { session.close() }
        return try session.request(method, params, as: Value.self)
    }

    func issue(_ workspace: String, _ title: String) throws -> String {
        let id = UUID().uuidString.lowercased()
        _ = try write(workspace, "issue.create", ["issue": .string(id), "fields": .object(["title": .string(title)])])
        return id
    }

    func title(_ workspace: String, _ issue: String) throws -> String? {
        try read(workspace, "issue.get", ["issue": .string(issue)])["title"]?.string
    }

    func rename(_ workspace: String, _ issue: String, _ title: String) throws {
        let row = try read(workspace, "issue.get", ["issue": .string(issue)])
        guard let revision = row["revision"] else { throw ProcessFailure.incompatible }
        _ = try write(workspace, "issue.update", ["issue": .string(issue), "expected": revision,
                                                  "patch": .object(["title": .string(title)])])
    }
}

/// Two people comparing the words on two screens, each on a thread of their own.
final class Pairing: @unchecked Sendable {
    private let lock = NSCondition()
    private var words: [String: [String]] = [:]
    private var text: String?
    private var over = false
    /// The six words this side shows. Returns the other side's, once they are known.
    func compare(_ side: String, _ mine: [String]) -> [String]? {
        wait {
            words[side] = mine
            lock.broadcast()
            return words.first { $0.key != side }?.value
        }
    }
    func hand(over invitation: String) {
        lock.withLock {
            text = text ?? invitation
            lock.broadcast()
        }
    }
    func invitation() -> String? { wait { text } }
    /// One side stopped. Whoever is still looking at the other screen sees that.
    func end() {
        lock.withLock {
            over = true
            lock.broadcast()
        }
    }

    private func wait<T>(_ found: () -> T?) -> T? {
        lock.lock()
        defer { lock.unlock() }
        let end = Date(timeIntervalSinceNow: 30)
        while true {
            if let value = found() { return value }
            guard !over, lock.wait(until: end) else { return nil }
        }
    }

    /// One Mac invites, the other joins. `person` is nil for someone new.
    static func run(_ owner: Mac, _ workspace: String, _ guest: Mac, on relay: Relay, as name: String,
                    person: String? = nil, label: String = "Laptop", typed: Bool = false,
                    agree: Bool = true) -> (owner: Result<SyncStatus, any Error>, guest: Result<Registration, any Error>) {
        let pair = Pairing()
        owner.person.onStep = { step in
            if case .invited(let invitation, let code, _) = step { pair.hand(over: typed ? code : invitation) }
            return true
        }
        owner.person.onReview = { review in
            guard case .words(let view) = review, view.name == name, view.label == label else { return false }
            return pair.compare("owner", view.words) == view.words && agree
        }
        guest.person.onReview = { review in
            guard case .words(let view) = review, view.name == name, view.workspace == workspace else { return false }
            return pair.compare("guest", view.words) == view.words
        }
        final class Box: @unchecked Sendable { var result: Result<SyncStatus, any Error>? }
        let box = Box()
        let done = DispatchSemaphore(value: 0)
        Thread {
            box.result = Result { try owner.act(.invite(person: person, name: name), workspace) }
            pair.end()
            done.signal()
        }.start()
        let joined = Result {
            guard let text = pair.invitation() else { throw SyncFailure(.expired) }
            let facts = try guest.worker.read(invitation: text, with: guest.person)
            guard typed ? facts.origin == nil : facts.origin == relay.origin else { throw SyncFailure(.invalid) }
            return try guest.worker.join(invitation: text, label: label, server: relay.server, with: guest.person)
        }
        pair.end()
        done.wait()
        return (box.result ?? .failure(SyncFailure(.unknown)), joined)
    }
}
