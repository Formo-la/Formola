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

// One run, local to one invocation and bound to one selected store. The worker
// asks one thing at a time and waits for the answer. No endpoint, account,
// opaque slot id or command is published.
final class WorkerControl {
    let request: Data
    /// Seconds the complete run may take, with every answer a person gives.
    let limit: UInt64
    let exchange: (UInt8, Data) throws -> Data
    /// This installation's account record, for a run that may use it.
    let account: (any AnchorStore)?
    var pending: (any AnchorStore)?
    var dispatched = false
    var response: Data?

    init(request: Data, limit: UInt64 = 180, account: (any AnchorStore)? = nil,
         exchange: @escaping (UInt8, Data) throws -> Data) {
        self.request = request
        self.limit = limit
        self.account = account
        self.exchange = exchange
    }
}

struct CustodyChannel {
    private enum Selection: Equatable {
        case fresh
        case observed(UUID?)
    }

    private enum ChannelFailure: Error { case disconnected }

    /// Signing out leaves this in the account record, never a second identity.
    private static let signedOut = Data([0])

    private let store: any AnchorStore
    private var selection = Selection.fresh
    private var request = Selection.fresh

    init(store: any AnchorStore) { self.store = store }

    static func retire(store: any AnchorStore) throws {
        guard var current = try store.read() else { throw CustodyFailure.continuity }
        let size = current.bytes.count
        defer { current.bytes.resetBytes(in: 0..<size) }
        try store.revoke(expected: current.revision)
    }

    // Both endpoints are private, connected and close-on-exec. Only the
    // verified child inherits a duplicate as its standard input.
    static func run(store: any AnchorStore, control: WorkerControl? = nil, launch: (FileHandle) throws -> Void) throws {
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
        try channel.serve(host.fileDescriptor, control: control)
    }

    private func sendControl(_ fd: Int32, _ kind: UInt8, _ data: inout Data) throws {
        guard data.count <= 8192 else { throw CustodyFailure.unavailable }
        let deadline = DispatchTime.now().uptimeNanoseconds + 5_000_000_000
        var header = Data([2, kind, UInt8(data.count >> 8), UInt8(data.count & 255)])
        try transfer(fd, &header, receiving: false, deadline: deadline)
        if !data.isEmpty { try transfer(fd, &data, receiving: false, deadline: deadline) }
    }

    private func handle(_ control: WorkerControl, _ fd: Int32, _ kind: UInt8,
                        _ size: Int, _ deadline: UInt64) throws {
        guard (1...8).contains(kind), kind == 1 || size <= 8192 else { throw CustodyFailure.unavailable }
        var data = Data(count: size)
        defer { data.resetBytes(in: 0..<size) }
        if size > 0 { try transfer(fd, &data, receiving: true, deadline: deadline) }
        if kind == 1 {
            control.response = data
            return
        }
        var reply = try control.exchange(kind, data)
        defer { reply.resetBytes(in: 0..<reply.count) }
        try sendControl(fd, kind, &reply)
    }

    // Only the worker reads inside this record. A refusal is an answer here, so
    // the worker still finishes what it can without an account.
    private mutating func serveRecord(_ version: UInt8, _ account: any AnchorStore, _ fd: Int32, _ kind: UInt8,
                              _ size: Int, _ deadline: UInt64) throws {
        guard (1...3).contains(kind), (kind == 2) == (size > 0), size <= Anchor.limit
        else { throw CustodyFailure.unavailable }
        var next = Data(count: size)
        var kept = Data()
        defer {
            next.resetBytes(in: 0..<next.count)
            kept.resetBytes(in: 0..<kept.count)
        }
        if size > 0 { try transfer(fd, &next, receiving: true, deadline: deadline) }
        var status: UInt8 = 0
        do {
            let current = try account.read()
            if version == 4 {
                // Require the same one-use material we read before a confirmation or fetch.
                let observed = Selection.observed(current?.revision)
                if kind == 1 { request = observed }
                else if request != observed { throw CustodyFailure.continuity }
            }
            if kind == 1 {
                if let current, current.bytes != Self.signedOut { kept = current.bytes } else { status = 1 }
            } else if kind == 2 || current != nil {
                let saved = Anchor(revision: UUID(), bytes: kind == 2 ? next : Self.signedOut)
                try account.replace(expected: current?.revision, next: saved)
                if version == 4 { request = .observed(saved.revision) }
            }
        } catch {
            status = (error as? CustodyFailure ?? .unavailable).rawValue
        }
        try reply(fd, status, kept.count, deadline, version: version)
        if !kept.isEmpty { try transfer(fd, &kept, receiving: false, deadline: deadline) }
    }

    // A verified invocation has a bounded lifetime, including terminal EOF. A
    // worker reports every few seconds whatever it does, so silence ends the run.
    // Once a frame starts, its complete transfer shares a five-second deadline.
    mutating func serve(_ fd: Int32, control: WorkerControl? = nil) throws {
        let end = DispatchTime.now().uptimeNanoseconds + (control?.limit ?? 0) * 1_000_000_000
        if let control {
            var data = control.request
            try sendControl(fd, 0, &data)
            control.dispatched = true
        }
        while true {
            if let control {
                let silence: UInt64 = control.response == nil ? 60_000_000_000 : 5_000_000_000
                let now = DispatchTime.now().uptimeNanoseconds
                guard ready(fd, POLLIN, by: min(end, now + silence)) else { throw CustodyFailure.unavailable }
            }
            var version: UInt8 = 0
            let n = recv(fd, &version, 1, 0)
            if n == 0 {
                guard control == nil || control?.response != nil else { throw CustodyFailure.unavailable }
                return
            }
            guard n == 1, control?.response == nil else { throw CustodyFailure.unavailable }
            let deadline = DispatchTime.now().uptimeNanoseconds + 5_000_000_000
            do {
                guard version == 1 || (2...4).contains(version) && control != nil
                else { throw CustodyFailure.unavailable }
                var header = Data(count: 3)
                try transfer(fd, &header, receiving: true, deadline: deadline)
                let size = Int(header[1]) * 256 + Int(header[2])
                if version == 2, let control {
                    try handle(control, fd, header[0], size, deadline)
                    continue
                }
                if version == 3 || version == 4 {
                    guard let record = version == 3 ? control?.account : control?.pending else { throw CustodyFailure.unavailable }
                    try serveRecord(version, record, fd, header[0], size, deadline)
                    continue
                }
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

    private func reply(_ fd: Int32, _ status: UInt8, _ size: Int, _ deadline: UInt64,
                       version: UInt8 = 1) throws {
        var frame = Data([version, status, UInt8(size >> 8), UInt8(size & 255)])
        try transfer(fd, &frame, receiving: false, deadline: deadline)
    }

    // A signal in this process never ends a run.
    private func ready(_ fd: Int32, _ event: Int32, by deadline: UInt64) -> Bool {
        var item = pollfd(fd: fd, events: Int16(event), revents: 0)
        while true {
            let now = DispatchTime.now().uptimeNanoseconds
            guard now < deadline else { return false }
            let n = poll(&item, 1, Int32(min((deadline - now + 999_999) / 1_000_000, 60_000)))
            if n > 0 { return true }
            if n < 0, errno != EINTR { return false }
        }
    }

    private func transfer(_ fd: Int32, _ bytes: inout Data, receiving: Bool, deadline: UInt64) throws {
        #if os(macOS)
        let sendFlags = MSG_DONTWAIT
        #else
        let sendFlags = Int32(MSG_DONTWAIT | MSG_NOSIGNAL)
        #endif
        try bytes.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) throws -> Void in
            guard let start = raw.baseAddress else { throw ChannelFailure.disconnected }
            var offset = 0
            while offset < raw.count {
                guard ready(fd, receiving ? POLLIN : POLLOUT, by: deadline)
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
