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
    public let changeCursor: String
    public let operations: Set<String>
    public let rights: Set<String>
    public let major: Int
    public let minor: Int
    public let schema: Schema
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

struct Reply<R: Decodable>: Decodable {
    let v: Int
    let id: String?
    let result: R?
    let error: Failure?
}
