import Foundation

// What the app and its private worker say to each other. The worker owns every
// rule. These types only name its questions, answers and results.

/// The service that keeps encrypted copies: a person's own server, or Formola's
/// relay together with the account service that admits people to it.
package enum SyncServer: Equatable, Sendable {
    case own(String)
    case hosted(accounts: String, relay: String)

    package var isHosted: Bool { if case .hosted = self { true } else { false } }

    var body: Value {
        switch self {
        case .own(let origin): .object(["own": .string(origin)])
        case .hosted(let accounts, let relay):
            .object(["hosted": .object(["accounts": .string(accounts), "relay": .string(relay)])])
        }
    }
}

/// Everything one shared workspace can be asked to do on this device.
package enum SyncAction: Equatable, Sendable {
    case status, activate, finish, signOut, relink, retire
    case enroll(label: String, team: Bool = false)
    case sync(once: Bool)
    case pause(Bool)
    case adopt(generation: Int)
    case confirmRecipients(generation: Int, head: Int)
    case offer(person: String?, name: String)
    case refreshOffer, reviewOffer, closeOffer
    case approve(person: String?, name: String, request: String)
    case invite(person: String?, name: String, recipient: String? = nil)
    case remove(devices: [String], rotate: Bool)
    case rotateKit, checkKit, updateKit

    /// `again` says this workspace already has a protected slot, from a group that
    /// ended or from a set-up that stopped halfway.
    func body(again: Bool = false) -> Value {
        switch self {
        case .status: .string("status")
        case .activate: .string("activate")
        case .finish: .string("finish")
        case .signOut: .string("signOut")
        case .relink: .string("relink")
        case .retire: .string("retire")
        case .rotateKit: .string("rotateKit")
        case .checkKit: .string("checkKit")
        case .updateKit: .string("updateKit")
        case .enroll(let label, let team):
            .object(["enroll": .object(["label": .string(label), "team": .bool(team), "again": .bool(again)])])
        case .sync(let once): .object(["sync": .object(["once": .bool(once)])])
        case .pause(let value): .object(["pause": .object(["value": .bool(value)])])
        case .adopt(let generation): .object(["adopt": .object(["generation": .integer(Int64(generation))])])
        case .confirmRecipients(let generation, let head):
            .object(["confirmRecipients": .object(["generation": .integer(Int64(generation)),
                                                   "head": .integer(Int64(head))])])
        case .offer(let person, let name):
            .object(["offer": .object(["person": person.map(Value.string) ?? .null, "name": .string(name)])])
        case .refreshOffer: .string("refreshOffer")
        case .reviewOffer: .string("reviewOffer")
        case .closeOffer: .string("closeOffer")
        case .approve(let person, let name, let request):
            .object(["approve": .object(["person": person.map(Value.string) ?? .null,
                                         "name": .string(name), "request": .string(request)])])
        case .invite(let person, let name, let recipient):
            .object(["invite": .object(["person": person.map(Value.string) ?? .null, "name": .string(name),
                                        "recipient": recipient.map(Value.string) ?? .null])])
        case .remove(let devices, let rotate):
            .object(["remove": .object(["devices": .array(devices.map(Value.string)), "rotate": .bool(rotate)])])
        }
    }
}

/// The optional account of this installation. None of these opens a workspace.
package enum AccountAction: Equatable, Sendable {
    case signIn
    /// Without `ask`, only what this Mac keeps. Nothing is sent.
    case show(ask: Bool)
    case revokeSession(String)

    var body: Value {
        switch self {
        case .signIn: .string("signIn")
        case .show(let ask): .object(["account": .object(["ask": .bool(ask)])])
        case .revokeSession(let id): .object(["revokeSession": .object(["id": .string(id)])])
        }
    }
}

/// What a run is doing now. `seconds` is how long the invitation still lasts.
package enum SyncStep: Equatable, Sendable, Decodable {
    case working, adding, admitting, opening, sending, syncing, finishing
    /// A new set-up first ends what an earlier one left on its server.
    case ending
    case invited(invitation: String, code: String, seconds: Int)
    case arrived(seconds: Int)
    case greeting(seconds: Int)
    case answered(seconds: Int)
    case kit(handle: String, origin: String, generation: Int)
    case code(url: String, code: String, expires: Int)

    private enum Key: CodingKey { case step, invitation, code, seconds, handle, origin, generation, url, expires }

    package init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) throws -> String { try fields.decode(String.self, forKey: key) }
        func number(_ key: Key) throws -> Int { try fields.decode(Int.self, forKey: key) }
        switch try text(.step) {
        case "adding": self = .adding
        case "admitting": self = .admitting
        case "opening": self = .opening
        case "sending": self = .sending
        case "syncing": self = .syncing
        case "finishing": self = .finishing
        case "ending": self = .ending
        case "invited": self = try .invited(invitation: text(.invitation), code: text(.code), seconds: number(.seconds))
        case "arrived": self = try .arrived(seconds: number(.seconds))
        case "greeting": self = try .greeting(seconds: number(.seconds))
        case "answered": self = try .answered(seconds: number(.seconds))
        case "kit": self = try .kit(handle: text(.handle), origin: text(.origin), generation: number(.generation))
        case "code": self = try .code(url: text(.url), code: text(.code), expires: number(.expires))
        // A later worker may name something this build has no words for.
        default: self = .working
        }
    }
}

/// Something only a person can agree to. No answer means no.
package enum SyncReview: Equatable, Sendable, Decodable {
    /// Six words both screens show, and who and what they admit.
    package struct Words: Decodable, Equatable, Sendable {
        package let words: [String]
        package let workspace, label, name, handle, origin: String
        package let person: String?
        package let seconds: Int
    }
    /// Who receives this device's unsent work after the group changed.
    package struct Recipients: Decodable, Equatable, Sendable {
        package let generation, previous, seconds, localHead, unsent, acknowledged: Int
        package let handle: String
        package let members: [SyncStatus.Member]
    }
    /// The one finished copy a recovery key opens. Later edits are not in it.
    package struct Recovery: Decodable, Equatable, Sendable {
        package let name, handle: String
        package let generation, seconds: Int
        package let gap, includesTail: Bool
    }
    /// Who GitHub says is signing in. The name is a proposal and never stored.
    package struct Account: Decodable, Equatable, Sendable {
        package let account: String
        package let login, name: String?
        package let revoked: Bool
    }
    package struct Admission: Decodable, Equatable, Sendable {
        package let workspace, title, name, origin: String
        /// Present when the owner is about to grant a device access.
        package let label: String?
    }
    case admission(Admission)
    case words(Words), recipients(Recipients), recovery(Recovery), account(Account)

    private enum Key: CodingKey { case review }
    package init(from decoder: Decoder) throws {
        switch try decoder.container(keyedBy: Key.self).decode(String.self, forKey: .review) {
        case "admission": self = try .admission(Admission(from: decoder))
        case "words": self = try .words(Words(from: decoder))
        case "recipients": self = try .recipients(Recipients(from: decoder))
        case "recovery": self = try .recovery(Recovery(from: decoder))
        case "account": self = try .account(Account(from: decoder))
        default: throw CustodyFailure.continuity
        }
    }
}

/// One shared workspace as this device last verified it.
package struct SyncStatus: Decodable, Equatable, Sendable {
    package struct Member: Decodable, Equatable, Sendable, Identifiable {
        package let device, person: String
        package let label: String?
        package let owner: Bool
        package var id: String { device }
    }
    package struct Progress: Decodable, Equatable, Sendable {
        /// `held` means that only the owner's device can let more changes in.
        package enum State: String, Decodable, Sendable { case current, more, review, unfinished, held }
        package let state: State
        package let generation, position: Int?
    }
    /// Whom an unfinished change to the group brings in, or takes out all at once. Until the
    /// server has it, a device on its way out can still read what is written.
    package enum Change: Decodable, Equatable, Sendable {
        case adds(Member), removes([Member])

        private enum Key: CodingKey { case adds, removes }
        package init(from decoder: Decoder) throws {
            let fields = try decoder.container(keyedBy: Key.self)
            if let member = try fields.decodeIfPresent(Member.self, forKey: .adds) { self = .adds(member) }
            else { self = .removes(try fields.decode([Member].self, forKey: .removes)) }
        }
    }
    /// The group, with whoever is still on the way in or out.
    package var everyone: [Member] {
        let moving = switch change {
        case .adds(let member)?: [member]
        case .removes(let members)?: members
        case nil: [Member]()
        }
        return members + moving.filter { member in !members.contains { $0.device == member.device } }
    }
    package func isComing(_ device: String) -> Bool {
        if case .adds(let member)? = change { member.device == device } else { false }
    }
    package func isLeaving(_ device: String) -> Bool {
        if case .removes(let members)? = change { members.contains { $0.device == device } } else { false }
    }
    /// The owner's own device never goes. Another one can, unless it is just coming in or
    /// on its way out already.
    package func canRemove(_ member: Member) -> Bool {
        !member.owner && !isComing(member.device) && (stopped || !isLeaving(member.device))
    }
    package let handle, origin: String
    package struct Offer: Decodable, Equatable, Sendable {
        package enum State: String, Decodable, Sendable { case opening, waiting, review, delivery, sent, expired }
        package let state: State
        package let link, person, label: String?
        package let name: String
        package let expires: Int
    }
    package let offer: Offer?
    package let privateInvitation, invitedDevice: String?
    /// The account on Formola's service it was set up with. Nil on a server of one's own.
    package let account: String?
    package let owner, paused, unlinked, retired: Bool
    package let preparedAppend, checkpointPending, rotationPending: Bool
    package let change: Change?
    /// Someone here took that change back, and the server hasn't said yet whether it
    /// already had it.
    package let stopped: Bool
    /// The person lost the only file of the key that opens the newest copy.
    package let keyLost: Bool
    /// Counts the recovery keys that came into use. Only the owner's device knows it.
    package let keyVersion: Int?
    package let members: [Member]
    package let deviceLimit, tailFrames: Int?
    package let pending, publishedGeneration: Int
    package let recipientReviewHead, publishedSeconds: Int?
    package let progress: Progress?
    /// Issues where two devices changed the same thing, as of this run.
    package struct Conflicts: Decodable, Equatable, Sendable {
        package struct Issue: Decodable, Equatable, Sendable, Identifiable {
            package let issue, key: String
            package var id: String { issue }
        }
        package let total: Int
        package let first: [Issue]
    }
    package let conflicts: Conflicts?
    /// Only after comparing a saved recovery key: the newest copy it can vouch for by
    /// itself. A lower number than `publishedGeneration` calls for an updated file.
    package let verifiedKitFloor: Int?

    package var hosted: Bool { account != nil }
}

package struct ServerCheck: Decodable, Equatable, Sendable {
    package let origin: String
    /// Whether this server also takes sixteen devices.
    package let team: Bool
}

package struct DeviceRequest: Decodable, Equatable, Sendable {
    package let link, label: String
    package let expires: Int
}

package struct InvitationFacts: Decodable, Equatable, Sendable {
    package let origin, handle: String?
    package let title, name: String?
    package let hosted: Bool?
    package let expires: Int?
}

/// The worker retains the private reply, never the recipient's clipboard.
package struct PendingInvite: Decodable, Equatable, Sendable {
    package let invitation, origin, handle: String
    package let hosted, ready: Bool
    package let expires: Int
}

package struct AccountSession: Decodable, Equatable, Sendable, Identifiable {
    package let id: String
    package let issued, expires: Int
    package let current: Bool?
}

package struct AccountFacts: Decodable, Equatable, Sendable {
    package struct Identity: Decodable, Equatable, Sendable {
        package let id: String
        package let login: String?
        package let expires: Int
        package let accounts, relay: String
    }
    package struct Workspace: Decodable, Equatable, Sendable, Identifiable {
        package let handle: String
        package let owner: Bool
        package let devices: Int
        package var id: String { handle }
    }
    package struct Invitation: Decodable, Equatable, Sendable, Identifiable {
        package let handle: String
        package let expires: Int
        package var id: String { handle }
    }
    package let account: Identity?
    /// The rest is there only after asking the service.
    package let workspaces: [Workspace]?
    package let invitations: [Invitation]?
    package let sessions: [AccountSession]?
    package let available: Bool?
}

/// What stands in the way of closing an account. Closing never deletes local work.
package struct AccountClosure: Decodable, Equatable, Sendable {
    package let closed: Bool
    /// Synchronized workspaces this account still owns.
    package let owned: Int
    /// Whether published copies are still online, and whether the sign-in is recent enough.
    package let copies, fresh: Bool
}

/// Why a run did not do what was asked. `unknown` means it may have.
package struct SyncFailure: Error, Equatable, Sendable, Decodable {
    package enum Reason: String, Sendable, Decodable {
        case authentication, cancelled, conflict, continuity, crypto, domain, expired, incompatible, invalid
        case limit, offline, paused, review, revoked, storage, throttled, unknown, untrusted
        /// What the server sent doesn't fit what this Mac knows, so none of it was used.
        case unverified
        /// An earlier run of this Mac still holds the workspace for a moment.
        case busy
        /// A first set-up stopped before anything was stored or sent.
        case waiting
        /// Formola's service knows nobody with the account code someone typed.
        case recipient
        /// The owner's next change came before this Mac had the copy it was let in with, and
        /// the server keeps only the newest one.
        case missed
        /// One encrypted copy can't hold the workspace, whatever server it is for.
        case large
        /// This Mac's own side: the protected storage is locked, or the worker can't be verified or started.
        case locked, unavailable
        /// This Mac already has the workspace the invitation is for.
        case present
        /// The chosen file isn't a recovery key, holds another one than the change needs, is
        /// already there, or is where others could change it.
        case kit, kitOther, kitExists, kitPlace, invitationSize
    }
    package let reason: Reason
    /// How long the server wants to be left alone, if it said.
    package let seconds: Int?
    /// Which workspace is already here, for `present`.
    package let workspace: String?

    package init(_ reason: Reason, seconds: Int? = nil, workspace: String? = nil) {
        self.reason = reason
        self.seconds = seconds
        self.workspace = workspace
    }

    private enum Key: CodingKey { case error, code, seconds }
    package init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Key.self)
        let error = try fields.decode(String.self, forKey: .error)
        // Two refusals of this Mac's own store say more than that it refused.
        let code = error == "domain" ? try fields.decodeIfPresent(String.self, forKey: .code) : nil
        reason = switch code {
        case "invitation_size": .invitationSize
        case "busy": .busy
        case "storage": .storage
        // Every reason comes from this build's own worker, so an unknown one is a mismatch.
        default: Reason(rawValue: error) ?? .incompatible
        }
        // Zero says that the server named no time, and nobody waits for more than a day.
        seconds = try fields.decodeIfPresent(UInt64.self, forKey: .seconds)
            .flatMap { $0 == 0 ? nil : Int(min($0, 86_400)) }
        workspace = nil
    }
}
