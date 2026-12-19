import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

enum CustodyFailure: UInt8, Error {
    case locked = 2, revoked = 3, continuity = 4, unavailable = 5
}

// Only the trusted host chooses the slot. Its non-secret revision is the only
// state retained between requests. An absent item can only be added once.
struct Anchor {
    static let limit = 1024
    let revision: UUID
    var bytes: Data
}

protocol AnchorStore {
    func read() throws -> Anchor?
    func replace(expected: UUID?, next: Anchor) throws
    func revoke(expected: UUID) throws
}

struct CustodyChannel {
    private enum Selection: Equatable {
        case fresh
        case observed(UUID?)
    }

    private enum ChannelFailure: Error { case disconnected }

    private let store: any AnchorStore
    private var selection = Selection.fresh

    init(store: any AnchorStore) { self.store = store }

    static func retire(store: any AnchorStore) throws {
        guard var current = try store.read() else { throw CustodyFailure.continuity }
        let size = current.bytes.count
        defer { current.bytes.resetBytes(in: 0..<size) }
        try store.revoke(expected: current.revision)
    }

    // Both endpoints are private, connected and close-on-exec. Only the
    // verified child inherits a duplicate as its standard input.
    static func run(store: any AnchorStore, launch: (FileHandle) throws -> Void) throws {
        var pair = [Int32](repeating: -1, count: 2)
        #if os(macOS)
        let kind = SOCK_STREAM
        #else
        let kind = Int32(SOCK_STREAM.rawValue | SOCK_CLOEXEC.rawValue)
        #endif
        guard socketpair(AF_UNIX, kind, 0, &pair) == 0 else { throw CustodyFailure.unavailable }
        let host = FileHandle(fileDescriptor: pair[0], closeOnDealloc: true)
        let worker = FileHandle(fileDescriptor: pair[1], closeOnDealloc: true)
        defer { try? host.close() }
        do {
            for fd in pair {
                guard fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 else { throw CustodyFailure.unavailable }
            }
            #if os(macOS)
            var enabled: Int32 = 1
            guard setsockopt(pair[0], SOL_SOCKET, SO_NOSIGPIPE, &enabled,
                             socklen_t(MemoryLayout<Int32>.size)) == 0
                else { throw CustodyFailure.unavailable }
            #endif
            try launch(worker)
            try worker.close()
        } catch {
            try? worker.close()
            throw error
        }
        var channel = CustodyChannel(store: store)
        try channel.serve(host.fileDescriptor)
    }

    // Wait for an idle worker without polling. After its first byte, impose
    // one absolute deadline on the complete frame, even with fragmented I/O.
    mutating func serve(_ fd: Int32) throws {
        while true {
            var version: UInt8 = 0
            let n = recv(fd, &version, 1, 0)
            if n == 0 { return }
            guard n == 1 else { throw CustodyFailure.unavailable }
            let deadline = DispatchTime.now().uptimeNanoseconds + 5_000_000_000
            do {
                guard version == 1 else { throw CustodyFailure.unavailable }
                var header = Data(count: 3)
                try transfer(fd, &header, receiving: true, deadline: deadline)
                let size = Int(header[1]) * 256 + Int(header[2])
                switch (header[0], size) {
                case (1, 0):
                    try read(fd, deadline)
                case (2, 1...Anchor.limit):
                    guard case let .observed(expected) = selection else { throw CustodyFailure.continuity }
                    var next = Anchor(revision: UUID(), bytes: Data(count: size))
                    defer { next.bytes.resetBytes(in: 0..<size) }
                    try transfer(fd, &next.bytes, receiving: true, deadline: deadline)
                    try store.replace(expected: expected, next: next)
                    selection = .observed(next.revision)
                    try reply(fd, 0, 0, deadline)
                default:
                    throw CustodyFailure.unavailable
                }
            } catch is ChannelFailure {
                throw CustodyFailure.unavailable
            } catch {
                let reason = error as? CustodyFailure ?? .unavailable
                try? reply(fd, reason.rawValue, 0, deadline)
                throw reason
            }
        }
    }

    private mutating func read(_ fd: Int32, _ deadline: UInt64) throws {
        guard var item = try store.read() else {
            guard selection == .fresh || selection == .observed(nil) else {
                throw CustodyFailure.continuity
            }
            selection = .observed(nil)
            try reply(fd, 1, 0, deadline)
            return
        }
        let size = item.bytes.count
        defer { item.bytes.resetBytes(in: 0..<size) }
        let current = Selection.observed(item.revision)
        guard selection == .fresh || selection == current,
              (1...Anchor.limit).contains(size) else { throw CustodyFailure.continuity }
        selection = current
        try reply(fd, 0, size, deadline)
        try transfer(fd, &item.bytes, receiving: false, deadline: deadline)
    }

    private func reply(_ fd: Int32, _ status: UInt8, _ size: Int, _ deadline: UInt64) throws {
        var frame = Data([1, status, UInt8(size >> 8), UInt8(size & 255)])
        try transfer(fd, &frame, receiving: false, deadline: deadline)
    }

    private func transfer(_ fd: Int32, _ bytes: inout Data, receiving: Bool, deadline: UInt64) throws {
        let event = Int16(receiving ? POLLIN : POLLOUT)
        var ready = pollfd(fd: fd, events: event, revents: 0)
        #if os(macOS)
        let sendFlags = MSG_DONTWAIT
        #else
        let sendFlags = Int32(MSG_DONTWAIT | MSG_NOSIGNAL)
        #endif
        try bytes.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) throws -> Void in
            guard let start = raw.baseAddress else { throw ChannelFailure.disconnected }
            var offset = 0
            while offset < raw.count {
                let now = DispatchTime.now().uptimeNanoseconds
                guard now < deadline else { throw ChannelFailure.disconnected }
                let remaining = Int32((deadline - now + 999_999) / 1_000_000)
                guard poll(&ready, 1, remaining) > 0, ready.revents & event != 0
                    else { throw ChannelFailure.disconnected }
                let address = start.advanced(by: offset)
                let n: Int
                if receiving {
                    n = recv(fd, address, raw.count - offset, Int32(MSG_DONTWAIT))
                } else {
                    n = send(fd, address, raw.count - offset, sendFlags)
                }
                guard n > 0 else { throw ChannelFailure.disconnected }
                offset += n
            }
        }
    }
}
