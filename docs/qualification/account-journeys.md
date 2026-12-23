# Account and workspace journeys

## Before implementation, 23 December 2026

The owner found dev.85 unacceptable. This is a scenario walkthrough against PR 29 and the actual native routes, without a claim of observed user testing. Apply Journey Before Implementation to the extension. Replay these paths in the integrated app. Check screen reader output, keyboard access and a physical second device separately.

| Person and entry | Necessary decisions and success | Interruption and return |
| --- | --- | --- |
| Write an issue offline | Open or create a workspace. Write. See the local save. No enrollment, account lookup or network prompt. | Quit and reopen. The same person owns the same text. |
| Keep this workspace on other devices | Open Sync from the workspace, menu or command search. Choose the hosted path when configured. Sign in once if needed. Confirm the workspace, who gets a copy and where to keep the recovery key. See when changes reach the server. | Cancel before sending, stay local. Reopen a pending setup. Signing out pauses access. Signing back in restores the same membership. No automatic upload on sign-in. |
| Use an independent service | Choose your own server explicitly. Verify its address before disclosure. Keep operator enrollment separate from ordinary account setup. | Preserve the reviewed destination and pending work through refusal or outage. Never fall back to a different service. |
| Use a second device or invite someone | From Sync choose Add device or Invite. Share one private invitation with the intended person. On another device open Join, inspect destination, choose whether to request access. The owner may be offline. Later the owner reviews who asked and approves that device. The recipient returns to finish without the owner present. Reuse the existing person on a second device. | Close both apps between steps. A declined, replaced, expired or wrongly addressed invitation grants no access. Recover without duplicate people or workspaces. A lost response needs reconciliation before retry. |
| Check progress or recover | Start at local status. See waiting changes and the first action that can resolve them. Look under management for devices, recovery and diagnostics. After losing devices, use the saved key to open a separate copy. | Preserve unsent work and distinguish a verified copy from a current server state. A key cannot grant authority to the old group. Removal stops future delivery. |

## Challenge the steps

The current [setup](../../apps/mac/Sources/FormolaInterface/SyncSetup.swift) makes people choose a server even when only one works. [Pairing](../../crates/formola-sync/src/bin/formola-sync/pair.rs) holds two processes open for a live handshake and confirmation. Pressing Continue fewer times cannot remove the five-minute meeting. Extending a live connection to days would keep polling and still lose the session on quit. Account-only admission would let a directory impersonate a device. A public reusable link would widen disclosure. Neither preserves the existing guarantees.

Prefer an expiring private invitation and a device-specific request. Keep one bounded pending admission per workspace, no background polling for an absent person. Keep the owner's explicit grant and use the existing signed membership change, local identity and new device keys. A link forwarded to the wrong person is a real threat. Bind hosted requests to an authenticated recipient and keep a trusted independent exchange where a server cannot attest identity. Preserve an explicit high-assurance live comparison for people who need it. An owner who lost every device cannot approve a new member through sign-in alone.

One independent recovery copy protects against losing the device and the account. A second manual round trip to the same file during ordinary setup adds no protection if the app already wrote and verified it. A silent backup beside the only device would not survive loss. Show the consequence once, keep later maintenance out of the normal path and never suggest an unverified copy is current.

## Comparison evidence

Documentation snapshots read on 23 December 2026, identified by SHA-256 prefix. These describe conventions and costs. They supply neither a security review nor evidence that someone completed Formola's journeys.

* [Syncthing](https://raw.githubusercontent.com/syncthing/docs/main/intro/getting-started.rst) `8eb6eec36785` uses mutual endpoint identification. It avoids a central identity provider but requires coordination.
* [Matrix](https://raw.githubusercontent.com/matrix-org/matrix-spec/main/content/client-server-api/modules/end_to_end_encryption.md) `571473620aea` separates one-time device material, verification and private key recovery. Cross-signing and secret storage bring significant custody obligations.
* [GitHub](https://raw.githubusercontent.com/github/docs/main/content/organizations/managing-membership-in-your-organization/inviting-users-to-join-your-organization.md) `0cf2f6cde4ff` uses an invitation link and checks the verified address for an email invitation. Its directory can establish an account. It cannot establish possession of private workspace keys.
