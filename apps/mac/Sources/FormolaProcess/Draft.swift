import Foundation

public enum DraftField: String, Decodable, Sendable, CaseIterable { case title, body }
public enum DraftTrigger: String, Sendable { case pause, enter, blur, close }

/// What stood in a field when its writer began. Rust keeps whatever is typed there, and
/// never lets it replace anything else without a choice.
public struct DraftSeen: Sendable, Equatable {
    public let text: String
    /// The digest `issue.get` gives of every version there. Nobody needs one for a text
    /// they have just saved themselves.
    public let observed: String?
    public init(_ text: String, observed: String? = nil) {
        self.text = text
        self.observed = observed
    }
}

/// Opaque generation is the local draft compare-and-set token. Base is the
/// revision the draft goes on from.
public struct DraftCheckpoint: Decodable, Sendable {
    public let generation: String?
    public let draft: Text?
    public let history: History?

    public struct History: Decodable, Sendable {
        public let items: [[String: Value]]
        public let truncated: Bool
    }

    public struct Text: Decodable, Sendable {
        public let base: String
        public let title: String
        public let body: String
        /// The fields somebody typed in that nothing has confirmed yet.
        public let unsaved: [DraftField]
        /// Of these, the ones written where something else stands by now.
        public let stale: [DraftField]
        public let composing: [DraftField]
        public let pending: [String: Value]?
        public let settled: Bool
        public let group: Group?
    }

    public struct Group: Decodable, Sendable {
        public let session: String
        public let field: DraftField
        public let before: String
        public let after: String
        public let sequence: String
        public let op: String
    }

    fileprivate func valid(issue: String, incarnation: String) -> Bool {
        guard let draft else { return generation == nil }
        guard generation.map(canonicalUUID) == true, canonicalUUID(draft.base) else { return false }
        if let group = draft.group {
            guard canonicalUUID(group.session), canonicalUUID(group.op),
                  decimal(group.sequence) != nil else { return false }
        }
        guard let pending = draft.pending else { return true }
        guard pending.count == 5, !draft.settled,
              pending["issue"] == .string(issue), pending["incarnation"] == .string(incarnation),
              pending["expected"] == .string(draft.base), pending["op"]?.string.map(canonicalUUID) == true,
              case let .object(patch) = pending["patch"], patch.count == 1,
              let field = patch.first, DraftField(rawValue: field.key) != nil, field.value.string != nil
        else { return false }
        return true
    }
}

public enum DraftAction: Sendable {
    case read
    case history(selected: String? = nil)
    /// `over` is needed unless text of theirs already waits in this field.
    case input(generation: String?, over: DraftSeen?, field: DraftField, text: String,
               composing: Bool, editedAt: UInt64, session: String? = nil)
    case submit(generation: String, field: DraftField, trigger: DraftTrigger, now: UInt64, op: String)
    case acknowledge(generation: String, op: String)
    case rejected(generation: String, op: String, unchanged: Failure)
    case escape(generation: String, field: DraftField)
    case discard(generation: String)

    fileprivate func parameters() throws -> [String: Value] {
        switch self {
        case .read: return ["action": .string("read")]
        case let .history(selected):
            var request = ["action": Value.string("history")]
            if let selected {
                guard canonicalUUID(selected) else { throw ProcessFailure.invalid }
                request["selected"] = .string(selected)
            }
            return request
        case let .input(generation, over, field, text, composing, editedAt, session):
            var input: [String: Value] = ["action": .string("input"),
                "generation": generation.map(Value.string) ?? .null,
                "field": .string(field.rawValue), "text": .string(text), "composing": .bool(composing),
                "editedAt": .string(String(editedAt))]
            if let over {
                input["over"] = .string(over.text)
                if let observed = over.observed { input["observed"] = .string(observed) }
            }
            if let session { input["session"] = .string(session) }
            return input
        case let .submit(generation, field, trigger, now, op):
            return ["action": .string("submit"), "generation": .string(generation),
                    "field": .string(field.rawValue), "trigger": .string(trigger.rawValue),
                    "now": .string(String(now)), "op": .string(op)]
        case let .acknowledge(generation, op):
            return ["action": .string("acknowledge"), "generation": .string(generation), "op": .string(op)]
        case let .rejected(generation, op, unchanged):
            guard unchanged.rejectedUpdate == op else { throw ProcessFailure.invalid }
            return ["action": .string("rejected"), "generation": .string(generation), "op": .string(op)]
        case let .escape(generation, field):
            return ["action": .string("escape"), "generation": .string(generation),
                    "field": .string(field.rawValue)]
        case let .discard(generation):
            return ["action": .string("discard"), "generation": .string(generation)]
        }
    }
}

extension Session {
    /// Trusted local checkpoint. Never put draft text or mutation input in argv.
    public func draft(issue: String, _ action: DraftAction = .read) throws -> DraftCheckpoint {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard canonicalUUID(issue) else { throw ProcessFailure.invalid }
        switch action {
        case .read, .history: break
        default:
            guard caps.rights.contains("write") else { throw ProcessFailure.incompatible }
        }
        var input = try action.parameters()
        input["v"] = .integer(1)
        input["incarnation"] = .string(caps.incarnation)
        input["issue"] = .string(issue)
        let result: DraftCheckpoint = try device(.draft, input)
        guard result.valid(issue: issue, incarnation: caps.incarnation)
        else {
            close()
            throw ProcessFailure.unknown(operation: input["op"]?.string)
        }
        if case .history = action {
            guard let history = result.history, result.draft == nil, history.items.count <= 100,
                  history.items.allSatisfy({ $0["issue"] == .string(issue) })
            else { throw ProcessFailure.invalid }
        } else if result.history != nil { throw ProcessFailure.invalid }
        return result
    }

    /// Read the durable intent without replay. The Rust acknowledgement
    /// checks the complete stored intent against the original operation.
    /// An absent receipt keeps the intent pending for explicit review.
    public func reconcileDraft(issue: String) throws -> DraftCheckpoint {
        let stored = try draft(issue: issue)
        guard let op = stored.draft?.pending?["op"]?.string,
              let generation = stored.generation else { return stored }
        do {
            return try draft(issue: issue, .acknowledge(generation: generation, op: op))
        } catch let failure as Failure where failure.code == "absent" && failure.outcome == "unchanged" {
            return stored
        }
    }

    /// Only after explicit review of this generation and operation. A racing
    /// receipt is safe because retries always retain the exact original bytes.
    public func retryDraft(issue: String, generation: String, operation: String) throws -> DraftCheckpoint {
        guard let caps = capabilities, caps.rights.contains("write"), caps.operations.contains("issue.update")
        else { throw ProcessFailure.incompatible }
        guard [issue, generation, operation].allSatisfy(canonicalUUID) else { throw ProcessFailure.invalid }
        // The store checks generation and exact operation under the private
        // lease, then dispatches the stored bytes and verifies the receipt.
        let result: DraftCheckpoint = try device(.commit, [
            "issue": .string(issue), "incarnation": .string(caps.incarnation),
            "generation": .string(generation), "op": .string(operation)
        ])
        guard result.valid(issue: issue, incarnation: caps.incarnation), result.generation != generation,
              result.draft?.pending == nil, result.history == nil
        else {
            close()
            throw ProcessFailure.unknown(operation: operation)
        }
        return result
    }

    /// Dispatch only a freshly persisted intent. A prior pending op is returned
    /// unchanged for reconciliation. Draft transitions, grouping and receipt
    /// evidence are handled by Rust, including when input races a confirmation.
    public func commitDraft(issue: String, generation: String, field: DraftField,
                            trigger: DraftTrigger, now: UInt64) throws -> DraftCheckpoint {
        guard let caps = capabilities, caps.rights.contains("write"), caps.operations.contains("issue.update")
        else { throw ProcessFailure.incompatible }
        let op = UUID().uuidString.lowercased()
        let submitted = try draft(issue: issue, .submit(generation: generation, field: field,
                                                        trigger: trigger, now: now, op: op))
        guard submitted.draft?.pending?["op"] == .string(op),
              let token = submitted.generation else { return submitted }
        return try retryDraft(issue: issue, generation: token, operation: op)
    }
}
