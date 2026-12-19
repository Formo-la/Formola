import Foundation

/// A pasted address names two records. It grants no capability and cannot
/// select a workspace, open an external program or start an enrollment.
public struct PrivateLink: Sendable, Equatable {
    public let workspace: String
    public let issue: String

    public init?(_ input: String) {
        let prefix = "https://app.formo.la/open#"
        guard input.utf8.count == prefix.utf8.count + 73, input.hasPrefix(prefix) else { return nil }
        let ids = input.dropFirst(prefix.count).split(separator: "/", omittingEmptySubsequences: false)
        guard ids.count == 2 else { return nil }
        workspace = String(ids[0])
        issue = String(ids[1])
        guard canonicalUUID(workspace), canonicalUUID(issue) else { return nil }
    }
}

extension Session {
    /// Require an already selected, readable workspace and an actual local
    /// record. An unavailable destination reveals no membership information.
    public func resolvePrivateLink(_ input: String) -> PrivateLink? {
        guard let target = PrivateLink(input), target.workspace == capabilities?.workspace,
              let result = try? request("issue.get", ["issue": .string(target.issue)], as: Value.self),
              result["issue"] == .string(target.issue) else { return nil }
        return target
    }
}
