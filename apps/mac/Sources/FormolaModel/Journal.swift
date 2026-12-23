import Foundation
import FormolaProcess

/// A write saved before it is sent, so a lost reply can be checked after a crash
/// or restart. The engine's receipt decides whether it happened. Never replayed
/// automatically.
public struct PendingWrite: Codable, Sendable, Identifiable, Equatable {
    public let op: String
    public let incarnation: String
    public let method: String
    public let params: [String: Value]
    public let summary: String
    public var id: String { op }
}

/// One private file per workspace in the profile directory.
final class Journal: @unchecked Sendable {
    private let url: URL
    private let lock = NSLock()

    init(directory: URL, workspace: String) {
        url = directory.appendingPathComponent("pending-\(workspace).json")
    }

    func load() -> [PendingWrite] {
        lock.withLock { read() }
    }

    struct WriteError: Error { let cause: any Error }

    func add(_ write: PendingWrite) throws {
        try lock.withLock {
            var items = read()
            items.append(write)
            try store(items)
        }
    }

    func remove(_ op: String) {
        lock.withLock {
            let items = read().filter { $0.op != op }
            try? store(items)
        }
    }

    private func read() -> [PendingWrite] {
        guard let data = try? Data(contentsOf: url) else { return [] }
        return (try? JSONDecoder().decode([PendingWrite].self, from: data)) ?? []
    }

    private func store(_ items: [PendingWrite]) throws {
        if items.isEmpty {
            try? FileManager.default.removeItem(at: url)
            return
        }
        let data = try JSONEncoder().encode(items)
        try data.write(to: url, options: [.atomic])
        try FileManager.default.setAttributes([.posixPermissions: 0o600], ofItemAtPath: url.path)
    }
}
