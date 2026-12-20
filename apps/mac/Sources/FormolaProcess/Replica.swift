import Foundation

/// Remains disabled for ordinary sessions. No private worker or Keychain
/// test substitute is reachable via the public library.
public enum ReplicaAvailability: Sendable {
    case requiresSignedDistributionAndSecurityReview
}

extension Session {
    public var replicaAvailability: ReplicaAvailability {
        .requiresSignedDistributionAndSecurityReview
    }
}

struct ReplicaStatus: Decodable {
    struct Member: Decodable {
        let device: String
        let person: String
        let owner: Bool
    }
    struct Progress: Decodable {
        enum State: String, Decodable { case current, more, checkpoint }
        let state: State
        let generation: UInt32?
        let position: UInt32?
        let cutRequested: Bool?
    }

    let handle, origin: String
    let owner, paused, unlinked, retired, preparedAppend, checkpointPending: Bool
    let members: [Member]
    let deviceLimit, tailFrames, verifiedKitFloor: UInt32?
    let pending, eligibleTrash: UInt64
    let recipientReviewHead: UInt64?
    let publishedGeneration: UInt32
    let publishedSeconds: UInt64?
    let progress: Progress?
}

struct AdoptionReview: Decodable {
    let generation, previous: UInt32
    let seconds, localHead, unsent, acknowledged: UInt64
    let handle: String
    let members: [ReplicaStatus.Member]
}

struct RecoveryReview: Decodable {
    let name, handle: String
    let generation: UInt32
    let seconds: UInt64
    let gap, includesTail: Bool
}

struct ReplicaFailure: Error, Decodable {
    let error: String
    let seconds: UInt64?
    let code: String?
}

// Only protected-media adapters handle these bytes. A save must return bytes
// read back from the independent medium. An empty reply cancels that step.
typealias SaveKit = (Data) throws -> Data
typealias ReadSecret = () throws -> Data

enum ReplicaAction {
    case enroll(team: Bool = false, save: SaveKit)
    case checkKit(read: ReadSecret)
    case status, pause(Bool), signOut, relink
    case sync(once: Bool)
    case confirmRecipients(generation: UInt32, localHead: UInt64)
    case adopt(generation: UInt32, approve: (AdoptionReview) throws -> Bool)
    case prepare(removing: String?, rotate: SaveKit?)
    case publish(activationTicket: ReadSecret?, rotatedKit: ReadSecret?)
    case updateKit(read: ReadSecret, save: SaveKit)
    case retireGroup

    fileprivate var description: [String: Any] {
        switch self {
        case .enroll(let team, _): return ["method": team ? "enrollTeam" : "enroll"]
        case .checkKit: return ["method": "checkKit"]
        case .status: return ["method": "status"]
        case .pause(let value): return ["method": "pause", "value": value]
        case .signOut: return ["method": "signOut"]
        case .relink: return ["method": "relink"]
        case .confirmRecipients(let generation, let head):
            return ["method": "confirmRecipients", "generation": generation, "head": head]
        case .sync(let once): return ["method": "sync", "once": once]
        case .adopt(let generation, _): return ["method": "adopt", "generation": generation]
        case .prepare(let removing, let rotate):
            var data: [String: Any] = ["method": "prepare", "rotate": rotate != nil]
            if let removing { data["remove"] = removing }
            return data
        case .publish(let activationTicket, let rotatedKit):
            return ["method": "publish", "bootstrap": activationTicket != nil, "rotated": rotatedKit != nil]
        case .updateKit: return ["method": "updateKit"]
        case .retireGroup: return ["method": "retire"]
        }
    }

    func exchange(_ kind: UInt8, _ data: Data) throws -> Data {
        switch (self, kind, data.isEmpty) {
        case (.adopt(let generation, let approve), 3, false):
            let view = try JSONDecoder().decode(AdoptionReview.self, from: data)
            guard view.generation == generation, view.previous < generation,
                  view.members.filter({ $0.owner }).count == 1,
                  Set(view.members.map(\.device)).count == view.members.count else {
                throw CustodyFailure.continuity
            }
            return try approve(view) ? Data([1]) : Data()
        case (.enroll(_, let save), 2, false),
             (.prepare(_, .some(let save)), 2, false),
             (.updateKit(_, let save), 2, false):
            return try save(data)
        case (.checkKit(let read), 4, true),
             (.updateKit(let read, _), 4, true),
             (.publish(_, .some(let read)), 4, true),
             (.publish(.some(let read), _), 5, true):
            return try read()
        default:
            throw CustodyFailure.continuity
        }
    }
}

// Open an existing protected slot or attach a new one once. Never repair a
// missing anchor on resume. A new index is reserved immediately before the
// first anchor write, after confirmation of the operator's recovery copy.
private final class SelectedSlot: AnchorStore {
    let index: CustodyIndex
    let slot: UUID
    let store: any AnchorStore
    var installing: Bool
    var observed = false
    var mayReplace = false

    init(index: CustodyIndex, installing: Bool, open: (UUID) throws -> any AnchorStore) throws {
        self.index = index
        self.installing = installing
        if installing {
            guard try index.entry.read() == nil else { throw CustodyFailure.continuity }
            slot = UUID()
        } else {
            slot = try index.existing()
        }
        store = try open(slot)
    }

    func read() throws -> Anchor? {
        let current = try store.read()
        guard (current == nil) == installing else { throw CustodyFailure.continuity }
        observed = true
        return current
    }

    func replace(expected: UUID?, next: Anchor) throws {
        guard mayReplace, observed, installing == (expected == nil) else { throw CustodyFailure.continuity }
        if installing { _ = try index.reserve(slot: slot) }
        try store.replace(expected: expected, next: next)
        if installing { mayReplace = false }
        installing = false
    }

    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }
}

private struct NoSlot: AnchorStore {
    func read() throws -> Anchor? { throw CustodyFailure.unavailable }
    func replace(expected: UUID?, next: Anchor) throws { throw CustodyFailure.unavailable }
    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }
}

private struct ReplicaReply<Result: Decodable>: Decodable {
    let result: Result?
    let error: String?
}

// Transport and platform dependencies are internal. The signed adapter
// constructs these from the selected Session, never a runtime verifier.
struct ReplicaWorker {
    let identity: any CustodyIdentity
    let index: (CustodyBinding) throws -> CustodyIndex
    let anchor: (UUID) throws -> any AnchorStore

    private func invoke<Result: Decodable>(home: URL, binding: Data, port: UInt16,
        action: [String: Any], store: any AnchorStore, exchange: @escaping (UInt8, Data) throws -> Data,
        as: Result.Type) throws -> Result {
        guard port > 0 else { throw CustodyFailure.unavailable }
        let request = try JSONSerialization.data(withJSONObject: [
            "home": home.path, "binding": String(decoding: binding, as: UTF8.self),
            "port": port, "action": action
        ])
        let control = WorkerControl(request: request, exchange: exchange)
        do {
            try CustodyWorker.invoke(identity: identity, store: store, control: control)
            guard let bytes = control.response else { throw CustodyFailure.unavailable }
            let decoder = JSONDecoder()
            let reply = try decoder.decode(ReplicaReply<Result>.self, from: bytes)
            if let value = reply.result, reply.error == nil { return value }
            guard reply.result == nil, reply.error != nil else { throw CustodyFailure.continuity }
            throw try decoder.decode(ReplicaFailure.self, from: bytes)
        } catch let failure as ReplicaFailure {
            if failure.error == "unknown" { throw ProcessFailure.unknown(operation: nil) }
            throw failure
        } catch let failure as CustodyFailure where failure != .unavailable {
            throw failure
        } catch {
            if control.dispatched { throw ProcessFailure.unknown(operation: nil) }
            throw error
        }
    }

    static func binding(_ session: Session) throws -> CustodyBinding {
        _ = try session.status()
        guard let caps = session.capabilities, caps.rights.contains("write") else {
            throw CustodyFailure.unavailable
        }
        return try CustodyBinding(home: session.installation.home, workspace: caps.workspace,
                                  incarnation: caps.incarnation, person: caps.person, device: caps.device)
    }

    func perform(_ session: Session, port: UInt16, action: ReplicaAction) throws -> ReplicaStatus {
        let binding = try Self.binding(session)
        let fresh: Bool
        if case .enroll = action { fresh = true } else { fresh = false }
        let slot = try SelectedSlot(index: index(binding), installing: fresh, open: anchor)
        switch action {
        case .status, .checkKit, .updateKit, .enroll, .prepare(_, .some), .adopt: break
        default: slot.mayReplace = true
        }
        defer { session.invalidations.signal() }
        let status = try invoke(home: session.installation.home, binding: binding.material, port: port,
            action: action.description, store: slot, exchange: { kind, data in
                let result = try action.exchange(kind, data)
                if case .adopt = action, kind == 3, result == Data([1]) {
                    slot.mayReplace = true
                }
                if kind == 2, !result.isEmpty, result == data {
                    switch action {
                    case .enroll, .prepare(_, .some): slot.mayReplace = true
                    default: break
                    }
                }
                return result
            }, as: ReplicaStatus.self)
        if case .adopt(let generation, _) = action {
            guard slot.mayReplace, status.publishedGeneration == generation else {
                throw ProcessFailure.unknown(operation: nil)
            }
        }
        guard slot.observed, !slot.installing else { throw ProcessFailure.unknown(operation: nil) }
        return status
    }

    func retireLocal(_ session: Session) throws {
        let item = try index(Self.binding(session)).existing()
        try CustodyChannel.retire(store: anchor(item))
    }

    // Recovery has no authority over any existing slot or registration.
    // Restore a verified, isolated fork under a fresh registry identity.
    func recover(_ installation: Installation, port: UInt16, generation: UInt32,
                 kit: @escaping ReadSecret, ticket: @escaping ReadSecret,
                 approve: @escaping (RecoveryReview) throws -> Bool) throws -> Registration {
        struct Fork: Decodable { let forked: Bool }
        let home = installation.home
        let scope = try CustodyBinding.recovery(home: home)
        let id = UUID().uuidString.lowercased()
        let staging = home.appendingPathComponent(".recovery-\(id)", isDirectory: true)
        let files = FileManager.default
        try files.createDirectory(at: staging, withIntermediateDirectories: false,
                                  attributes: [.posixPermissions: 0o700])
        defer { try? files.removeItem(at: staging) }
        var approved = false
        let result = try invoke(home: home, binding: scope, port: port,
            action: ["method": "recover", "generation": generation, "staging": id], store: NoSlot(),
            exchange: { kind, data in
                switch (kind, data.isEmpty) {
                case (4, true): return try kit()
                case (5, true): return try ticket()
                case (3, false):
                    let view = try JSONDecoder().decode(RecoveryReview.self, from: data)
                    guard view.generation == generation, !view.includesTail else {
                        throw CustodyFailure.continuity
                    }
                    approved = try approve(view)
                    return approved ? Data([1]) : Data()
                default: throw CustodyFailure.continuity
                }
            }, as: Fork.self)
        guard approved, result.forked else { throw CustodyFailure.continuity }
        return try installation.openCopy(.backup, from: staging.appendingPathComponent("workspace.sqlite"))
    }
}
