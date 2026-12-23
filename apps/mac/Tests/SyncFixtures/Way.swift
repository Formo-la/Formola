import Foundation
@testable import FormolaProcess
#if os(macOS)
import Darwin
#else
import Glibc
#endif

/// Plain connections on this computer.
enum Loopback {
    private static func open() throws -> Int32 {
        #if os(macOS)
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        // A side that hung up is no reason to end the test process.
        var on: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, socklen_t(MemoryLayout<Int32>.size))
        #else
        let fd = socket(AF_INET, Int32(SOCK_STREAM.rawValue), 0)
        #endif
        guard fd >= 0 else { throw CustodyFailure.unavailable }
        return fd
    }

    private static func at<T>(_ port: UInt16, _ body: (UnsafeMutablePointer<sockaddr>, inout socklen_t) -> T) -> (T, UInt16) {
        var address = sockaddr_in()
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr.s_addr = inet_addr("127.0.0.1")
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let result = withUnsafeMutablePointer(to: &address) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { body($0, &size) }
        }
        return (result, UInt16(bigEndian: address.sin_port))
    }

    /// A socket of its own on a free port.
    static func reserve() throws -> (fd: Int32, port: UInt16) {
        let fd = try open()
        let (ok, port) = at(0) { bind(fd, $0, $1) == 0 && getsockname(fd, $0, &$1) == 0 }
        guard ok else {
            _ = close(fd)
            throw CustodyFailure.unavailable
        }
        return (fd, port)
    }

    /// Nil when nobody listens there.
    static func reach(_ port: UInt16) throws -> Int32? {
        let fd = try open()
        if at(port, { connect(fd, $0, $1) == 0 }).0 { return fd }
        _ = close(fd)
        return nil
    }

    static func write(_ data: Data, to fd: Int32) {
        #if os(macOS)
        let flags: Int32 = 0
        #else
        let flags = Int32(MSG_NOSIGNAL)
        #endif
        var left = data[...]
        while !left.isEmpty {
            let count = left.withUnsafeBytes { send(fd, $0.baseAddress, $0.count, flags) }
            guard count > 0 else { return }
            left = left.dropFirst(count)
        }
    }

    /// What arrives until `enough` says so or the other side is done.
    static func read(_ fd: Int32, until enough: (Data) -> Bool = { _ in false }) -> Data {
        var data = Data()
        var part = [UInt8](repeating: 0, count: 65_536)
        while !enough(data) {
            let count = recv(fd, &part, part.count, 0)
            guard count > 0 else { break }
            data += part[..<count]
        }
        return data
    }
}

/// Something that happened, for whoever has to know on another thread, and how often.
final class Mark: @unchecked Sendable {
    private let lock = NSLock()
    private var value = 0
    var count: Int { lock.withLock { value } }
    var isSet: Bool { count > 0 }
    /// True the first time.
    @discardableResult func set() -> Bool {
        lock.withLock {
            value += 1
            return value == 1
        }
    }
}

/// A bad connection, or whatever else stands between every Mac and the server. A test
/// decides what becomes of each request.
final class Way: @unchecked Sendable {
    enum Act: Sendable {
        case pass
        /// It never gets there, and nobody answers.
        case cut
        /// It gets there, and the answer is lost.
        case lose
        /// It never gets there. Something else answers.
        case refuse(Int, String)
    }

    private final class Rule: @unchecked Sendable {
        private let lock = NSLock()
        private var rule: @Sendable (String) -> Act = { _ in .pass }
        func set(_ rule: @escaping @Sendable (String) -> Act) { lock.withLock { self.rule = rule } }
        func act(_ name: String) -> Act { lock.withLock { rule }(name) }
    }

    let port: UInt16
    private let fd: Int32
    private let rule = Rule()

    init(to server: UInt16) throws {
        (fd, port) = try Loopback.reserve()
        guard listen(fd, 16) == 0 else { throw CustodyFailure.unavailable }
        Thread { [fd, rule] in
            while case let peer = accept(fd, nil, nil), peer >= 0 {
                Thread {
                    Self.carry(peer, to: server, rule)
                    _ = close(peer)
                }.start()
            }
        }.start()
    }

    deinit {
        _ = shutdown(fd, Int32(SHUT_RDWR))
        _ = close(fd)
    }

    var origin: String { "http://127.0.0.1:\(port)" }
    var server: SyncServer { .own(origin) }

    /// From now on `act` hears the name of every request, such as `append`.
    func set(_ act: @escaping @Sendable (String) -> Act) { rule.set(act) }
    func clear() { set { _ in .pass } }

    /// The first request with this name and all that follow reach the server, and nobody
    /// hears back.
    func lose(from name: String) { set(.lose, from: name) }
    /// None of them gets there.
    @discardableResult func cut(from name: String) -> Mark { set(.cut, from: name) }
    /// None of them is taken. The server wants a break, and doesn't say for how long. Nobody
    /// tries that again by itself, as they would after silence.
    func refuse(from name: String, nth: Int = 1) { set(.refuse(429, #"{"v":1,"error":"throttled"}"#), from: name, nth: nth) }

    @discardableResult private func set(_ act: Act, from name: String, nth: Int = 1) -> Mark {
        let begun = Mark()
        set { now in
            if now == name { begun.set() }
            return begun.count >= nth ? act : .pass
        }
        return begun
    }

    /// Holds the first request with this name until the test lets it `go`. That one ends
    /// as `act` says, and everything after it passes. The `slow` one takes a second.
    func hold(_ name: String, slow: String? = nil, then act: Act = .cut) -> Held {
        let held = Held()
        set { now in
            if now == slow { Thread.sleep(forTimeInterval: 1) }
            return now == name && held.catches() ? act : .pass
        }
        return held
    }

    final class Held: @unchecked Sendable {
        private let caught = Mark()
        private let gate = DispatchSemaphore(value: 0)
        /// Someone waits for an answer.
        var isWaiting: Bool { caught.isSet }
        func go() { gate.signal() }

        fileprivate func catches() -> Bool {
            let first = caught.set()
            if first { _ = gate.wait(timeout: .now() + 10) }
            return first
        }
    }

    private static func carry(_ peer: Int32, to server: UInt16, _ rule: Rule) {
        let end = Data("\r\n\r\n".utf8)
        var request = Loopback.read(peer) { $0.range(of: end) != nil }
        guard let head = request.range(of: end) else { return }
        let lines = String(decoding: request[..<head.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
        let size = lines.first { $0.lowercased().hasPrefix("content-length:") }
            .flatMap { Int($0.split(separator: ":")[1].trimmingCharacters(in: .whitespaces)) } ?? 0
        let missing = head.upperBound + size - request.count
        if missing > 0 { request += Loopback.read(peer) { $0.count >= missing } }
        let name = lines[0].split(separator: " ").dropFirst().first?.split(separator: "/").last.map(String.init) ?? ""
        let act = rule.act(name)
        switch act {
        case .cut: return
        case .refuse(let status, let body):
            Loopback.write(Data("HTTP/1.1 \(status) No\r\nContent-Length: \(body.utf8.count)\r\nConnection: close\r\n\r\n\(body)".utf8), to: peer)
        case .pass, .lose:
            guard let reached = try? Loopback.reach(server) else { return }
            defer { _ = close(reached) }
            // One request on each connection, so that its answer ends where the connection does.
            let rest = request[request.range(of: Data("\r\n".utf8))!.upperBound...]
            Loopback.write(Data("\(lines[0])\r\nConnection: close\r\n".utf8) + rest, to: reached)
            let answer = Loopback.read(reached)
            if case .pass = act { Loopback.write(answer, to: peer) }
        }
    }
}
