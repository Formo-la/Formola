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

    /// A run that belongs to this installation rather than to one workspace. None
    /// of them can name an existing slot.
    enum Scope: String { case setup, join, recovery, account, request }

    init(_ scope: Scope, home: URL) throws {
        material = try Self.material(home: home, suffix: [scope.rawValue])
    }

    private static func material(home: URL, suffix: [String]) throws -> Data {
        guard home.isFileURL, isCanonicalLocalPath(home.path) else { throw CustodyFailure.continuity }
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

enum CustodyWorker {
    static func invoke(identity: any CustodyIdentity, store: any AnchorStore,
                       control: WorkerControl) throws {
        let child = Process()
        let exited = DispatchSemaphore(value: 0)
        child.terminationHandler = { _ in exited.signal() }
        child.standardOutput = FileHandle.nullDevice
        child.standardError = FileHandle.nullDevice
        child.arguments = []
        child.environment = [:]
        var trusted = false
        defer {
            // The closed channel already tells a trusted worker to stop. Give it the
            // time to finish a write it began, then end it.
            if child.isRunning, !trusted || exited.wait(timeout: .now() + 10) != .success {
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
            trusted = true
        }
        guard exited.wait(timeout: .now() + 5) == .success,
              child.terminationReason == .exit, child.terminationStatus == 0 else { throw CustodyFailure.unavailable }
    }
}
