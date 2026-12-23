#if os(macOS)
import Foundation
import CryptoKit
import LocalAuthentication
import Security

// The private group belongs to the signed parent, never the worker. Using
// the data protection keychain is mandatory even on macOS. No sync or UI.
struct KeychainAnchorStore: AnchorStore {
    private let service: String
    private let account: String
    private let group: String
    private static let tombstone = Data([0])

    init(slot: UUID) throws {
        try self.init(service: "formola.sync.anchor.v1", account: slot.uuidString.lowercased())
    }

    init(index binding: CustodyBinding) throws {
        try self.init(service: "formola.sync.binding.v1", account: binding.digest)
    }

    init(account binding: CustodyBinding) throws {
        try self.init(service: "formola.account.v1", account: binding.digest)
    }

    private init(service: String, account: String) throws {
        guard let task = SecTaskCreateFromSelf(nil),
              let appID = SecTaskCopyValueForEntitlement(
                task, "com.apple.application-identifier" as CFString, nil) as? String,
              !appID.isEmpty else { throw CustodyFailure.unavailable }
        self.service = service
        self.account = account
        group = appID
    }

    private var query: [CFString: Any] {
        let context = LAContext()
        context.interactionNotAllowed = true
        return [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: service,
            kSecAttrAccount: account,
            kSecAttrAccessGroup: group,
            kSecAttrSynchronizable: false,
            kSecUseDataProtectionKeychain: true,
            kSecUseAuthenticationContext: context
        ]
    }

    private func check(_ result: OSStatus) throws {
        switch result {
        case errSecSuccess: return
        case errSecInteractionNotAllowed, errSecAuthFailed: throw CustodyFailure.locked
        case errSecDuplicateItem, errSecItemNotFound: throw CustodyFailure.continuity
        default: throw CustodyFailure.unavailable
        }
    }

    func read() throws -> Anchor? {
        var attributes = query
        attributes[kSecReturnAttributes] = true
        attributes[kSecReturnData] = true
        attributes[kSecMatchLimit] = kSecMatchLimitOne
        var value: CFTypeRef?
        let status = SecItemCopyMatching(attributes as CFDictionary, &value)
        if status == errSecItemNotFound { return nil }
        try check(status)
        guard let item = value as? [CFString: Any],
              (item[kSecAttrAccessible] as? String) == (kSecAttrAccessibleWhenUnlockedThisDeviceOnly as String),
              let label = item[kSecAttrGeneric] as? Data,
              let bytes = item[kSecValueData] as? Data,
              (1...Anchor.limit).contains(bytes.count) else { throw CustodyFailure.continuity }
        if label == Self.tombstone { throw CustodyFailure.revoked }
        guard label.count == 36, let revision = UUID(uuidString: String(decoding: label, as: UTF8.self)),
              label == Data(revision.uuidString.utf8) else { throw CustodyFailure.continuity }
        return Anchor(revision: revision, bytes: bytes)
    }

    func replace(expected: UUID?, next: Anchor) throws {
        let label = Data(next.revision.uuidString.utf8)
        guard let expected else {
            var attributes = query
            attributes[kSecAttrAccessible] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
            attributes[kSecAttrGeneric] = label
            attributes[kSecValueData] = next.bytes
            try check(SecItemAdd(attributes as CFDictionary, nil))
            return
        }
        try change(expected: expected, label: label, bytes: next.bytes)
    }

    func revoke(expected: UUID) throws {
        // Keep the slot occupied so a stale process cannot install a new key.
        try change(expected: expected, label: Self.tombstone, bytes: Self.tombstone)
    }

    private func change(expected: UUID, label: Data, bytes: Data) throws {
        var match = query
        match[kSecAttrGeneric] = Data(expected.uuidString.utf8)
        match[kSecAttrAccessible] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        let update: [CFString: Any] = [kSecAttrGeneric: label, kSecValueData: bytes]
        try check(SecItemUpdate(match as CFDictionary, update as CFDictionary))
    }
}

// Verified sibling only. No arbitrary command, argument, environment or
// verifier can be supplied to the session adapter.
private struct SignedCustodyWorker: CustodyIdentity {
    let installation: Installation
    let requirement: SecRequirement
    let flags = SecCSFlags(rawValue: 0)

    init(_ installation: Installation) throws {
        self.installation = installation
        guard let task = SecTaskCreateFromSelf(nil),
              let team = SecTaskCopyValueForEntitlement(
                task, "com.apple.developer.team-identifier" as CFString, nil) as? String,
              let bundle = Bundle.main.bundleIdentifier,
              team.range(of: #"^[A-Z0-9]{10}\z"#, options: .regularExpression) != nil,
              bundle.range(of: #"^[A-Za-z0-9.-]{1,180}\z"#, options: .regularExpression) != nil
            else { throw CustodyFailure.unavailable }
        let rule = "anchor apple generic and identifier \"\(bundle).sync\" and certificate leaf[subject.OU] = \"\(team)\""
        var parsed: SecRequirement?
        guard SecRequirementCreateWithString(rule as CFString, SecCSFlags(rawValue: 0), &parsed) == errSecSuccess,
              let parsed else { throw CustodyFailure.unavailable }
        requirement = parsed
    }

    func verifiedFile() throws -> URL {
        let helper = try installation.verifiedExecutable()
        let url = helper.deletingLastPathComponent().appendingPathComponent("formola-sync")
        var file: SecStaticCode?
        guard url.resolvingSymlinksInPath().path == url.path,
              SecStaticCodeCreateWithPath(url as CFURL, flags, &file) == errSecSuccess, let file,
              SecStaticCodeCheckValidity(file, flags, requirement) == errSecSuccess
            else { throw CustodyFailure.unavailable }
        return url
    }

    func verifyRunning(_ pid: Int32) throws {
        var running: SecCode?
        let selector = [kSecGuestAttributePid: NSNumber(value: pid)] as CFDictionary
        guard SecCodeCopyGuestWithAttributes(nil, selector, flags, &running) == errSecSuccess,
              let running, SecCodeCheckValidity(running, flags, requirement) == errSecSuccess
            else { throw CustodyFailure.unavailable }
    }
}

/// One protected item for each entry. Only a signed release carries the entitlement.
private struct KeychainVault: Vault {
    func index(_ binding: CustodyBinding) throws -> any AnchorStore { try KeychainAnchorStore(index: binding) }
    func anchor(_ slot: UUID) throws -> any AnchorStore { try KeychainAnchorStore(slot: slot) }
    func account(_ binding: CustodyBinding) throws -> any AnchorStore { try KeychainAnchorStore(account: binding) }
}

extension SyncWorker {
    /// The verified worker and protected storage of a signed release. Without either
    /// there is no sync, and nothing weaker takes their place.
    package convenience init(signed installation: Installation) throws {
        do {
            self.init(installation, identity: try SignedCustodyWorker(installation), vault: KeychainVault())
        } catch let failure as CustodyFailure { throw SyncFailure(failure) }
    }
}

extension CustodyBinding {
    /// Names an entry without writing identities or a folder into the keychain.
    var digest: String { Data(SHA256.hash(data: material)).base64EncodedString() }
}
#endif
