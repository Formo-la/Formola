import Foundation

/// One instance per workspace. Confine the instance to one serial background executor.
/// Hold drafts and operation IDs outside it. An unknown result needs a fresh session.
public final class Session {
    static let digest = "b78f7d1185d40939477ab387f36b9dfa6401ab7b018a572f4afec41313ef0dee"
    static let viewsDigest = "4178dd09bc4c70f9960cb493e797715b950c2081eb07babfd876fb64e6face88"
    private let child: Child
    let installation: Installation
    /// Requests so far. The helper takes 65,536 in one session.
    var frames = 0
    public private(set) var capabilities: Capabilities?
    public let invalidations: Invalidations
    /// Another session goes on with these notices, so they don't end with this one.
    private var isReplaced = false

    #if os(macOS)
    private var watch: RegistryWatch?

    /// The team and identifier must be constants of the signed parent target.
    public convenience init(bundle: Bundle, team: String, helperIdentifier: String,
                            home: URL, workspace: String) throws {
        let installation = try Installation(bundle: bundle, team: team,
                                            helperIdentifier: helperIdentifier, home: home)
        try self.init(installation: installation, workspace: workspace)
    }

    /// Call once when starting observation. Take a fresh snapshot after subscribing.
    public func observeRegistry() throws {
        guard capabilities != nil else { throw ProcessFailure.unavailable }
        watch = try RegistryWatch(home: installation.home, sink: invalidations)
        invalidations.signal()
    }
    #endif

    // Internal for test fixtures. Production code must use the platform verifier.
    convenience init(executable: URL, home: URL, workspace: String) throws {
        try self.init(installation: Installation(executable: executable, home: home), workspace: workspace)
    }

    init(installation: Installation, workspace: String, expectedIncarnation: String? = nil,
         invalidations: Invalidations = Invalidations()) throws {
        guard canonicalUUID(workspace), expectedIncarnation.map(canonicalUUID) != false
        else { throw ProcessFailure.invalid }
        self.installation = installation
        self.invalidations = invalidations
        child = try Child(installation, arguments: ["serve", "--stdio", "--device-v1"])
        let required = ["issue.get", "issue.list", "operation.get", "changes.list", "workspace.status", "cancel"]
        let caps: Capabilities = try exchange("hello", [
            "workspace": .string(workspace), "maxMinor": .integer(0),
            "require": .array(required.map(Value.string))
        ], timeout: 5000, cancelled: nil)
        guard caps.v == 2, caps.major == 2, caps.minor == 0, caps.workspace == workspace,
              caps.schema.id == "urn:formola:local:2:0", caps.schema.sha256 == Self.digest,
              caps.operations.isSuperset(of: required), canonicalUUID(caps.incarnation),
              canonicalUUID(caps.person), canonicalUUID(caps.device), validCursor(caps.changeCursor),
              caps.limits.compatible, caps.rights.contains("read"),
              expectedIncarnation == nil || expectedIncarnation == caps.incarnation
        else {
            stop(graceful: false)
            throw ProcessFailure.incompatible
        }
        capabilities = caps
    }

    public func request<R: Decodable>(_ method: String, _ params: [String: Value],
                                      as type: R.Type, timeout: Int = 5000,
                                      cancelled: (@Sendable () -> Bool)? = nil) throws -> R {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard caps.operations.contains(method), method != "cancel", method != "hello"
        else { throw ProcessFailure.incompatible }
        if method == "view.list" || method == "view.put" ||
            ((method == "issue.list" || method == "issue.count") && params["query"] != nil) {
            guard caps.supportsViews else { throw ProcessFailure.incompatible }
        }
        if let op = params["op"] {
            guard op.string.map(canonicalUUID) == true else { throw ProcessFailure.invalid }
            if method != "operation.get" {
                guard caps.rights.contains("write"), params["incarnation"] == .string(caps.incarnation)
                else { throw ProcessFailure.incompatible }
            }
        }
        return try exchange(method, params, timeout: timeout, cancelled: cancelled)
    }

    /// Read after transport loss, preserving the original incarnation and op.
    public func receipt(for op: String, incarnation: String) throws -> Receipt {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard caps.incarnation == incarnation else { throw ProcessFailure.incompatible }
        return try request("operation.get", ["op": .string(op), "incarnation": .string(incarnation)], as: Receipt.self)
    }

    /// Selected at child launch only. No caller-supplied v2 method can
    /// construct a device packet, even on the trusted parent pipe.
    func device<R: Decodable>(_ action: DeviceAction, _ input: [String: Value]) throws -> R {
        guard capabilities != nil else { throw ProcessFailure.unavailable }
        return try exchange(action.rawValue, input, timeout: 30_000, cancelled: nil, device: true)
    }

    private func exchange<R: Decodable>(_ method: String, _ params: [String: Value],
                                         timeout: Int, cancelled: (@Sendable () -> Bool)?,
                                         device: Bool = false) throws -> R {
        guard (1...30_000).contains(timeout) else { throw ProcessFailure.invalid }
        guard frames + (cancelled == nil ? 1 : 2) < 65_536 else {
            close()
            throw ProcessFailure.unavailable
        }
        let deadline = ContinuousClock.now.advanced(by: .milliseconds(timeout))
        let id = correlation()
        let frame = device
            ? try Child.frame(DevicePacket(id: id, action: method, input: params))
            : try Child.frame(Packet(id: id, method: method, params: params, timeoutMs: timeout))
        if cancelled?() == true { throw CancellationError() }
        let operation = params["op"]?.string
        // A draft submission only arms local recovery. Only a workspace
        // commit has a durable receipt or invalidates the shared projection.
        let expected = device && method != "commit" ? nil : operation
        let writing = expected != nil && method != "operation.get"
        do {
            try child.send(frame, deadline, cancelled: cancelled)
        } catch is CancellationError {
            // No LF was sent. A partial frame is discarded at EOF by the peer.
            stop(graceful: false)
            throw CancellationError()
        } catch {
            stop(graceful: false)
            if method == "hello" { throw ProcessFailure.incompatible }
            throw ProcessFailure.unknown(operation: operation)
        }
        do {
            let buffer = try child.receive(deadline, cancelled: cancelled) {
                // Control has no reply. A commit which wins the race is still a success.
                try child.send(Child.frame(Packet(id: correlation(), method: "cancel",
                    params: ["requestId": .string(id)], timeoutMs: timeout)), deadline)
            }
            let result = try checkedReply(buffer, id: id, operation: expected, method: method, as: R.self)
            if writing { invalidations.signal() }
            return result
        } catch let failure as Failure {
            if failure.outcome == "unknown" {
                if writing { invalidations.signal() }
                stop(graceful: false)
                // A failed directory sync may leave an acknowledged draft
                // with no pending operation to reread after reconnecting.
                if device, let operation { throw ProcessFailure.unknown(operation: operation) }
            }
            throw failure
        } catch {
            if writing { invalidations.signal() }
            stop(graceful: false)
            if method == "hello" { throw ProcessFailure.incompatible }
            throw ProcessFailure.unknown(operation: operation)
        }
    }

    /// Long before the last request it can take, another one should go on in its place.
    public var isWorn: Bool { frames >= 60_000 }

    /// Opens the session that goes on in place of this one, with the same notices.
    public func successor() throws -> Session {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        let next = try Session(installation: installation, workspace: caps.workspace,
                               expectedIncarnation: caps.incarnation, invalidations: invalidations)
        guard next.capabilities?.person == caps.person, next.capabilities?.device == caps.device else {
            next.isReplaced = true
            next.close()
            throw ProcessFailure.incompatible
        }
        #if os(macOS)
        if watch != nil { try? next.observeRegistry() }
        #endif
        isReplaced = true
        close()
        return next
    }

    private func correlation() -> String {
        frames += 1
        return UUID().uuidString.replacingOccurrences(of: "-", with: "")
    }

    private func stop(graceful: Bool) {
        capabilities = nil
        #if os(macOS)
        watch = nil
        #endif
        if !isReplaced { invalidations.finish() }
        child.stop(graceful: graceful)
    }

    public func close() { stop(graceful: true) }
    deinit { close() }
}
