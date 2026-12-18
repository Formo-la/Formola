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
}

public enum ProcessFailure: Error {
    case untrusted, unavailable, incompatible, invalid, unknown(operation: String?)
}

public struct Capabilities: Decodable, Sendable {
    public let workspace: String
    public let incarnation: String
    public let person: String
    public let device: String
    public let changeCursor: String
    public let operations: Set<String>
    public let rights: Set<String>
    public let major: Int
    public let minor: Int
    public let schema: Schema
    public let limits: Limits
    public struct Limits: Decodable, Sendable, Equatable {
        public let frameBytes: Int
        public let depth: Int
        public let timeoutMs: Int
        public let page: Int
        public let inFlight: Int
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
    let id: String?
    let result: R?
    let error: Failure?
    let receipt: Receipt?
    private enum Key: String, CodingKey { case v, id, result, error, method, params, op, items }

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
                case "issue.get":
                    _ = try fields.decode(StatusField.self, forKey: .result)
                case "issue.list", "plan.list":
                    _ = try object.decode([StatusField].self, forKey: .items)
                default: break
                }
            }
            result = try fields.decode(R.self, forKey: .result)
            receipt = object.contains(.op) ? try? fields.decode(Receipt.self, forKey: .result) : nil
            error = nil
        } else {
            result = nil
            receipt = nil
            error = try fields.decode(Failure.self, forKey: .error)
        }
    }
}

func canonicalUUID(_ text: String) -> Bool {
    guard let value = UUID(uuidString: text) else { return false }
    return value.uuidString.lowercased() == text &&
        value.uuid.6 >> 4 == 4 && value.uuid.8 >> 6 == 2
}

// Foundation accepts duplicate keys (including escapes) and can skip an
// unknown subtree entirely. Bound nesting and check names before decoding.
// Leave JSON syntax, number parsing and actual field types to JSONDecoder.
func checkedReply<R: Decodable>(_ frame: Data, id: String, operation: String?, method: String = "", as: R.Type) throws -> R {
    guard frame.count <= 262_144, frame.last == 10, !frame.dropLast().contains(10),
          !frame.contains(0), String(data: frame, encoding: .utf8) != nil
    else { throw ProcessFailure.incompatible }
    let decoder = JSONDecoder()
    if let key = CodingUserInfoKey(rawValue: "formola.method") { decoder.userInfo[key] = method }
    var keys: [Set<String>] = []
    var offset = frame.startIndex
    while offset < frame.endIndex {
        let byte = frame[offset]
        offset += 1
        switch byte {
        case 91, 123: // [ or {
            guard keys.count < 16 else { throw ProcessFailure.incompatible }
            keys.append([])
        case 93, 125:
            guard keys.popLast() != nil else { throw ProcessFailure.incompatible }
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
    let reply = try decoder.decode(Reply<R>.self, from: frame)
    guard reply.v == 2, reply.id == id else { throw ProcessFailure.incompatible }
    if let failure = reply.error {
        guard Failure.codes.contains(failure.code),
              ["unchanged", "unknown"].contains(failure.outcome),
              !failure.retryable || (failure.outcome == "unchanged" && failure.code == "busy")
        else { throw ProcessFailure.incompatible }
        throw failure
    }
    guard let result = reply.result else { throw ProcessFailure.incompatible }
    if let operation {
        guard let receipt = reply.receipt, receipt.op == operation, receipt.durability == "local",
              canonicalUUID(operation), canonicalUUID(receipt.revision)
        else { throw ProcessFailure.incompatible }
    }
    return result
}
