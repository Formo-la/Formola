import Foundation

/// The app's side of one run. Each call holds the run until it returns, so answer
/// on a thread that may wait. Declining is always safe.
package protocol SyncDialogue: AnyObject, Sendable {
    /// What is happening now. Return false to stop at the next safe point.
    func step(_ step: SyncStep) -> Bool
    /// True once the person saved the key with `NewKit.save` and agrees to go on.
    func save(_ kit: NewKit) -> Bool
    /// Where the person keeps their key. Asked again when the last file had a problem.
    func savedKit(after problem: SyncFailure?) -> URL?
    /// A single-use code from whoever runs the server.
    func ticket() -> String?
    func review(_ review: SyncReview) -> Bool
    /// Which signed-in place gives way when all are taken.
    func choose(_ sessions: [AccountSession]) -> String?
}

extension SyncDialogue {
    package func step(_ step: SyncStep) -> Bool { true }
    package func save(_ kit: NewKit) -> Bool { false }
    package func savedKit(after problem: SyncFailure?) -> URL? { nil }
    package func ticket() -> String? { nil }
    package func review(_ review: SyncReview) -> Bool { false }
    package func choose(_ sessions: [AccountSession]) -> String? { nil }
}

/// One identity inside one workspace of this installation, as its verified session said.
package struct WorkspaceIdentity: Codable, Equatable, Sendable {
    package let workspace, incarnation, person, device: String

    package init(_ capabilities: Capabilities) {
        workspace = capabilities.workspace
        incarnation = capabilities.incarnation
        person = capabilities.person
        device = capabilities.device
    }
}

/// Everything only this device may hold, behind one platform store.
protocol Vault {
    /// Which slot a workspace of this installation was given.
    func index(_ binding: CustodyBinding) throws -> any AnchorStore
    func anchor(_ slot: UUID) throws -> any AnchorStore
    /// The signed-in account, shared by the workspaces of one installation.
    func account(_ binding: CustodyBinding) throws -> any AnchorStore
}

// The one protected slot a run may touch: the one a workspace already has, or a
// new one. A missing anchor is never repaired or taken as permission to enroll.
// A new slot is named only once it holds its first anchor, so a stop in between
// leaves an item nobody looks for instead of a workspace without its keys.
private final class SelectedSlot: AnchorStore {
    private let vault: any Vault
    private var place: (index: CustodyIndex, slot: UUID, store: any AnchorStore)?
    private var installing: Bool
    private(set) var observed = false
    var mayReplace: Bool
    /// A set-up that starts over ends the earlier group first, and that one's own record
    /// has to say so before anyone saved a new key.
    var isEnding = false

    /// Without a binding the slot is chosen when the worker names its identity.
    init(_ vault: any Vault, _ binding: CustodyBinding?, installing: Bool, mayReplace: Bool) throws {
        self.vault = vault
        self.installing = installing
        self.mayReplace = mayReplace
        if let binding { try choose(binding) }
    }

    var settled: Bool { observed && !installing }

    func choose(_ binding: CustodyBinding) throws {
        guard place == nil else { throw CustodyFailure.continuity }
        let index = CustodyIndex(entry: try vault.index(binding))
        if installing, try index.entry.read() != nil { throw CustodyFailure.continuity }
        let slot = installing ? UUID() : try index.existing()
        place = (index, slot, try vault.anchor(slot))
    }

    func read() throws -> Anchor? {
        guard let place else { throw CustodyFailure.unavailable }
        let current = try place.store.read()
        guard (current == nil) == installing else { throw CustodyFailure.continuity }
        observed = true
        return current
    }

    func replace(expected: UUID?, next: Anchor) throws {
        guard let place, mayReplace || isEnding, observed, installing == (expected == nil)
        else { throw CustodyFailure.continuity }
        try place.store.replace(expected: expected, next: next)
        if installing { _ = try place.index.reserve(slot: place.slot) }
        installing = false
    }

    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }
}

private struct NoSlot: AnchorStore {
    func read() throws -> Anchor? { throw CustodyFailure.unavailable }
    func replace(expected: UUID?, next: Anchor) throws { throw CustodyFailure.unavailable }
    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }
}

/// The private worker of this installation, and the storage only this device has.
/// Every call holds its thread until the run ends, so use a background queue.
/// Platform adapters construct it. A session never carries one.
package final class SyncWorker: @unchecked Sendable {
    private let installation: Installation
    private let identity: any CustodyIdentity
    private let vault: any Vault

    init(_ installation: Installation, identity: any CustodyIdentity, vault: any Vault) {
        self.installation = installation
        self.identity = identity
        self.vault = vault
    }

    private var home: URL { installation.home }

    private struct Reply<Result: Decodable>: Decodable {
        let result: Result?
        let error: String?
    }

    /// A run that says nothing for a minute ends much earlier than this, whoever follows it.
    private static let limit: UInt64 = 3600

    private func run<Result: Decodable>(_ action: Value, _ binding: CustodyBinding, server: SyncServer?,
                                        slot: any AnchorStore, account: Bool, pending: Bool = false,
                                        _ answer: @escaping (UInt8, Data) throws -> Data) throws -> Result {
        var request: [String: Value] = ["home": .string(home.path), "action": action,
                                        "binding": .string(String(decoding: binding.material, as: UTF8.self))]
        if let server { request["server"] = server.body }
        // A refused answer ends the run in the worker's own time. The reason stays here.
        var refusal: (any Error)?
        do {
            let control = WorkerControl(request: try JSONEncoder().encode(Value.object(request)),
                                        limit: Self.limit,
                                        account: account ? try vault.account(CustodyBinding(.account, home: home)) : nil) {
                do { return try answer($0, $1) } catch {
                    refusal = refusal ?? error
                    return Data()
                }
            }
            if pending { control.pending = try vault.account(CustodyBinding(.request, home: home)) }
            do {
                try CustodyWorker.invoke(identity: identity, store: slot, control: control)
            } catch CustodyFailure.unavailable where control.dispatched {
                throw SyncFailure(.unknown)
            }
            guard let bytes = control.response else { throw SyncFailure(.unknown) }
            let decoder = JSONDecoder()
            guard let reply = try? decoder.decode(Reply<Result>.self, from: bytes) else { throw SyncFailure(.incompatible) }
            if let result = reply.result, reply.error == nil { return result }
            if let refusal { throw refusal }
            throw (try? decoder.decode(SyncFailure.self, from: bytes)) ?? SyncFailure(.incompatible)
        } catch let failure as CustodyFailure {
            throw SyncFailure(failure)
        }
    }

    /// The questions every attended run can ask. What only some runs do stays with them.
    private func answer(_ kind: UInt8, _ data: Data, _ dialogue: any SyncDialogue) throws -> Data {
        let yes = Data([1])
        let decoder = JSONDecoder()
        switch (kind, data.isEmpty) {
        case (2, false):
            let kit = NewKit(data, installation: installation)
            return dialogue.save(kit) ? kit.readBack() : Data()
        case (3, false): return dialogue.review(try decoder.decode(SyncReview.self, from: data)) ? yes : Data()
        case (4, _):
            // It asks again when the last file held another key than the one it needs.
            var problem = data.isEmpty ? nil : SyncFailure(.kitOther)
            while let file = dialogue.savedKit(after: problem) {
                do { return try KitCopy(installation: installation, selectedFile: file).read() }
                catch let failure as SyncFailure { problem = failure }
            }
            return Data()
        case (5, true): return Data((dialogue.ticket() ?? "").utf8)
        case (6, false): return dialogue.step(try decoder.decode(SyncStep.self, from: data)) ? yes : Data()
        case (8, false):
            struct Places: Decodable { let places: [AccountSession] }
            return Data((dialogue.choose(try decoder.decode(Places.self, from: data).places) ?? "").utf8)
        default: throw CustodyFailure.continuity
        }
    }

    // MARK: One workspace

    private func binding(_ place: WorkspaceIdentity) throws -> CustodyBinding {
        do {
            return try CustodyBinding(home: home, workspace: place.workspace, incarnation: place.incarnation,
                                      person: place.person, device: place.device)
        } catch let failure as CustodyFailure { throw SyncFailure(failure) }
    }

    /// Whether this workspace was ever set up to sync here. Contacts nobody.
    package func isEnrolled(_ place: WorkspaceIdentity) throws -> Bool {
        do { return try vault.index(binding(place)).read() != nil }
        catch let failure as CustodyFailure { throw SyncFailure(failure) }
    }

    /// `server` is only for setting up. An enrolled workspace already pins its own.
    package func perform(_ action: SyncAction, in place: WorkspaceIdentity, server: SyncServer? = nil,
                         with dialogue: any SyncDialogue) throws -> SyncStatus {
        var fresh = false
        var reviewed = false
        switch action {
        case .enroll: (fresh, reviewed) = (try !isEnrolled(place), true)
        case .adopt: reviewed = true
        default: break
        }
        let reads = [.status, .checkKit, .updateKit].contains(action)
        let slot: SelectedSlot
        do {
            slot = try SelectedSlot(vault, binding(place), installing: fresh, mayReplace: !reviewed && !reads)
        } catch let failure as CustodyFailure { throw SyncFailure(failure) }
        let status: SyncStatus = try run(action.body(again: !fresh), binding(place), server: server, slot: slot,
                                         account: true) { kind, data in
            let reply = try self.answer(kind, data, dialogue)
            // Nothing of a new group is kept before its key is saved, and no unsent work
            // goes to new recipients before the person has seen them.
            if kind == 2 || kind == 3, !reply.isEmpty, reviewed { slot.mayReplace = true }
            if kind == 6 { slot.isEnding = try JSONDecoder().decode(SyncStep.self, from: data) == .ending }
            return reply
        }
        guard slot.settled else { throw SyncFailure(.unknown) }
        return status
    }

    // MARK: Before a workspace exists

    private func ask<Result: Decodable>(_ action: Value, _ scope: CustodyBinding.Scope, server: SyncServer? = nil,
                                        pending: Bool = false,
                                        with dialogue: any SyncDialogue) throws -> Result {
        let binding: CustodyBinding
        do { binding = try CustodyBinding(scope, home: home) }
        catch let failure as CustodyFailure { throw SyncFailure(failure) }
        return try run(action, binding, server: server, slot: NoSlot(), account: scope != .setup || pending, pending: pending) {
            try self.answer($0, $1, dialogue)
        }
    }

    /// Whether a server at this address speaks to Formola. Sends nothing about anyone.
    package func check(server origin: String, with dialogue: any SyncDialogue) throws -> ServerCheck {
        try ask(.string("check"), .setup, server: .own(origin), with: dialogue)
    }

    package func requestDevice(label: String, server: SyncServer?, replace: Bool,
                               with dialogue: any SyncDialogue) throws -> DeviceRequest {
        try ask(.object(["requestDevice": .object(["label": .string(label), "replace": .bool(replace)])]),
                .setup, server: server, pending: true, with: dialogue)
    }

    package func apply(invitation: String, label: String, server: SyncServer, replace: Bool,
                       with dialogue: any SyncDialogue) throws -> PendingInvite {
        try ask(.object(["apply": .object(["invitation": .string(invitation), "label": .string(label),
                                             "replace": .bool(replace)])]), .setup, server: server, pending: true, with: dialogue)
    }

    package func pendingInvite(with dialogue: any SyncDialogue) throws -> PendingInvite? {
        struct Pending: Decodable {
            enum Key: CodingKey { case invitation }
            let value: PendingInvite?
            init(from decoder: Decoder) throws {
                value = try decoder.container(keyedBy: Key.self).contains(.invitation) ? PendingInvite(from: decoder) : nil
            }
        }
        let found: Pending = try ask(.string("pendingInvite"), .setup, pending: true, with: dialogue)
        return found.value
    }

    package func cancelInvite(with dialogue: any SyncDialogue) throws {
        struct Cancelled: Decodable {}
        let _: Cancelled = try ask(.string("cancelInvite"), .setup, pending: true, with: dialogue)
    }

    /// What a pasted invitation names, without contacting the server it names.
    package func read(invitation: String, with dialogue: any SyncDialogue) throws -> InvitationFacts {
        try ask(.object(["read": .object(["invitation": .string(invitation)])]), .setup, pending: true, with: dialogue)
    }

    package func account(_ action: AccountAction, server: SyncServer? = nil,
                         with dialogue: any SyncDialogue) throws -> AccountFacts {
        try ask(action.body, .account, server: server, with: dialogue)
    }

    /// This Mac forgets the session either way. Returns whether the service confirmed it ended.
    package func endSession(server: SyncServer, with dialogue: any SyncDialogue) throws -> Bool {
        struct Ended: Decodable { let signedOut, confirmed: Bool }
        let ended: Ended = try ask(.string("endSession"), .account, server: server, with: dialogue)
        return ended.confirmed
    }

    package func closeAccount(server: SyncServer, with dialogue: any SyncDialogue) throws -> AccountClosure {
        try ask(.string("closeAccount"), .account, server: server, with: dialogue)
    }

    // MARK: Workspaces from elsewhere

    /// Brings a workspace from another device onto this Mac.
    package func join(invitation: String, label: String, server: SyncServer,
                      with dialogue: any SyncDialogue) throws -> Registration {
        let slot: SelectedSlot
        do { slot = try SelectedSlot(vault, nil, installing: true, mayReplace: true) }
        catch let failure as CustodyFailure { throw SyncFailure(failure) }
        return try receive(.join, server: server, slot: slot, with: dialogue) {
            .object(["join": .object(["slot": .string($0), "invitation": .string(invitation), "label": .string(label)])])
        }
    }

    /// Opens the finished copy a saved key fits as a new workspace of this Mac. Recovery
    /// has no authority over any existing slot, registration or group.
    package func recover(server: SyncServer? = nil, with dialogue: any SyncDialogue) throws -> Registration {
        try receive(.recovery, server: server, slot: nil, with: dialogue) {
            .object(["recover": .object(["slot": .string($0)])])
        }
    }

    /// The worker leaves a complete store in an unused slot, and registering it is the
    /// one step that makes it visible.
    private func receive(_ scope: CustodyBinding.Scope, server: SyncServer?, slot: SelectedSlot?,
                         with dialogue: any SyncDialogue, _ action: (String) -> Value) throws -> Registration {
        struct Arrived: Decodable {}
        let vacant = UUID().uuidString.lowercased()
        let binding: CustodyBinding
        do { binding = try CustodyBinding(scope, home: home) }
        catch let failure as CustodyFailure { throw SyncFailure(failure) }
        do {
            let _: Arrived = try run(action(vacant), binding, server: server, slot: slot ?? NoSlot(),
                                     account: true, pending: scope == .join) { kind, data in
                switch kind {
                case 3:
                    // Refuse a second local copy even if access has already been granted.
                    switch try JSONDecoder().decode(SyncReview.self, from: data) {
                    case .words(let words): try self.refuseSecond(words.workspace)
                    case .admission(let grant): try self.refuseSecond(grant.workspace)
                    default: break
                    }
                    return try self.answer(kind, data, dialogue)
                case 7:
                    let place = try JSONDecoder().decode(WorkspaceIdentity.self, from: data)
                    try self.refuseSecond(place.workspace)
                    try slot?.choose(self.binding(place))
                    try Note(.arriving, vacant, place).keep(in: self.home)
                    return Data([1])
                default: return try self.answer(kind, data, dialogue)
                }
            }
        } catch {
            // The store can be complete although the reply was lost.
            if let note = try? Note.kept(.arriving, vacant, in: home), let registration = try? arrive(note) {
                return registration
            }
            throw error
        }
        guard let note = try Note.kept(.arriving, vacant, in: home), let registration = try arrive(note)
        else { throw SyncFailure(.unknown) }
        return registration
    }

    /// Keeps this Mac's copy as a workspace of its own when it can't follow its group any
    /// more. Everything in it stays, and its place in the group is free for a new
    /// invitation. Close its session first.
    package func separate(_ place: WorkspaceIdentity) throws -> Registration {
        let note = Note(.leaving, place.workspace, place)
        try note.keep(in: home)
        guard let registration = try leave(note) else { throw SyncFailure(.unknown) }
        return registration
    }

    /// A workspace that an interrupted step brought into the list, and the one it replaced
    /// there when a copy left its group.
    package struct Finished: Sendable {
        package let registration: Registration
        package let replaced: String?
    }

    /// Finishes what an earlier run of the app was stopped in. A step that can't be
    /// finished yet is tried again next time.
    package func finishInterrupted() throws -> [Finished] {
        let names = try FileManager.default.contentsOfDirectory(atPath: home.path)
        return names.compactMap { name in
            if let slot = Note.name(name, .arriving), let note = try? Note.kept(.arriving, slot, in: home) {
                return (try? arrive(note)).flatMap { $0 }.map { Finished(registration: $0, replaced: nil) }
            }
            if let workspace = Note.name(name, .leaving), let note = try? Note.kept(.leaving, workspace, in: home) {
                return (try? leave(note)).flatMap { $0 }.map { Finished(registration: $0, replaced: workspace) }
            }
            return nil
        }
    }

    /// The same workspace can be here once. An older copy has to be kept separately first.
    private func refuseSecond(_ workspace: String) throws {
        if try registered(workspace) != nil { throw SyncFailure(.present, workspace: workspace) }
    }

    private func registered(_ workspace: String) throws -> RegistryPage.Entry? {
        var cursor: String?
        repeat {
            let page = try installation.list(cursor: cursor, limit: 100)
            for item in page.items {
                switch item {
                case .ready(let entry) where entry.workspace == workspace: return item
                case .unavailable(workspace, _): return item
                default: break
                }
            }
            cursor = page.next
        } while cursor != nil
        return nil
    }

    private func arrive(_ note: Note) throws -> Registration? {
        do {
            let registration = try installation.register(workspace: note.place.workspace, slot: note.id)
            note.forget(in: home)
            return registration
        } catch let failure as Failure where failure.code == "absent" {
            // Nothing arrived.
            try retire(note.place)
            note.forget(in: home)
            return nil
        }
    }

    private func leave(_ note: Note) throws -> Registration? {
        var registration: Registration?
        switch try registered(note.place.workspace) {
        case .ready(let copy)? where copy.incarnation != note.place.incarnation:
            // Separated earlier and joined again since. That newer copy stays as it is.
            break
        case .unavailable?: throw SyncFailure(.storage)
        default:
            do {
                registration = try installation.separate(workspace: note.place.workspace)
            } catch let failure as Failure where failure.code == "absent" {
                // An earlier attempt got this far.
            } catch let failure as Failure where failure.outcome == "unchanged" {
                note.forget(in: home)
                throw failure
            }
        }
        // A locked keychain keeps the note, and the next start asks again.
        if (try? retire(note.place)) != nil { note.forget(in: home) }
        return registration
    }

    /// Keys whose workspace isn't here any more must never open anything else.
    private func retire(_ place: WorkspaceIdentity) throws {
        let index = CustodyIndex(entry: try vault.index(binding(place)))
        guard try index.entry.read() != nil else { return }
        do { try CustodyChannel.retire(store: vault.anchor(index.existing())) } catch CustodyFailure.revoked {}
    }
}

extension SyncFailure {
    init(_ failure: CustodyFailure) {
        let reason: Reason = switch failure {
        case .locked: .locked
        case .revoked: .revoked
        case .continuity: .continuity
        case .unavailable: .unavailable
        }
        self.init(reason)
    }
}

/// A private note about a workspace on its way in or out, so an interrupted step can be
/// finished. It holds identities only.
private struct Note {
    enum Kind: String { case arriving = ".join-", leaving = ".leave-" }
    let kind: Kind
    /// The new slot of an arriving workspace, or the workspace that leaves its group.
    let id: String
    let place: WorkspaceIdentity

    init(_ kind: Kind, _ id: String, _ place: WorkspaceIdentity) {
        self.kind = kind
        self.id = id
        self.place = place
    }

    static func name(_ file: String, _ kind: Kind) -> String? {
        guard file.hasPrefix(kind.rawValue) else { return nil }
        let id = String(file.dropFirst(kind.rawValue.count))
        return canonicalUUID(id) ? id : nil
    }

    private static func file(_ kind: Kind, _ id: String, in home: URL) -> URL {
        home.appendingPathComponent(kind.rawValue + id)
    }

    func keep(in home: URL) throws {
        let file = Self.file(kind, id, in: home)
        do {
            let bytes = try JSONEncoder().encode(place)
            guard FileManager.default.createFile(atPath: file.path, contents: nil, attributes: [.posixPermissions: 0o600])
            else { throw SyncFailure(.storage) }
            let handle = try FileHandle(forWritingTo: file)
            try handle.write(contentsOf: bytes)
            try handle.synchronize()
            try handle.close()
        } catch { throw SyncFailure(.storage) }
    }

    static func kept(_ kind: Kind, _ id: String, in home: URL) throws -> Note? {
        let file = file(kind, id, in: home)
        guard let bytes = try? Data(contentsOf: file) else { return nil }
        guard let place = try? JSONDecoder().decode(WorkspaceIdentity.self, from: bytes) else {
            // Cut off while it was written, before anything depended on it.
            try? FileManager.default.removeItem(at: file)
            return nil
        }
        return Note(kind, id, place)
    }

    func forget(in home: URL) { try? FileManager.default.removeItem(at: Self.file(kind, id, in: home)) }
}
