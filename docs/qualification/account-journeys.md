# Account and workspace journeys

## Before implementation, 23 December 2026

The owner found dev.85 unacceptable. This is a scenario walkthrough against PR 29 and the actual native routes, without a claim of observed user testing. Apply Journey Before Implementation to the extension. Replay these paths in the integrated app. Check screen reader output, keyboard access and a physical second device separately.

| Person and entry | Necessary decisions and success | Interruption and return |
| --- | --- | --- |
| Write an issue offline | Open or create a workspace. Write. See the local save. No enrollment, account lookup or network prompt. | Quit and reopen. The same person owns the same text. |
| Keep this workspace on other devices | Open Sync from the workspace, menu or command search. Choose the hosted path when configured. Sign in once if needed. Confirm the workspace, who gets a copy and where to keep the recovery key. See when changes reach the server. | Cancel before sending, stay local. Reopen a pending setup. Signing out pauses access. Signing back in restores the same membership. First sign-in grants no workspace access. Reauthentication resumes previously authorized work. |
| Use an independent service | Choose your own server explicitly. Verify its address before disclosure. Keep operator enrollment separate from ordinary account setup. | Preserve the reviewed destination and pending work through refusal or outage. Never fall back to a different service. |
| Use a second device or invite someone | From Sync choose Add device or Invite. Share one private invitation with the intended person. On another device open Join, inspect destination, choose whether to request access. The owner may be offline. Later the owner reviews who asked and approves that device. The recipient returns to finish without the owner present. Reuse the existing person on a second device. | Close both apps between steps. A declined, replaced, expired or wrongly addressed invitation grants no access. Recover without duplicate people or workspaces. A lost response needs reconciliation before retry. |
| Check progress or recover | Start at local status. See waiting changes and the first action that can resolve them. Look under management for devices, recovery and diagnostics. After losing devices, use the saved key to open a separate copy. | Preserve unsent work and distinguish a verified copy from a current server state. A key cannot grant authority to the old group. Removal stops future delivery. |

### Fresh installation and roles

Walk from a fresh installation into Account and Join. A returning account may see only authorized locations, without issue text. Open a matching local workspace directly. Otherwise identify a second device for the owner or another member by the existing person. Only a deliberately new teammate gets a new identity. An independent server requires no hosted session. If the authority is absent, leave the request pending or recover an isolated copy. Never wait inside a local write. Later removal or key replacement may supersede a Welcome before collection. Explain how to request a fresh invitation, without blocking revocation.

## Challenge the steps

The current [setup](../../apps/mac/Sources/FormolaInterface/SyncSetup.swift) makes people choose a server even when only one works. [Pairing](../../crates/formola-sync/src/bin/formola-sync/pair.rs) holds two processes open for a live handshake and confirmation. Pressing Continue fewer times cannot remove the five-minute meeting. Extending a live connection to days would keep polling and still lose the session on quit. Account-only admission would let a directory impersonate a device. A public reusable link would widen disclosure. Neither preserves the existing guarantees.

Prefer an expiring private invitation and a device-specific request. Keep one bounded pending admission per workspace, no background polling for an absent person. Keep the owner's explicit grant and use the existing signed membership change, local identity and new device keys. A link forwarded to the wrong person is a real threat. Bind hosted requests to an authenticated recipient and keep a trusted independent exchange where a server cannot attest identity. Preserve an explicit high-assurance live comparison for people who need it. An owner who lost every device cannot approve a new member through sign-in alone.

The key file alone cannot recover a workspace. Fetching the encrypted copy requires the original account or operator approval. Explain how old it may be. Losing access to the service requires a separately retained complete archive. Keep exact-archive readback and explicit safe-storage confirmation. A second manual round trip to the same file during ordinary setup adds no protection if the app already wrote and verified it. A silent backup beside the only device would not survive loss. Show the consequence once, keep later maintenance out of the normal path and never suggest an unverified copy is current.

## Comparison evidence

Documentation snapshots read on 23 December 2026, identified by SHA-256 prefix. These describe conventions and costs. They supply neither a security review nor evidence that someone completed Formola's journeys.

* [Syncthing](https://raw.githubusercontent.com/syncthing/docs/main/intro/getting-started.rst) `8eb6eec36785` uses mutual endpoint identification. It avoids a central identity provider but requires coordination.
* [Matrix](https://raw.githubusercontent.com/matrix-org/matrix-spec/main/content/client-server-api/modules/end_to_end_encryption.md) `571473620aea` separates one-time device material, verification and private key recovery. Cross-signing and secret storage bring significant custody obligations.
* [GitHub](https://raw.githubusercontent.com/github/docs/main/content/organizations/managing-membership-in-your-organization/inviting-users-to-join-your-organization.md) `0cf2f6cde4ff` uses an invitation link and checks the verified address for an email invitation. Its directory can establish an account. It cannot establish possession of private workspace keys.

## Refined walkthrough before the first account change

Independent challenge exposed two gaps. A directory cannot be the only source of identity, and switching accounts must immediately retire earlier workspace and session details even if the next read fails. An owner-first link followed by a request, grant and collection also needs a new durable mailbox or another round trip and still needs a trusted exchange. Reverse the first contact.

1. Ask the other person for a request from Join. On the receiving Mac choose Join, create a device request and send it in an existing trusted private conversation. Quit. For another personal device use the same steps and the same account. A person without Formola can install it and do this later.
2. On the owner Mac open Invite or Add Device, select the person and paste the request from that conversation. Check the sender and device before granting. The workspace owner is giving access now. Reply in the same conversation with the private invitation link. Quit. Reopen Sync to copy it again if interrupted.
3. Return to Join on the requesting Mac, paste the link, check the sender, workspace, identity and service, then open the workspace. A different Mac cannot use the forwarded link. Call or compare live when the conversation itself cannot authenticate both people. Neither a label nor encryption of a reply proves authorship.
4. A request lasts seven days. Replacing one invalidates its private keys here. A subsequent membership change can retire the encrypted copy before collection. Remove an uncollected device before inviting again. Do not weaken revocation or silently extend enrollment.

This trades an address exchange for eliminating the scheduled meeting, an extra inbox, background polling and a standing online authority. Keep one waiting request per installation and one current reply per owner workspace. Check resumption from both sides and refusal at each trust decision. Use the existing MLS implementation for delayed addition and [age](https://github.com/FiloSottile/age) for the private reply. No key, bearer or workspace text goes into an account directory. A request reveals a device label to its intended recipient.
