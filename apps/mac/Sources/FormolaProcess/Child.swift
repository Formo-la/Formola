import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

/// Private, single-owner byte transport shared by stdio sessions and one-shot tools.
final class Child {
    static let frameBytes = 262_144
    private let process = Process()
    private let input: FileHandle
    private let output: FileHandle
    private let exited = DispatchSemaphore(value: 0)
    private var running = false

    init(_ installation: Installation, arguments: [String]) throws {
        let requests = Pipe()
        let replies = Pipe()
        input = requests.fileHandleForWriting
        output = replies.fileHandleForReading
        process.standardInput = requests
        process.standardOutput = replies
        process.standardError = FileHandle.nullDevice
        process.environment = ["FORMOLA_HOME": installation.home.path]
        process.arguments = arguments
        process.executableURL = try installation.verifiedExecutable()
        process.terminationHandler = { [exited] _ in exited.signal() }
        #if os(macOS)
        guard fcntl(input.fileDescriptor, F_SETNOSIGPIPE, 1) != -1 else {
            throw ProcessFailure.unavailable
        }
        #endif
        for fd in [input.fileDescriptor, output.fileDescriptor] {
            let flags = fcntl(fd, F_GETFL)
            guard flags >= 0, fcntl(fd, F_SETFL, flags | O_NONBLOCK) >= 0
            else { throw ProcessFailure.unavailable }
        }
        do { try process.run() } catch { throw ProcessFailure.unavailable }
        running = true
        try? requests.fileHandleForReading.close()
        try? replies.fileHandleForWriting.close()
    }

    static func frame(_ packet: some Encodable) throws -> Data {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.withoutEscapingSlashes]
        var bytes = try encoder.encode(packet)
        guard bytes.count < frameBytes else { throw ProcessFailure.invalid }
        bytes.append(10)
        return bytes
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

    func send(_ frame: Data, _ deadline: ContinuousClock.Instant,
              cancelled: (@Sendable () -> Bool)? = nil) throws {
        #if os(Linux)
        // No F_SETNOSIGPIPE. Block only on this thread for the synchronous write.
        var mask = sigset_t(), old = sigset_t(), pending = sigset_t()
        sigemptyset(&mask)
        sigaddset(&mask, SIGPIPE)
        guard pthread_sigmask(SIG_BLOCK, &mask, &old) == 0 else { throw ProcessFailure.unavailable }
        defer { pthread_sigmask(SIG_SETMASK, &old, nil) }
        guard sigpending(&pending) == 0 else { throw ProcessFailure.unavailable }
        #endif
        try frame.withUnsafeBytes { bytes in
            guard let p = bytes.baseAddress else { throw ProcessFailure.invalid }
            var offset = 0
            while offset < bytes.count {
                let fd = input.fileDescriptor
                if cancelled?() == true { throw CancellationError() }
                if try !ready(fd, Int16(POLLOUT), deadline, cancelled != nil) { continue }
                let n = write(fd, p.advanced(by: offset), bytes.count - offset)
                if n == -1 && (errno == EINTR || errno == EAGAIN) { continue }
                #if os(Linux)
                if n == -1 && errno == EPIPE && sigismember(&pending, SIGPIPE) == 0 {
                    var zero = timespec()
                    while sigtimedwait(&mask, nil, &zero) == -1 && errno == EINTR {}
                }
                #endif
                guard n > 0 else { throw ProcessFailure.unavailable }
                offset += n
            }
        }
    }

    func receive(_ deadline: ContinuousClock.Instant, cancelled: (@Sendable () -> Bool)? = nil,
                 interrupt: () throws -> Void = {}) throws -> Data {
        var control = cancelled
        var buffer = Data()
        var bytes = [UInt8](repeating: 0, count: 16_384)
        while buffer.count < Self.frameBytes {
            if control?() == true {
                try interrupt()
                control = nil
            }
            let fd = output.fileDescriptor
            if try !ready(fd, Int16(POLLIN), deadline, control != nil) { continue }
            let n = read(fd, &bytes, min(bytes.count, Self.frameBytes - buffer.count))
            if n == -1 && (errno == EINTR || errno == EAGAIN) { continue }
            guard n > 0 else { throw ProcessFailure.unavailable }
            buffer.append(contentsOf: bytes.prefix(n))
            if let lf = bytes.prefix(n).firstIndex(of: 10) {
                guard lf == n - 1 else { throw ProcessFailure.incompatible }
                return buffer
            }
        }
        throw ProcessFailure.incompatible
    }

    func finishInput() { try? input.close() }

    /// One-shot acknowledgments require exactly one frame and a normal exit.
    func exitStatus(by deadline: ContinuousClock.Instant) throws -> Int32 {
        let remaining = ContinuousClock.now.duration(to: deadline)
        let (seconds, attos) = remaining.components
        let nanos = Int(seconds * 1_000_000_000 + attos / 1_000_000_000)
        guard nanos > 0, exited.wait(timeout: .now() + .nanoseconds(nanos)) == .success
        else { throw ProcessFailure.unavailable }
        running = false
        var extra: UInt8 = 0
        guard process.terminationReason == .exit, read(output.fileDescriptor, &extra, 1) == 0
        else { throw ProcessFailure.incompatible }
        return process.terminationStatus
    }

    func stop(graceful: Bool = false) {
        finishInput()
        try? output.close()
        guard running else { return }
        running = false
        if graceful && exited.wait(timeout: .now() + .seconds(5)) == .success { return }
        if process.isRunning {
            process.terminate()
            if exited.wait(timeout: .now() + .milliseconds(100)) == .timedOut && process.isRunning {
                _ = kill(process.processIdentifier, SIGKILL)
            }
        }
        process.waitUntilExit()
    }
    deinit { stop() }
}
