import Foundation
@testable import FormolaProcess
#if os(macOS)
import Darwin
#else
import Glibc
#endif

/// An independent server on this computer, with the person who runs it.
final class Relay: @unchecked Sendable {
    private var process = Process()
    let port: UInt16
    private let executable: URL
    private let db: URL

    private static func loopback(_ port: UInt16, reserve: Bool) throws -> UInt16 {
        #if os(macOS)
        let kind = SOCK_STREAM
        #else
        let kind = Int32(SOCK_STREAM.rawValue)
        #endif
        let fd = socket(AF_INET, kind, 0)
        guard fd >= 0 else { throw CustodyFailure.unavailable }
        defer { _ = close(fd) }
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let ok = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                if reserve { return bind(fd, $0, size) == 0 && getsockname(fd, $0, &size) == 0 }
                return connect(fd, $0, size) == 0
            }
        }
        guard ok else { throw CustodyFailure.unavailable }
        return UInt16(bigEndian: address.sin_port)
    }

    init(path: String, in folder: URL) throws {
        executable = URL(fileURLWithPath: path)
        db = folder.appendingPathComponent("synthetic-relay.db")
        port = try Self.loopback(0, reserve: true)
        try start()
    }

    var origin: String { "http://127.0.0.1:\(port)" }
    var server: SyncServer { .own(origin) }

    func start() throws {
        process = Process()
        process.executableURL = executable
        process.arguments = ["serve", db.path, "127.0.0.1:\(port)"]
        process.environment = [:]
        try process.run()
        for _ in 0..<300 {
            guard process.isRunning else { break }
            if (try? Self.loopback(port, reserve: false)) == port { return }
            Thread.sleep(forTimeInterval: 0.02)
        }
        stop()
        throw CustodyFailure.unavailable
    }

    func stop() {
        if process.isRunning { process.terminate() }
        process.waitUntilExit()
    }

    /// What the operator reads out: a `ticket` for a new workspace or a `recovery` code.
    func code(_ mode: String, _ handle: String) throws -> String {
        let pipe = Pipe()
        let child = Process()
        child.executableURL = executable
        child.arguments = [mode, db.path, handle]
        child.standardOutput = pipe
        child.environment = [:]
        try child.run()
        let data = pipe.fileHandleForReading.readDataToEndOfFile()
        child.waitUntilExit()
        guard child.terminationStatus == 0, data.count < 8192 else { throw CustodyFailure.unavailable }
        return String(decoding: data, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
