#if os(macOS) && (DEBUG || FORMOLA_DEVELOPMENT)
import CryptoKit
import Foundation
import Security

// Preview builds carry no signing identity, so macOS gives them no protected
// items of their own. A signed release cannot compile this file.

/// Everything in one ordinary keychain item of this login. macOS asks before another
/// program, or the next preview build, may read it. One item means one question.
final class DevelopmentVault: Vault {
    /// Without a revision the entry is retired. It keeps its place and never opens again.
    private struct Record: Codable {
        var revision: UUID?
        var bytes: Data
    }

    private struct Entry: AnchorStore {
        let vault: DevelopmentVault
        let key: String

        func read() throws -> Anchor? {
            guard let record = try vault.records()[key] else { return nil }
            guard let revision = record.revision else { throw CustodyFailure.revoked }
            guard (1...Anchor.limit).contains(record.bytes.count) else { throw CustodyFailure.continuity }
            return Anchor(revision: revision, bytes: record.bytes)
        }

        func replace(expected: UUID?, next: Anchor) throws {
            try vault.change(key, from: expected, to: Record(revision: next.revision, bytes: next.bytes))
        }

        func revoke(expected: UUID) throws {
            try vault.change(key, from: expected, to: Record(revision: nil, bytes: Data()))
        }
    }

    private let query: [CFString: Any]
    private let lock = NSLock()
    // Read once, so a long run never waits for a second question from macOS.
    private var known: (label: Data, records: [String: Record])?

    static let service = "la.formo.formola.development.sync"

    init(service: String = DevelopmentVault.service) {
        query = [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: "sync"]
    }

    func index(_ binding: CustodyBinding) throws -> any AnchorStore { try entry("binding/" + binding.digest) }
    func anchor(_ slot: UUID) throws -> any AnchorStore { try entry("anchor/" + slot.uuidString.lowercased()) }
    func account(_ binding: CustodyBinding) throws -> any AnchorStore { try entry("account/" + binding.digest) }

    /// Any question from macOS comes here, before a worker waits for the answer.
    private func entry(_ key: String) throws -> Entry {
        _ = try records()
        return Entry(vault: self, key: key)
    }

    private func records() throws -> [String: Record] {
        try lock.withLock { try load()?.records ?? [:] }
    }

    private func load() throws -> (label: Data, records: [String: Record])? {
        if let known { return known }
        var request = query
        request[kSecReturnAttributes] = true
        request[kSecReturnData] = true
        request[kSecMatchLimit] = kSecMatchLimitOne
        var value: CFTypeRef?
        let status = SecItemCopyMatching(request as CFDictionary, &value)
        if status == errSecItemNotFound { return nil }
        try Self.check(status)
        guard let item = value as? [CFString: Any], let label = item[kSecAttrGeneric] as? Data,
              let bytes = item[kSecValueData] as? Data,
              let records = try? JSONDecoder().decode([String: Record].self, from: bytes)
        else { throw CustodyFailure.continuity }
        known = (label, records)
        return known
    }

    private func change(_ key: String, from expected: UUID?, to next: Record) throws {
        try lock.withLock {
            // Another copy of this build may have changed a different entry meanwhile.
            for _ in 0..<5 {
                let current = try load()
                var records = current?.records ?? [:]
                if let record = records[key], record.revision == nil { throw CustodyFailure.revoked }
                guard records[key]?.revision == expected else { throw CustodyFailure.continuity }
                records[key] = next
                let label = Data(UUID().uuidString.utf8)
                let bytes = try JSONEncoder().encode(records)
                let status: OSStatus
                if let current {
                    var match = query
                    match[kSecAttrGeneric] = current.label
                    status = SecItemUpdate(match as CFDictionary,
                                           [kSecAttrGeneric: label, kSecValueData: bytes] as CFDictionary)
                } else {
                    var item = query
                    item[kSecAttrGeneric] = label
                    item[kSecValueData] = bytes
                    status = SecItemAdd(item as CFDictionary, nil)
                }
                known = nil
                if status == errSecItemNotFound || status == errSecDuplicateItem { continue }
                try Self.check(status)
                known = (label, records)
                return
            }
            throw CustodyFailure.unavailable
        }
    }

    private static func check(_ status: OSStatus) throws {
        switch status {
        case errSecSuccess: return
        case errSecInteractionNotAllowed, errSecAuthFailed, errSecUserCanceled: throw CustodyFailure.locked
        default: throw CustodyFailure.unavailable
        }
    }
}

/// A helper inside a preview bundle, or one named for `swift run`. An ad-hoc signature
/// names exact code, so what runs must be the very file that was checked.
struct DevelopmentHelper: CustodyIdentity {
    let file: URL
    /// Recorded when the bundle was built. Debug builds have none.
    let digest: String?

    static func digest(of bytes: Data) -> String {
        SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()
    }

    func verifiedFile() throws -> URL {
        // macOS may open a downloaded app from a folder it reaches through a link of its
        // own. The helper itself is never one.
        let folder = file.deletingLastPathComponent().resolvingSymlinksInPath()
        guard file.resolvingSymlinksInPath().path == folder.appendingPathComponent(file.lastPathComponent).path,
              let bytes = try? Data(contentsOf: file), digest == nil || digest == Self.digest(of: bytes)
        else { throw CustodyFailure.unavailable }
        return file
    }

    func verifyRunning(_ pid: Int32) throws {
        // The file could have been swapped between the first look and the start.
        let file = try verifiedFile()
        let flags = SecCSFlags(rawValue: 0)
        var code: SecStaticCode?
        var requirement: SecRequirement?
        var running: SecCode?
        let selector = [kSecGuestAttributePid: NSNumber(value: pid)] as CFDictionary
        guard SecStaticCodeCreateWithPath(file as CFURL, flags, &code) == errSecSuccess, let code,
              SecStaticCodeCheckValidity(code, flags, nil) == errSecSuccess,
              SecCodeCopyDesignatedRequirement(code, flags, &requirement) == errSecSuccess, let requirement,
              SecCodeCopyGuestWithAttributes(nil, selector, flags, &running) == errSecSuccess, let running,
              SecCodeCheckValidity(running, flags, requirement) == errSecSuccess
        else { throw CustodyFailure.unavailable }
    }
}

extension SyncWorker {
    /// For test workspaces in a preview build only. Tests keep their entries elsewhere.
    convenience init(development installation: Installation, worker: URL, digest: String?,
                     service: String = DevelopmentVault.service) {
        self.init(installation, identity: DevelopmentHelper(file: worker, digest: digest), vault: DevelopmentVault(service: service))
    }
}
#endif
