import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif
@testable import FormolaProcess

/// An independent server on this computer, with the person who runs it.
final class Relay: @unchecked Sendable {
    private var process = Process()
    let port: UInt16
    private let executable: URL
    private let db: URL

    init(path: String, in folder: URL) throws {
        executable = URL(fileURLWithPath: path)
        db = folder.appendingPathComponent("synthetic-relay.db")
        let free = try Loopback.reserve()
        _ = close(free.fd)
        port = free.port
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
            if let fd = try Loopback.reach(port) {
                _ = close(fd)
                return
            }
            Thread.sleep(forTimeInterval: 0.02)
        }
        stop()
        throw CustodyFailure.unavailable
    }

    func stop() {
        if process.isRunning { process.terminate() }
        process.waitUntilExit()
    }

    private var files: [URL] { ["", "-wal", "-shm"].map { URL(fileURLWithPath: db.path + $0) } }

    /// Everything it holds now.
    func backup() throws -> [Data?] {
        stop()
        let copy = files.map { try? Data(contentsOf: $0) }
        try start()
        return copy
    }

    /// Its disk is gone. It goes on with a backup, or with nothing.
    func loseData(_ copy: [Data?] = [nil, nil, nil]) throws {
        stop()
        for (file, data) in zip(files, copy) {
            try? FileManager.default.removeItem(at: file)
            try data?.write(to: file)
        }
        try start()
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
