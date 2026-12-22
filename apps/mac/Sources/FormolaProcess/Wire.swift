import Foundation

/// JSON values for versioned params and extensible read projections.
/// The engine validates the operation and returns durable state.
public enum Value: Codable, Sendable, Equatable {
    case null, bool(Bool), integer(Int64), string(String), array([Value]), object([String: Value])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let i = try? c.decode(Int64.self) { self = .integer(i) }
        else if let s = try? c.decode(String.self) { self = .string(s) }
        else if let a = try? c.decode([Value].self) { self = .array(a) }
        else { self = .object(try c.decode([String: Value].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case let .bool(b): try c.encode(b)
        case let .integer(i): try c.encode(i)
        case let .string(s): try c.encode(s)
        case let .array(a): try c.encode(a)
        case let .object(o): try c.encode(o)
        }
    }

    public subscript(_ key: String) -> Value? {
        if case .object(let fields) = self { return fields[key] }
        return nil
    }

    public var string: String? {
        if case .string(let s) = self { return s }
        return nil
    }
}

public struct Failure: Error, Decodable, Sendable {
    static let codes: Set<String> = [
        "invalid", "limit", "unsupported", "absent", "stale", "conflict", "cursor_reset",
        "op_reused", "denied", "read_only", "busy", "timeout", "cancelled", "unavailable",
        "storage", "incompatible", "internal", "key_exhausted"
    ]
    public let code: String
    public let outcome: String
    public let recovery: String
    public let retryable: Bool

    // Bound here after matching the in-flight call. A missing operation.get
    // receipt must never count as evidence of an unchanged issue.update.
    private enum CodingKeys: CodingKey { case code, outcome, recovery, retryable }
    fileprivate(set) var rejectedUpdate: String?

    var exitStatus: Int32 {
        switch code {
        case "invalid", "limit", "unsupported": 2
        case "absent": 3
        case "stale", "conflict", "cursor_reset", "op_reused": 4
        case "denied", "read_only": 5
        case "busy", "timeout", "cancelled", "unavailable": 6
        default: 7
        }
    }

    var valid: Bool {
        guard Self.codes.contains(code) else { return false }
        if outcome == "unknown" { return !retryable && recovery == "check_receipt" }
        guard outcome == "unchanged", retryable == (code == "busy") else { return false }
        let expected = switch code {
        case "busy": "backoff"
        case "op_reused": "inspect_intent"
        case "stale", "cursor_reset", "absent": "reread"
        case "conflict": "compare"
        case "denied", "read_only": "review_access"
        case "incompatible", "unsupported": "negotiate"
        case "storage", "key_exhausted", "internal": "recover"
        case "unavailable", "timeout", "cancelled": "check_status"
        default: "correct_request"
        }
        return recovery == expected
    }
}

public enum ProcessFailure: Error {
    case untrusted, unavailable, incompatible, invalid, unknown(operation: String?)
}

public struct Capabilities: Decodable, Sendable {
    public let v: Int
    public let person: String
    public let device: String
    public let limits: Limits

    public struct Limits: Decodable, Sendable {
        public let frameBytes: Int
        public let depth: Int
        public let page: Int
        public let timeoutMs: Int
        public let inFlight: Int

        var compatible: Bool {
            frameBytes == Child.frameBytes && depth == 16 && page == 100 &&
                timeoutMs == 30_000 && inFlight == 1
        }
    }

    public let workspace: String
    public let incarnation: String
    public let changeCursor: String
    public let operations: Set<String>
    public let rights: Set<String>
    public let major: Int
    public let minor: Int
    public let schema: Schema
    public let views: Schema?

    /// A missing or unfamiliar extension leaves the original v2 list usable.
    public var supportsViews: Bool {
        operations.contains("view.list") &&
            views?.id == "urn:formola:local:2:views:1" &&
            views?.sha256 == Session.viewsDigest
    }

    public struct Schema: Decodable, Sendable {
        public let id: String
        public let sha256: String
    }
}

public struct Receipt: Decodable, Sendable {
    public let op: String
    public let revision: String
    public let changed: [String]
    public let durability: String
}

enum DeviceAction: String { case draft, commit, copy = "copy-preview", undo = "prepare-undo", kept }

struct DevicePacket: Encodable {
    let device = 1
    let id: String
    let action: String
    let input: [String: Value]
}

struct Packet: Encodable {
    let v = 2
    let id: String
    let method: String
    let params: [String: Value]
    let timeoutMs: Int
}

public enum KnownStatus: String, Decodable, CaseIterable, Sendable {
    case backlog, todo, progress, review, done, canceled
}
private struct StatusField: Decodable { let status: KnownStatus }

struct Reply<R: Decodable>: Decodable {
    let v: Int
    let id: String
    let result: R?
    let error: Failure?
    let receipt: Receipt?
    private enum Key: String, CodingKey {
        case v, id, result, error, method, params, op, items, generation, draft, pending, next, selected
    }

    init(from decoder: Decoder) throws {
        let fields = try decoder.container(keyedBy: Key.self)
        guard fields.contains(.result) != fields.contains(.error),
              !fields.contains(.method), !fields.contains(.params)
        else { throw ProcessFailure.incompatible }
        v = try fields.decode(Int.self, forKey: .v)
        id = try fields.decode(String.self, forKey: .id)
        if fields.contains(.result) {
            let object = try fields.nestedContainer(keyedBy: Key.self, forKey: .result)
            if let key = CodingUserInfoKey(rawValue: "formola.method"),
               let method = decoder.userInfo[key] as? String {
                switch method {
                case "draft", "commit":
                    guard object.contains(.generation), object.contains(.draft)
                    else { throw ProcessFailure.incompatible }
                    if try !object.decodeNil(forKey: .draft) {
                        let draft = try object.nestedContainer(keyedBy: Key.self, forKey: .draft)
                        guard draft.contains(.pending) else { throw ProcessFailure.incompatible }
                    }
                case "changes.list", "workspace.list":
                    guard object.contains(.next), method != "workspace.list" || object.contains(.selected)
                    else { throw ProcessFailure.incompatible }
                case "issue.get":
                    _ = try fields.decode(StatusField.self, forKey: .result)
                case "issue.list", "plan.list":
                    _ = try object.decode([StatusField].self, forKey: .items)
                default: break
                }
            }
            result = try fields.decode(R.self, forKey: .result)
            receipt = (result as? Receipt) ??
                (object.contains(.op) ? try? fields.decode(Receipt.self, forKey: .result) : nil)
            error = nil
        } else {
            result = nil
            receipt = nil
            error = try fields.decode(Failure.self, forKey: .error)
        }
    }
}

func validCursor(_ value: String) -> Bool {
    (1...512).contains(value.utf8.count) && !value.utf8.contains(0)
}

func decimal(_ value: String) -> UInt64? {
    guard let parsed = UInt64(value), String(parsed) == value else { return nil }
    return parsed
}

func canonicalUUID(_ text: String) -> Bool {
    guard let value = UUID(uuidString: text) else { return false }
    return value.uuidString.lowercased() == text &&
        value.uuid.6 >> 4 == 4 && value.uuid.8 >> 6 == 2
}

// Foundation accepts duplicate keys (including escapes) and can skip an
// unknown subtree entirely. Bound nesting and check names before decoding.
// Leave JSON syntax, number parsing and actual field types to JSONDecoder.
func checkJSON(_ frame: Data, integersOnly: Bool = false) throws {
    guard !frame.contains(0), String(data: frame, encoding: .utf8) != nil
    else { throw ProcessFailure.incompatible }
    let decoder = JSONDecoder()
    var last: UInt8 = 0
    var keys: [Set<String>] = []
    var offset = frame.startIndex
    while offset < frame.endIndex {
        let byte = frame[offset]
        offset += 1
        if byte == 32 || byte == 9 || byte == 13 || byte == 10 { continue }
        if integersOnly && (byte == 46 || ((byte == 69 || byte == 101) && (48...57).contains(last))) {
            throw ProcessFailure.incompatible
        }
        defer { last = byte }
        switch byte {
        case 91, 123: // [ or {
            guard keys.count < 16 else { throw ProcessFailure.incompatible }
            keys.append([])
        case 93, 125:
            guard last != 44, keys.popLast() != nil else { throw ProcessFailure.incompatible }
        case 34:
            let start = offset - 1
            var escaped = false
            while offset < frame.endIndex && frame[offset] != 34 {
                if frame[offset] == 92 {
                    escaped = true
                    offset += 1
                }
                offset += 1
            }
            guard offset < frame.endIndex else { throw ProcessFailure.incompatible }
            offset += 1
            let end = offset
            while offset < frame.endIndex && (frame[offset] == 32 || frame[offset] == 9 || frame[offset] == 13) {
                offset += 1
            }
            let isKey = offset < frame.endIndex && frame[offset] == 58
            if isKey || escaped {
                let name = escaped ? try decoder.decode(String.self, from: frame[start..<end])
                    : String(decoding: frame[(start + 1)..<(end - 1)], as: UTF8.self)
                if isKey {
                    guard !keys.isEmpty, keys[keys.count - 1].insert(name).inserted
                    else { throw ProcessFailure.incompatible }
                }
            }
        default: break
        }
    }
    guard keys.isEmpty else { throw ProcessFailure.incompatible }
}

func checkedReply<R: Decodable>(_ frame: Data, id: String?, operation: String?, method: String = "", as: R.Type) throws -> R {
    guard frame.count <= 262_144, frame.last == 10, !frame.dropLast().contains(10)
    else { throw ProcessFailure.incompatible }
    try checkJSON(frame)
    let decoder = JSONDecoder()
    if let key = CodingUserInfoKey(rawValue: "formola.method") { decoder.userInfo[key] = method }
    let reply = try decoder.decode(Reply<R>.self, from: frame)
    guard reply.v == 2, (id == nil || reply.id == id), (1...64).contains(reply.id.utf8.count),
          reply.id.utf8.allSatisfy({ (48...57).contains($0) || (65...90).contains($0) || (97...122).contains($0) })
    else { throw ProcessFailure.incompatible }
    if var failure = reply.error {
        guard failure.valid else { throw ProcessFailure.incompatible }
        if method == "issue.update" && failure.outcome == "unchanged" { failure.rejectedUpdate = operation }
        throw failure
    }
    guard let result = reply.result else { throw ProcessFailure.incompatible }
    if let operation {
        guard let receipt = reply.receipt, receipt.op == operation, receipt.durability == "local",
              canonicalUUID(operation), canonicalUUID(receipt.revision),
              method != "commit" || (result as? DraftCheckpoint)?.draft?.base == receipt.revision
        else { throw ProcessFailure.incompatible }
    }
    return result
}
