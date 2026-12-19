import Foundation
#if os(macOS)
import Darwin
#else
import Glibc
#endif

// Only the signed session adapter supplies these fields. Filesystem identity
// distinguishes installations even when their public workspace IDs agree.
struct CustodyBinding: Equatable {
    let material: Data

    init(home: URL, workspace: String, incarnation: String, person: String, device: String) throws {
        let ids = [workspace, incarnation, person, device]
        guard ids.allSatisfy({ UUID(uuidString: $0)?.uuidString.lowercased() == $0 }) else {
            throw CustodyFailure.continuity
        }
        self.material = try Self.material(home: home, suffix: ids)
    }

    static func recovery(home: URL) throws -> Data {
        try material(home: home, suffix: ["recovery"])
    }

    private static func material(home: URL, suffix: [String]) throws -> Data {
        guard home.isFileURL, home.path.hasPrefix("/"), !home.path.utf8.contains(0),
              let resolved = realpath(home.path, nil) else { throw CustodyFailure.continuity }
        defer { free(resolved) }
        guard String(cString: resolved).utf8.elementsEqual(home.path.utf8)
        else { throw CustodyFailure.continuity }
        guard let info = try? FileManager.default.attributesOfItem(atPath: home.path),
              info[.type] as? FileAttributeType == .typeDirectory,
              let uid = info[.ownerAccountID] as? NSNumber, uid.uint32Value == getuid(),
              let mode = info[.posixPermissions] as? NSNumber, mode.intValue & 0o077 == 0,
              let volume = info[.systemNumber] as? NSNumber,
              let directory = info[.systemFileNumber] as? NSNumber
        else { throw CustodyFailure.unavailable }
        let key = ["formola.custody.v1", uid.stringValue, volume.stringValue, directory.stringValue] + suffix
        return Data(key.joined(separator: "/").utf8)
    }
}

// The index is a separate device-only Keychain item. There is no read-or-
// create path, no reassignment, and no slot choice on the worker channel.
struct CustodyIndex {
    let entry: any AnchorStore

    func existing() throws -> UUID {
        guard var record = try entry.read() else { throw CustodyFailure.continuity }
        let count = record.bytes.count
        defer { record.bytes.resetBytes(in: 0..<count) }
        guard count == 36, let slot = UUID(uuidString: String(decoding: record.bytes, as: UTF8.self)),
              record.bytes == Data(slot.uuidString.lowercased().utf8),
              slot.uuid.6 >> 4 == 4, slot.uuid.8 >> 6 == 2 else { throw CustodyFailure.continuity }
        return slot
    }

    func reserve(slot: UUID = UUID()) throws -> UUID {
        guard try entry.read() == nil else { throw CustodyFailure.continuity }
        let record = Anchor(revision: UUID(), bytes: Data(slot.uuidString.lowercased().utf8))
        try entry.replace(expected: nil, next: record)
        return slot
    }
}

protocol CustodyIdentity {
    func verifiedFile() throws -> URL
    func verifyRunning(_ pid: Int32) throws
}

private final class InstalledAnchor: AnchorStore {
    let store: any AnchorStore
    var observed = false

    init(_ store: any AnchorStore) { self.store = store }

    func read() throws -> Anchor? {
        guard let current = try store.read() else { throw CustodyFailure.continuity }
        observed = true
        return current
    }

    func replace(expected: UUID?, next: Anchor) throws {
        guard observed, let expected else { throw CustodyFailure.continuity }
        try store.replace(expected: expected, next: next)
    }

    func revoke(expected: UUID) throws { throw CustodyFailure.unavailable }
}

enum CustodyWorker {
    static func run(identity: any CustodyIdentity, store: any AnchorStore) throws {
        let installed = InstalledAnchor(store)
        try invoke(identity: identity, store: installed, control: nil)
        guard installed.observed else { throw CustodyFailure.unavailable }
    }

    static func invoke(identity: any CustodyIdentity, store: any AnchorStore,
                       control: WorkerControl?) throws {
        let child = Process()
        let exited = DispatchSemaphore(value: 0)
        child.terminationHandler = { _ in exited.signal() }
        child.standardOutput = FileHandle.nullDevice
        child.standardError = FileHandle.nullDevice
        child.arguments = []
        child.environment = [:]
        defer {
            if child.isRunning {
                child.terminate()
                if exited.wait(timeout: .now() + 1) != .success && child.isRunning {
                    _ = kill(child.processIdentifier, SIGKILL)
                }
            }
        }
        try CustodyChannel.run(store: store, control: control) { endpoint in
            child.executableURL = try identity.verifiedFile()
            child.standardInput = endpoint
            do { try child.run() } catch { throw CustodyFailure.unavailable }
            // A replacement between verification and spawn must never receive
            // an anchor. No socket reads or writes occur before this returns.
            guard child.isRunning, child.processIdentifier > 0 else { throw CustodyFailure.unavailable }
            try identity.verifyRunning(child.processIdentifier)
            guard child.isRunning else { throw CustodyFailure.unavailable }
        }
        guard exited.wait(timeout: .now() + 5) == .success,
              child.terminationReason == .exit, child.terminationStatus == 0 else { throw CustodyFailure.unavailable }
    }
}
