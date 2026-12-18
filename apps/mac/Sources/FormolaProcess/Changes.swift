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

public struct Changes: Decodable, Sendable {
    public let items: [Value]
    public let next: String?
    /// Advance to this cursor after applying the items, including the final page.
    public let cursor: String
}

extension Session {
    /// Continue strictly after the last accepted cursor. On failure discard the
    /// tentative projection, refresh the snapshot and take a new baseline.
    public func changes(after cursor: String) throws -> Changes {
        try request("changes.list", ["cursor": .string(cursor)], as: Changes.self)
    }
}
