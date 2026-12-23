import Foundation
import FormolaProcess

/// One helper session for one workspace, confined to a serial queue so a stalled
/// helper never blocks the interface. Rust decides every outcome; this type only
/// carries requests and replies.
public final class Engine: @unchecked Sendable {
    private let queue: DispatchQueue
    /// Used on `queue` alone.
    private var session: Session
    /// Hears that the helper stopped, whatever was asked of it.
    @MainActor var onStop: (@MainActor () -> Void)?
    public let installation: Installation
    public let capabilities: Capabilities
    public let invalidations: Invalidations

    private init(installation: Installation, session: Session, queue: DispatchQueue) throws {
        guard let capabilities = session.capabilities else { throw ProcessFailure.unavailable }
        self.installation = installation
        self.session = session
        self.queue = queue
        self.capabilities = capabilities
        invalidations = session.invalidations
    }

    /// Connects on a background queue. The incarnation pins the registration the
    /// person selected, so a replaced workspace cannot be opened by mistake.
    static func open(_ box: UncheckedBox<Installation>, workspace: String,
                     incarnation: String?) async throws -> Engine {
        let queue = DispatchQueue(label: "la.formo.engine.\(workspace)")
        return try await blocking(on: queue) {
            let session = try box.value.connect(workspace: workspace, expectedIncarnation: incarnation)
            return try Engine(installation: box.value, session: session, queue: queue)
        }
    }

    public var workspace: String { capabilities.workspace }
    public var incarnation: String { capabilities.incarnation }
    public var person: String { capabilities.person }
    public var canWrite: Bool { capabilities.rights.contains("write") }

    public func supports(_ method: String) -> Bool { capabilities.operations.contains(method) }

    /// Runs `body` with the session on the serial queue.
    public func run<T: Sendable>(_ body: @escaping @Sendable (Session) throws -> T) async throws -> T {
        let (result, isOver) = await withCheckedContinuation { done in
            queue.async {
                // A session takes only so many requests. Nobody has to notice when another goes on.
                if self.session.isWorn, let next = try? self.session.successor() { self.session = next }
                let result = Result { try body(self.session) }
                done.resume(returning: (result, self.session.capabilities == nil))
            }
        }
        if isOver { await tell() }
        return try result.get()
    }

    @MainActor private func tell() { onStop?() }

    public func call<T: Decodable & Sendable>(_ method: String, _ params: [String: Value] = [:],
                                               as type: T.Type = T.self) async throws -> T {
        try await run { try $0.request(method, params, as: T.self) }
    }

    /// A partial count has no usable total. Follow only its own cursor and
    /// discard work superseded by a new selection or a newer snapshot.
    @MainActor func totals(for query: Value, pages: Int, sequence: String? = nil,
                           current: () -> Bool = { true }) async -> Counts? {
        var params = ["query": query]
        for _ in 0..<pages {
            guard !Task.isCancelled, current(),
                  let page: CountPage = try? await call("issue.count", params),
                  sequence == nil || page.viewSequence == sequence else { return nil }
            if let counts = page.counts { return counts }
            guard let next = page.next else { break }
            params["cursor"] = .string(next)
        }
        return nil
    }

    /// Fields shared by every write. A fresh operation ID per user decision.
    public func write(_ params: [String: Value], op: String) -> [String: Value] {
        params.merging(["op": .string(op), "incarnation": .string(incarnation)]) { new, _ in new }
    }

    /// Signals on registry and floor-file changes from other processes (macOS only).
    public func observe() async {
        #if os(macOS)
        _ = try? await run { try $0.observeRegistry() }
        #endif
    }

    public func close() {
        queue.async { self.session.close() }
    }
}

/// Runs work that holds its thread on a queue of its own, never on the threads Swift
/// shares between tasks.
func blocking<T: Sendable>(on queue: DispatchQueue, _ body: @escaping @Sendable () throws -> T) async throws -> T {
    try await withCheckedThrowingContinuation { done in
        queue.async { done.resume(with: Result { try body() }) }
    }
}

/// Waits for `work` this long at most. Whatever still runs then goes on without anyone waiting.
@MainActor func atMost(_ seconds: Double, _ work: @escaping @MainActor () async -> Void) async {
    let (ended, end) = AsyncStream<Void>.makeStream()
    Task {
        await work()
        end.finish()
    }
    let limit = Task {
        try? await Task.sleep(for: .seconds(seconds))
        end.finish()
    }
    for await _ in ended {}
    limit.cancel()
}

/// Runs one piece of work after another, in the order they were asked for.
@MainActor final class Turns {
    private var last: Task<Void, Never>?

    func take<T: Sendable>(_ work: @escaping @MainActor () async -> T) async -> T {
        let previous = last
        let mine = Task { @MainActor in
            await previous?.value
            return await work()
        }
        last = Task { _ = await mine.value }
        return await mine.value
    }
}

struct UncheckedBox<T>: @unchecked Sendable {
    let value: T
    init(_ value: T) { self.value = value }
}

public func newID() -> String { UUID().uuidString.lowercased() }

/// An identity that follows from another one. Every window, every running copy and a new start
/// come to the same, so what one of them made or kept already isn't there a second time.
func following(_ id: String, by steps: UInt64 = 1) -> String {
    let tail = (UInt64(id.suffix(12), radix: 16) ?? 0) + steps
    return id.dropLast(12) + String(format: "%012llx", tail & 0xffff_ffff_ffff)
}

/// The real path the helper requires. Foundation's `resolvingSymlinksInPath` drops
/// `/private` on macOS, which leaves a non-canonical home the helper refuses.
public func canonical(_ url: URL) -> URL {
    guard let path = resolvedLocalPath(url.path) else { return url }
    return URL(fileURLWithPath: path, isDirectory: url.hasDirectoryPath)
}

/// Milliseconds since the Unix epoch, as the draft contract expects.
func nowMilliseconds() -> UInt64 { UInt64(Date().timeIntervalSince1970 * 1000) }
