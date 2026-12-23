import Foundation
#if os(macOS)
import CryptoKit
import LocalAuthentication
import Security
#endif

/// The owner explicitly offers a single-use invitation to their other trusted Macs.
/// A successful write tells us nothing about delivery. Rust still checks the invitation,
/// the signed-in recipient, expiration and the owner's separate grant.
package protocol PersonalHandoff: Sendable {
    func offer(link: String, expires: Int, account: String, origin: String, handle: String) async -> Bool
    func receive(account: String, origin: String, handle: String) async -> String?
    func forget(expires: Int, account: String, origin: String, handle: String) async
}

/// Keep the storage boundary injectable. Tests must never touch a person's iCloud Keychain.
protocol HandoffVault: Sendable {
    func write(_ data: Data, to slot: Data) async -> Bool
    func read(_ slot: Data) async -> Data?
    func remove(_ slot: Data, matching: Data) async
}

package struct KeychainHandoff: PersonalHandoff {
    private let accounts: String
    private let relay: String
    private let vault: any HandoffVault
    private let now: @Sendable () -> Int

    // The opaque link already identifies its relay and workspace. Never add
    // an account identifier, profile, session or workspace key to the item.
    private struct Offer: Codable {
        let link: String
        let expires: Int

        func valid(at time: Int) -> Bool {
            let prefix = "formola://invite/v1#"
            return time >= 0 && expires > time && expires - time <= 7 * 86400 &&
                link.utf8.count <= 6144 && link.hasPrefix(prefix) && link.utf8.count > prefix.utf8.count &&
                link.utf8.dropFirst(prefix.utf8.count).allSatisfy { byte in
                    switch byte {
                    case 45, 48...57, 65...90, 95, 97...122: true
                    default: false
                    }
                }
        }
    }

    init?(service: SyncServer?, vault: any HandoffVault, now: @escaping @Sendable () -> Int) {
        guard case .hosted(let accounts, let relay) = service,
              [accounts, relay].allSatisfy({ (1...2048).contains($0.utf8.count) && !$0.utf8.contains(0) })
        else { return nil }
        self.accounts = accounts
        self.relay = relay
        self.vault = vault
        self.now = now
    }

    #if os(macOS)
    /// A development build without its own entitled access group has no such route.
    package init?(service: SyncServer?) {
        guard service?.isHosted == true, let task = SecTaskCreateFromSelf(nil),
              let group = SecTaskCopyValueForEntitlement(task, "com.apple.application-identifier" as CFString, nil) as? String,
              !group.isEmpty else { return nil }
        self.init(service: service, vault: AppleHandoffVault(group: group), now: { Int(Date().timeIntervalSince1970) })
    }
    #endif

    private func slot(_ account: String, _ origin: String, _ handle: String) -> Data? {
        guard !Task.isCancelled, relay.utf8.elementsEqual(origin.utf8),
              account.utf8.count == 32, handle.utf8.count == 64,
              (account + handle).utf8.allSatisfy({ (48...57).contains($0) || (97...102).contains($0) })
        else { return nil }
        return Data([accounts, relay, account, handle].joined(separator: "\0").utf8)
    }

    package func offer(link: String, expires: Int, account: String, origin: String, handle: String) async -> Bool {
        let offer = Offer(link: link, expires: expires)
        guard let slot = slot(account, origin, handle), offer.valid(at: now()),
              let data = try? JSONEncoder().encode(offer) else { return false }
        return await vault.write(data, to: slot)
    }

    package func receive(account: String, origin: String, handle: String) async -> String? {
        guard let slot = slot(account, origin, handle), let data = await vault.read(slot), !Task.isCancelled else { return nil }
        guard data.count <= 8192, let offer = try? JSONDecoder().decode(Offer.self, from: data) else { return nil }
        let time = now()
        // A slow clock may see a fresh invitation as too far in the future.
        // An owner may have replaced an expired offer since the read.
        if offer.expires <= time { await vault.remove(slot, matching: data) }
        return offer.valid(at: time) ? offer.link : nil
    }

    package func forget(expires: Int, account: String, origin: String, handle: String) async {
        // An old window or a restored Mac must not withdraw a later handoff.
        guard let slot = slot(account, origin, handle), let data = await vault.read(slot), !Task.isCancelled,
              data.count <= 8192, let offer = try? JSONDecoder().decode(Offer.self, from: data),
              offer.expires == expires else { return }
        await vault.remove(slot, matching: data)
    }
}

#if os(macOS)
/// Independent of device-only custody. A matching synchronizable item propagates
/// through the system keychain and may also migrate via an encrypted backup.
private actor AppleHandoffVault: HandoffVault {
    let group: String

    init(group: String) { self.group = group }

    private func query(_ slot: Data) -> [CFString: Any] {
        let context = LAContext()
        context.interactionNotAllowed = true
        return [
            kSecClass: kSecClassGenericPassword,
            kSecAttrAccessGroup: group,
            kSecAttrService: "la.formo.formola.personal.invitation.v1",
            kSecAttrAccount: Data(SHA256.hash(data: slot)).base64EncodedString(),
            kSecUseDataProtectionKeychain: true,
            kSecUseAuthenticationContext: context,
            kSecAttrAccessible: kSecAttrAccessibleWhenUnlocked,
            kSecAttrSynchronizable: true
        ]
    }

    func write(_ data: Data, to slot: Data) -> Bool {
        guard !Task.isCancelled else { return false }
        let key = query(slot)
        let update: [CFString: Any] = [kSecValueData: data, kSecAttrGeneric: Data(SHA256.hash(data: data))]
        let status = SecItemAdd(key.merging(update) { _, new in new } as CFDictionary, nil)
        if status != errSecDuplicateItem { return status == errSecSuccess }
        guard !Task.isCancelled else { return false }
        return SecItemUpdate(key as CFDictionary, update as CFDictionary) == errSecSuccess
    }

    func read(_ slot: Data) -> Data? {
        var key = query(slot)
        key[kSecReturnData] = true
        key[kSecMatchLimit] = kSecMatchLimitOne
        var result: CFTypeRef?
        guard SecItemCopyMatching(key as CFDictionary, &result) == errSecSuccess else { return nil }
        return result as? Data
    }

    func remove(_ slot: Data, matching: Data) {
        var key = query(slot)
        key[kSecAttrGeneric] = Data(SHA256.hash(data: matching))
        // Cleanup is best effort. Only the worker can revoke or consume an invitation.
        SecItemDelete(key as CFDictionary)
    }
}
#endif
