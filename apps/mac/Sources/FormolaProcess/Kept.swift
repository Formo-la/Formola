import Foundation

/// Text this person wrote for an issue that was removed for good before it could be sent.
/// It waits on this device, for them alone, until they use it elsewhere or discard it.
public struct KeptText: Decodable, Equatable, Sendable {
    public let issue: String
    /// What the issue was called.
    public let key, title: String
    /// Set for the text of a comment. Otherwise the text is the issue's description.
    public let comment: String?
    public let body: String
}

extension Session {
    /// Everything that waits here, oldest first. Nothing about it leaves this device.
    public func kept() throws -> [KeptText] { try kept([:]) }

    /// Drops every text of one issue and returns what still waits.
    public func discardKept(issue: String) throws -> [KeptText] {
        guard canonicalUUID(issue) else { throw ProcessFailure.invalid }
        return try kept(["discard": .string(issue)])
    }

    private func kept(_ first: [String: Value]) throws -> [KeptText] {
        struct Page: Decodable {
            let items: [KeptText]
            let next: Int?
        }
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        let same: [String: Value] = ["incarnation": .string(caps.incarnation)]
        var page: Page = try device(.kept, same.merging(first) { _, new in new })
        var found = page.items
        while let next = page.next {
            guard next == found.count, !page.items.isEmpty else { throw ProcessFailure.incompatible }
            page = try device(.kept, same.merging(["from": .integer(Int64(next))]) { _, new in new })
            found += page.items
        }
        return found
    }
}
