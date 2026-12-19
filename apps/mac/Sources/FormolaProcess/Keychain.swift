#if os(macOS)
import Foundation
import LocalAuthentication
import Security

// The private group belongs to the signed parent, never the worker. Using
// the data protection keychain is mandatory even on macOS. No sync or UI.
struct KeychainAnchorStore: AnchorStore {
    private let account: String
    private let group: String
    private static let tombstone = Data([0])

    init(slot: UUID) throws {
        guard let task = SecTaskCreateFromSelf(nil),
              let appID = SecTaskCopyValueForEntitlement(
                task, "com.apple.application-identifier" as CFString, nil) as? String,
              !appID.isEmpty else { throw CustodyFailure.unavailable }
        account = slot.uuidString.lowercased()
        group = appID
    }

    private var query: [CFString: Any] {
        let context = LAContext()
        context.interactionNotAllowed = true
        return [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: "formola.sync.anchor.v1",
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

/// Run on a serial background executor in the signed parent. Choose a fresh
/// private UUID for each installation, never one supplied by the workspace.
enum DeviceCustody {
    /// The launch closure must start a verified dedicated worker with this
    /// descriptor as stdin and return immediately. Never use the CLI session.
    static func serve(slot: UUID, launch: (FileHandle) throws -> Void) throws {
        try CustodyChannel.run(store: KeychainAnchorStore(slot: slot), launch: launch)
    }

    /// Local key retirement only. Complete group removal independently.
    static func retire(slot: UUID) throws {
        try CustodyChannel.retire(store: KeychainAnchorStore(slot: slot))
    }
}
#endif
