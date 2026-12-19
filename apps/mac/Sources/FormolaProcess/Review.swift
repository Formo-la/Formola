import Foundation

public struct CopyPreview: Decodable, Sendable {
    public let text: String
    public let provisional: Bool
    public let historyTruncated: Bool
}

public struct UndoIntent: Equatable, Sendable {
    public let issue: String
    public let original: String
    public let op: String

    public init(issue: String, original: String, op: String) {
        self.issue = issue
        self.original = original
        self.op = op
    }
}

public enum UndoProposal: Sendable {
    case command(UndoIntent, method: String, params: [String: Value])
    case unavailable(UndoIntent, code: String)
}

extension Session {
    /// An explicit history limit selects the broader Copy for AI preview.
    /// This method never reads or writes the clipboard or contacts a provider.
    public func copyPreview(issue: String, expected: String, viewSequence: String,
                            historyLimit: Int? = nil) throws -> CopyPreview {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard canonicalUUID(issue), canonicalUUID(expected), decimal(viewSequence) != nil
        else { throw ProcessFailure.invalid }
        var input: [String: Value] = ["issue": .string(issue), "expected": .string(expected),
                                      "viewSequence": .string(viewSequence)]
        if let historyLimit {
            guard (1...100).contains(historyLimit) else { throw ProcessFailure.invalid }
            input["historyLimit"] = .integer(Int64(historyLimit))
        }
        return try installation.once(["copy-preview", "--workspace", caps.workspace], input: input)
    }

    /// Obtain per-issue proposals only. Review each inverse and retain its
    /// exact operation before dispatching it through the ordinary session.
    public func prepareUndo(_ intents: [UndoIntent]) throws -> [UndoProposal] {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard caps.rights.contains("write") else { throw ProcessFailure.incompatible }
        guard (1...100).contains(intents.count) else { throw ProcessFailure.invalid }
        let items = try intents.map { intent -> Value in
            guard [intent.issue, intent.original, intent.op].allSatisfy(canonicalUUID)
            else { throw ProcessFailure.invalid }
            return .object(["issue": .string(intent.issue), "original": .string(intent.original),
                            "op": .string(intent.op)])
        }
        let input: [String: Value] = ["incarnation": .string(caps.incarnation), "items": .array(items)]
        let result: Value = try installation.once(["prepare-undo", "--workspace", caps.workspace], input: input)
        guard case let .array(rows) = result["items"], rows.count == intents.count
        else { throw ProcessFailure.incompatible }
        return try zip(intents, rows).map { intent, row in
            guard row["issue"] == .string(intent.issue), row["original"] == .string(intent.original),
                  row["op"] == .string(intent.op) else { throw ProcessFailure.incompatible }
            if let error = row["error"] {
                guard row["command"] == nil, let code = error.string,
                      code == "unknown" || Failure.codes.contains(code)
                else { throw ProcessFailure.incompatible }
                return .unavailable(intent, code: code)
            }
            guard let command = row["command"], let method = command["method"]?.string,
                  ["issue.update", "issue.delete", "issue.restore"].contains(method),
                  caps.operations.contains(method), case let .object(params) = command["params"],
                  params["op"] == .string(intent.op), params["issue"] == .string(intent.issue),
                  params["incarnation"] == .string(caps.incarnation),
                  params["expected"]?.string.map(canonicalUUID) == true
            else { throw ProcessFailure.incompatible }
            return .command(intent, method: method, params: params)
        }
    }
}
