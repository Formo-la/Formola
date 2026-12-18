import Foundation
#if os(macOS)
import Darwin
import Security
#else
import Glibc
#endif

/// One instance per workspace. Confine the instance to one serial background executor.
/// Hold drafts and operation IDs outside it. An unknown result needs a fresh session.
public final class Session {
    private static let frame = 262_144
    static let digest = "b78f7d1185d40939477ab387f36b9dfa6401ab7b018a572f4afec41313ef0dee"
    private let child: Process
    private let input: FileHandle
    private let output: FileHandle
    private var closed = false
    private var negotiated: Capabilities?
    public var capabilities: Capabilities? { closed ? nil : negotiated }

    #if os(macOS)
    /// The team and identifier must be constants of the signed parent target.
    public convenience init(bundle: Bundle, team: String, helperIdentifier: String,
                            home: URL, workspace: String) throws {
        let executable = bundle.bundleURL.appendingPathComponent("Contents/Helpers/formola")
        guard executable.resolvingSymlinksInPath().path == executable.path,
              team.range(of: #"^[A-Z0-9]{10}$"#, options: .regularExpression) != nil,
              helperIdentifier.range(of: #"^[A-Za-z0-9.-]{1,200}$"#, options: .regularExpression) != nil
        else { throw ProcessFailure.untrusted }
        let rule = "anchor apple generic and identifier \"\(helperIdentifier)\" and certificate leaf[subject.OU] = \"\(team)\""
        var code: SecStaticCode?
        var requirement: SecRequirement?
        let flags = SecCSFlags(rawValue: 0)
        guard SecStaticCodeCreateWithPath(executable as CFURL, flags, &code) == errSecSuccess,
              let code,
              SecRequirementCreateWithString(rule as CFString, flags, &requirement) == errSecSuccess,
              let requirement,
              SecStaticCodeCheckValidity(code, flags, requirement) == errSecSuccess
        else { throw ProcessFailure.untrusted }
        try self.init(executable: executable, home: home, workspace: workspace)
    }
    #endif

    // Internal for test fixtures. Production code must use the platform verifier.
    init(executable: URL, home: URL, workspace: String) throws {
        guard executable.isFileURL, home.isFileURL, executable.path.hasPrefix("/"),
              home.path.hasPrefix("/"), canonicalUUID(workspace)
        else { throw ProcessFailure.invalid }
        let child = Process()
        let requests = Pipe()
        let replies = Pipe()
        child.standardInput = requests
        child.standardOutput = replies
        child.standardError = FileHandle.nullDevice
        child.environment = ["FORMOLA_HOME": home.path]
        child.executableURL = executable
        child.arguments = ["serve", "--stdio"]
        self.child = child
        input = requests.fileHandleForWriting
        output = replies.fileHandleForReading
        do { try child.run() } catch {
            closed = true
            throw ProcessFailure.unavailable
        }
        try? requests.fileHandleForReading.close()
        try? replies.fileHandleForWriting.close()
        #if os(macOS)
        guard fcntl(input.fileDescriptor, F_SETNOSIGPIPE, 1) != -1 else {
            close()
            throw ProcessFailure.unavailable
        }
        #endif
        do {
            for fd in [input.fileDescriptor, output.fileDescriptor] {
                let flags = fcntl(fd, F_GETFL)
                guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) >= 0
                else { throw ProcessFailure.unavailable }
            }
            let required = ["issue.get", "issue.list", "operation.get", "changes.list"]
            let caps: Capabilities = try exchange("hello", [
                "workspace": .string(workspace), "maxMinor": .integer(0),
                "require": .array(required.map(Value.string))
            ], timeout: 5000, cancelled: nil)
            guard caps.major == 2, caps.minor == 0, caps.workspace == workspace,
                  caps.schema.id == "urn:formola:local:2:0", caps.schema.sha256 == Self.digest,
                  caps.operations.isSuperset(of: required), canonicalUUID(caps.incarnation),
                  canonicalUUID(caps.person), canonicalUUID(caps.device),
                  caps.limits == .init(frameBytes: Self.frame, depth: 16, timeoutMs: 30_000, page: 100, inFlight: 1),
                  caps.rights.contains("read")
            else { throw ProcessFailure.incompatible }
            negotiated = caps
        } catch {
            close()
            throw error
        }
    }

    public func request<R: Decodable>(_ method: String, _ params: [String: Value],
                                      as type: R.Type, timeout: Int = 5000,
                                      cancelled: (@Sendable () -> Bool)? = nil) throws -> R {
        guard let caps = capabilities else { throw ProcessFailure.unavailable }
        guard caps.operations.contains(method), method != "cancel", method != "hello"
        else { throw ProcessFailure.incompatible }
        return try exchange(method, params, timeout: timeout, cancelled: cancelled)
    }

    /// Read after transport loss, preserving the original incarnation and op.
    public func receipt(for op: String, incarnation: String) throws -> Receipt {
        guard capabilities?.incarnation == incarnation else { throw ProcessFailure.incompatible }
        return try request("operation.get", ["op": .string(op), "incarnation": .string(incarnation)], as: Receipt.self)
    }

    private func exchange<R: Decodable>(_ method: String, _ params: [String: Value],
                                         timeout: Int, cancelled: (@Sendable () -> Bool)?) throws -> R {
        guard (1...30_000).contains(timeout) else { throw ProcessFailure.invalid }
        let deadline = ContinuousClock.now.advanced(by: .milliseconds(timeout))
        let id = correlation()
        let frame = try encode(Packet(id: id, method: method, params: params, timeoutMs: timeout))
        if cancelled?() == true { throw CancellationError() }
        do {
            try send(frame, deadline)
            var buffer = Data()
            var control = cancelled
            while buffer.count < Self.frame {
                if control?() == true {
                    try send(encode(Packet(id: correlation(), method: "cancel",
                            params: ["requestId": .string(id)], timeoutMs: timeout)), deadline)
                    control = nil
                }
                let fd = output.fileDescriptor
                if try !ready(fd, Int16(POLLIN), deadline, control != nil) { continue }
                var bytes = [UInt8](repeating: 0, count: min(16384, Self.frame - buffer.count))
                let n = read(fd, &bytes, bytes.count)
                if n == -1 && (errno == EINTR || errno == EAGAIN) { continue }
                guard n > 0 else { throw ProcessFailure.unavailable }
                buffer.append(contentsOf: bytes.prefix(n))
                guard let lf = buffer.firstIndex(of: 10) else { continue }
                guard lf == buffer.count - 1 else { throw ProcessFailure.incompatible }
                return try checkedReply(buffer, id: id, operation: params["op"]?.string, method: method, as: R.self)
            }
            throw ProcessFailure.incompatible
        } catch let failure as Failure {
            throw failure
        } catch {
            close()
            if method == "hello" { throw ProcessFailure.incompatible }
            throw ProcessFailure.unknown(operation: params["op"]?.string)
        }
    }

    private func encode(_ packet: Packet) throws -> Data {
        var bytes = try JSONEncoder().encode(packet)
        guard bytes.count < Self.frame else { throw ProcessFailure.invalid }
        bytes.append(10)
        return bytes
    }

    private func correlation() -> String {
        UUID().uuidString.replacingOccurrences(of: "-", with: "")
    }

    private func ready(_ fd: Int32, _ events: Int16, _ deadline: ContinuousClock.Instant,
                       _ interruptible: Bool) throws -> Bool {
        let remaining = ContinuousClock.now.duration(to: deadline)
        guard remaining > .zero else { throw ProcessFailure.unavailable }
        let (seconds, attos) = remaining.components
        let millis = Int32(seconds * 1000 + attos / 1_000_000_000_000_000 + 1)
        var p = pollfd(fd: fd, events: events, revents: 0)
        let n = poll(&p, 1, interruptible ? min(millis, 50) : millis)
        if n == -1 && errno == EINTR { return false }
        if n == 0 { return false }
        guard n == 1, (p.revents & events) != 0 else { throw ProcessFailure.unavailable }
        return true
    }

    private func send(_ frame: Data, _ deadline: ContinuousClock.Instant) throws {
        try frame.withUnsafeBytes { bytes in
            guard let p = bytes.baseAddress else { throw ProcessFailure.invalid }
            var offset = 0
            while offset < bytes.count {
                let fd = input.fileDescriptor
                if try !ready(fd, Int16(POLLOUT), deadline, false) { continue }
                let n = write(fd, p.advanced(by: offset), bytes.count - offset)
                if n == -1 && (errno == EINTR || errno == EAGAIN) { continue }
                guard n > 0 else { throw ProcessFailure.unavailable }
                offset += n
            }
        }
    }

    public func close() {
        guard !closed else { return }
        closed = true
        try? input.close()
        try? output.close()
        let stop = ContinuousClock.now.advanced(by: .seconds(5))
        while child.isRunning && .now < stop { Thread.sleep(forTimeInterval: 0.02) }
        if child.isRunning { child.terminate() }
        if child.isRunning {
            Thread.sleep(forTimeInterval: 0.05)
            if child.isRunning { _ = kill(child.processIdentifier, SIGKILL) }
        }
        child.waitUntilExit()
    }
    deinit { close() }
}
