import Foundation
#if os(macOS)
import Darwin
#endif

/// Conflated notices. A notice never contains issue data and never authorizes a write.
public final class Invalidations: Sendable {
    public let stream: AsyncStream<Void>
    private let sender: AsyncStream<Void>.Continuation

    public init() {
        (stream, sender) = AsyncStream.makeStream(of: Void.self, bufferingPolicy: .bufferingNewest(1))
    }
    public func signal() { sender.yield(()) }
    public func finish() { sender.finish() }
    deinit { sender.finish() }
}

#if os(macOS)
/// Watch the private registry directory. Floor-file replacements and registry changes
/// invalidate all open sessions. Missed events are repaired on explicit refresh.
public final class RegistryWatch {
    private let source: DispatchSourceFileSystemObject
    public init(home: URL, sink: Invalidations) throws {
        let fd = open(home.path, O_EVTONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw ProcessFailure.unavailable }
        let channel = DispatchSource.makeFileSystemObjectSource(
            fileDescriptor: fd, eventMask: [.delete, .rename, .write, .revoke],
            queue: .global(qos: .utility))
        channel.setCancelHandler { Darwin.close(fd) }
        channel.setEventHandler { sink.signal() }
        source = channel
        source.activate()
    }
    deinit { source.cancel() }
}
#endif

public struct WorkspaceStatus: Decodable, Sendable {
    public enum Mode: String, Decodable, Sendable { case writable, readOnly }
    public enum Sync: String, Decodable, Sendable { case off, unknown }
    public let workspace: String
    public let incarnation: String
    public let head: String
    public let mode: Mode
    public let sync: Sync
    public let pending: String?
    public let changeCursor: String
}

public struct Changes: Decodable, Sendable {
    public let items: [Value]
    public let next: String?
    public let viewSequence: String
    /// Advance to this cursor after applying the items, including the final page.
    public let cursor: String

    fileprivate static func position(_ item: Value) -> (UInt64, UInt64)? {
        guard let sequence = item["sequence"]?.string.flatMap(decimal), sequence > 0,
              let ordinal = item["ordinal"]?.string.flatMap(decimal), ordinal < 64 else { return nil }
        return (sequence, ordinal)
    }

    fileprivate func validate(after previous: String, limit: Int) throws {
        guard validCursor(cursor), items.count <= limit, next == nil || next == cursor,
              cursor != previous || (items.isEmpty && next == nil), let head = decimal(viewSequence)
        else { throw ProcessFailure.incompatible }
        var last: (UInt64, UInt64)?
        for item in items {
            guard let position = Self.position(item), position.0 <= head,
                  last.map({ $0 < position }) != false,
                  ["op", "revision", "target", "actor"].allSatisfy({ item[$0]?.string.map(canonicalUUID) == true }),
                  item["status"] == nil || item["status"]?.string.flatMap(KnownStatus.init) != nil
            else { throw ProcessFailure.incompatible }
            last = position
        }
    }
}

extension Session {
    public func status() throws -> WorkspaceStatus {
        let status = try request("workspace.status", [:], as: WorkspaceStatus.self)
        guard status.workspace == capabilities?.workspace, status.incarnation == capabilities?.incarnation,
              decimal(status.head) != nil, validCursor(status.changeCursor),
              status.pending.map({ decimal($0) != nil }) != false
        else { close(); throw ProcessFailure.incompatible }
        return status
    }

    public func changes(after cursor: String, limit: Int = 50, timeout: Int = 5000,
                        cancelled: (@Sendable () -> Bool)? = nil) throws -> Changes {
        guard validCursor(cursor), (1...100).contains(limit) else { throw ProcessFailure.invalid }
        let page = try request("changes.list", ["cursor": .string(cursor), "limit": .integer(Int64(limit))],
                               as: Changes.self, timeout: timeout, cancelled: cancelled)
        do { try page.validate(after: cursor, limit: limit) }
        catch { close(); throw error }
        return page
    }
}

/// Resume on a compatible session. Store a cursor only with its accepted projection.
public struct ChangeFeed: Sendable {
    private let workspace: String
    private let incarnation: String
    private let person: String
    private let device: String
    private var last: (UInt64, UInt64)?
    private var head: UInt64 = 0
    public private(set) var cursor: String

    public init(session: Session, cursor: String? = nil) throws {
        guard let caps = session.capabilities else { throw ProcessFailure.unavailable }
        guard cursor.map(validCursor) != false else { throw ProcessFailure.invalid }
        workspace = caps.workspace
        incarnation = caps.incarnation
        person = caps.person
        device = caps.device
        self.cursor = cursor ?? caps.changeCursor
    }

    /// Returns false if more pages remain after this bounded batch. Resume immediately.
    /// On cursor_reset, rebuild the projection starting with a fresh status cursor.
    public mutating func catchUp(using session: Session, maxPages: Int = 8, limit: Int = 50,
                                 timeout: Int = 5000, cancelled: (@Sendable () -> Bool)? = nil,
                                 apply: (Changes) throws -> Void) throws -> Bool {
        guard (1...32).contains(maxPages), (1...30_000).contains(timeout)
        else { throw ProcessFailure.invalid }
        guard let caps = session.capabilities else { throw ProcessFailure.unavailable }
        guard caps.workspace == workspace, caps.incarnation == incarnation, caps.person == person, caps.device == device
        else { throw ProcessFailure.incompatible }
        let deadline = ContinuousClock.now.advanced(by: .milliseconds(timeout))
        var seen: Set<String> = []
        for _ in 0..<maxPages {
            let (s, attos) = ContinuousClock.now.duration(to: deadline).components
            let remaining = Int(s * 1000 + attos / 1_000_000_000_000_000)
            guard remaining > 0 else { throw ProcessFailure.unavailable }
            let page = try session.changes(after: cursor, limit: limit, timeout: remaining, cancelled: cancelled)
            if cancelled?() == true { throw CancellationError() }
            if let last, let first = page.items.first.flatMap(Changes.position), first <= last {
                session.close()
                throw ProcessFailure.incompatible
            }
            guard !seen.contains(page.cursor), let observed = decimal(page.viewSequence), observed >= head
            else { session.close(); throw ProcessFailure.incompatible }
            seen.insert(cursor)
            try apply(page)
            last = page.items.last.flatMap(Changes.position) ?? last
            head = observed
            cursor = page.cursor
            if page.next == nil { return true }
        }
        return false
    }
}
