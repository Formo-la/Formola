# Account and workspace journeys

## Required outcomes after dev.91

**Before implementation, 23 December 2026.** The PR 31 tests passed by carrying a request out and a reply back. The controls and clipboard were real. The intended product journey was still missing. Do not count an automated exchange by a harness, an API call in place of the missing control or completion via advanced pairing as evidence for the ordinary experience.

| Intention and starting point | Required actions and visible result | Interruption and limits |
| --- | --- | --- |
| Write offline from a fresh launch | Create a workspace and write an issue without any network or account. Quit and resume as the same person. | Keep local work available if any service fails. |
| Keep existing work on several devices | Open Account, sign in and choose Sync. Preserve the workspace, person and issue. See who receives a copy and keep one independently recoverable key. No server, ticket or terminal. | Cancelling leaves work local. Sign-out pauses transfer. Reauthentication restores the same access. |
| Find my work on another Mac | Start at sign-in. Discover the workspace in Account. Choose it. On the first device authorize another personal device. Use a one-time offer on trusted devices through the system keychain when available. Check the requester, grant explicitly and open from the new Mac. | No copied request, technical comparison or conversation. Without a shared keychain, use the same ordinary invitation by direct system share or camera. Exercise the automatic path separately. A fixture sharing a vault cannot prove actual cloud keychain delivery. |
| Invite a teammate | From Sync, choose Invite, name the person and share one ordinary invitation link. The recipient opens it, reviews destination and requests access. Quit both apps. The owner reviews the requesting device, approves, then quits. The recipient returns to Join and opens the workspace. | No manual return message or code. Verify expiry, refusal, wrong account, replacement, interrupted publication, loss of a response, revocation and retry without duplicate admission. A link is private. Possession alone never publishes membership. |
| Manage or recover | Look at sync status and devices first. Keep verification and diagnostics secondary. From Join, select the key once and sign in if needed. Review what can be recovered before opening a separate workspace. | A key cannot recover unsent edits or confer owner authority. Do not carry the file selection beyond this visible retry. |
| Use an independent host | Choose that service intentionally, verify it and complete operator setup. Thereafter share the same ordinary link and review the device without any hosted login. | Do not redirect a private server to a hosted one. The address must be reachable from the joining device. |

### Review against the original intent

Rechecked the [primary comparisons below](#comparison-evidence). GitHub's link starts with the owner. It relies on directory trust for membership. Matrix separates a key exchange from establishing identity. Syncthing requires mutual device identification. Keep Formola's MLS Owner publication and verified installation. Put encrypted flights into a bounded, expiring service slot. One privately delivered random invitation can authenticate both flights without requiring the service to vouch for keys. An owner can still be deceived by a forwarded invitation. Check who received the link and explicitly review the requesting device. A sender-selected name does not verify identity.

Independent challenge rejected treating a signed-in directory prompt alone as device proof, using a phone meeting for every personal device, or having the test move the encrypted reply. System keychain handoff trades an additional trusted provider for avoiding a second transport step. It may carry only a short-lived, explicitly offered personal invitation. No session, MLS state or recovery key follows it. Preserve a direct alternative for incompatible devices. No idle polling or standing server authority. Gate shipment on independent review.


## One place for sync and the account

### Before implementation, 25 December 2026

The owner used staging.97. Signing in was the last thing on the Account page. Sync stood above it with nothing between the two, and a server of one's own was folded away under This Mac. They asked how one can sync without an account, and why GitHub. The [outcomes above](#required-outcomes-after-dev91) stay as they are. This is about where people start and what they are asked first.

| Intention and starting point | In staging.97 | Proposed |
| --- | --- | --- |
| Sign in, from Settings, Account | Scroll past the profile, sync, people and this Mac. | The first row. Signed out it says what signing in is for. Signed in it says who, with Manage. |
| Keep this workspace on other devices, from Sync | Read a page of facts. Sign in and sync, or open Other options for the choice of a server. | One page asks where the encrypted copy is kept, on Formola's server or your own, with the facts about the chosen one. The button says what comes next. |
| Sync without an account | Find Other options, or Self-hosting under This Mac. | The second answer to the same question. The page remembers the address for the next workspace. |
| Sign in from Settings in order to sync | Back on the same page, with sync still off. | The sync page opens next, with Formola's server chosen. Nothing is sent before the person turns sync on there and saves the key. |
| Sign in from Settings on a second Mac that has a workspace of its own | The same. The account's other workspaces show only under Manage. | The first row says how many aren't on this Mac yet. The sync page stays closed, because it would make one more workspace. |
| Come back after the sign-in ended | A row at the bottom says so. | The first row says so and signs in again. |

**Interruption and return.** Cancelling the sign-in leads back to the page it came from, with the choice as it was. When Formola's server has no room or this build knows none, its answer stays visible, says why and can't be chosen. Your own server is chosen then. Quitting halfway goes on as before.

**Challenged.** Signing in first and asking about sync afterwards would make the account look required. Hiding the choice behind Other options leaves the owner's question unanswered. Showing both answers adds something to read, and no step, because one is chosen already. Turning sync on right after signing in would send a workspace before anyone read what the server sees, against decision 53. A row for your own server in Settings, as the canvas draws it, would be a second place for the same choice. The name of this Mac stays in Settings, and the page says which name others will see.

### What an independent review changed

The first version followed the table. A reviewer walked every state through the code and ran the doubtful ones against the real helper, worker and local service. A second and a third look at the corrections found the last five.

| Finding | Change |
| --- | --- |
| Signing in from Settings led on to the sync page only for a workspace that never synced. After sync was turned off, or with the sample open, the button promised sync and led nowhere. It also asked GitHub before the page with the facts. | Settings only signs in, and the button says so. Sync stands right below. The question stays in one place. |
| On a second Mac, signing in on the way to sync went straight on and made another workspace. | It stops when the account has workspaces that aren't on this Mac, names their number and offers to add one. Turning on sync is still there. |
| The page said that this Mac's name can be changed in Settings. Once sync is on, that no longer reaches the workspace. | The page asks for the name and says that it stays. |
| After a restart the first row no longer mentioned the other workspaces. | The Account page asks when someone opens it. |
| An address that Join remembered was forgotten when an open sync page closed. | Only emptying the field forgets it. |
| Picks made while an earlier one was still being saved could be lost without a word. | Changes to the same issue go in order, and the last pick counts. Naming a label the issue has already no longer takes it off. |
| With all changes in one line, a pick for another issue waited too, and leaving the workspace lost what still waited. | Only changes to the same issue wait for each other. A workspace closes once everything someone chose is saved. |
| A Settings page left open put this Mac's earlier name back when it closed. | Only what someone typed there is saved. |
| Signing in somewhere else switched an open sync page to the other server. | The page keeps the answer it started with. |
| After sync was turned off, that workspace counted as one on another Mac. When the list couldn't be read, it counted as none. | One that ended here is nowhere else. What nobody could read stops the way like another workspace does, and says why. |
| The first row said that signing in sends no issues, also after signing out here with an edit waiting. | It says that workspaces wait until someone signs in again. |

## Verification after dev.91

Use the [matching builds and service fixtures](../../services/README.md). No external accounts, messages, infrastructure or durable remote test data. See [PR 32](https://github.com/Formo-la/Formola/pull/32) for the checks on the integrated revision and links to the main publication.

- `cargo test --locked -p formola-sync --lib` passed 48 tests. `cargo clippy --locked -p formola-sync --all-targets -- -D warnings` passed. Build `formola-self-host` and set `FORMOLA_SELF_HOST` to it. `cargo test --locked -p formola-sync --test worker ordinary_link` passed withdrawal, prior claimant protection, refusal, lost delivery acknowledgement, automatic retry and installation. `node services/relay/journeys.mjs cargo test --locked -p formola-sync --test worker -- --ignored hosted::ordinary_link` passed with two synthetic accounts across sign-in renewal. Each action launches a new worker.
- Run `python3 tests/native.py`. The account group runs separately using `node services/relay/journeys.mjs swift test --package-path apps/mac --filter AccountJourneyTests` with `TEST_HELPER`, `TEST_SYNC_WORKER` and `TEST_SYNC_RELAY` pointing to the matching executables. The tests preserve person, comments, assignments and saved views across sign-in. The personal and collaborator tests reopen separate app models and verify issue content and the correct identity after installation. Check removal, offline edits and recovery against the same helpers.
- The [Mac workflow](../../.github/workflows/interface.yml) drives AppKit windows using named accessibility controls. Check `testCreateAndReturnWithoutAnAccountOrServer`, `testDiscoverPersonalWorkspaceFromFirstRun`, `testHostedInvitationLinkWhileOwnerIsAway`, `testSelfHostedInvitationLinkAfterQuitting` and `testRecoveringWithAnAccount` alongside setup and device removal. The fixture approves synthetic GitHub sign-in, supplies separate protected stores, hosts scenes, handles the one deliberate link transfer and simulates Apple delivery in memory. It must never transfer the response, inject a membership, click Grant without the review or make the recipient join through advanced controls. Verify renewed access to the issue on the other installation. Pictures support this check. They cannot prove real-world user comprehension or VoiceOver behavior.
- The [package check](../../.github/workflows/development.yml) asks macOS to launch an inert URL in the actual bundle. Require the review prompt before consent, no network or acceptance. Use `tools/mac-development.sh VERSION COMMIT` for the ordinary preview. Optional arguments three and four select a reviewed pair of hosted HTTPS origins at build time. Default builds have neither. An ad-hoc development signature lacks a production keychain access group. For a personal device use direct system sharing or camera where keychain handoff is unavailable. The [Apple API](https://github.com/apple-oss-distributions/Security/blob/db15acbe6a7f257a859ad9a3bb86097bfe0679d9/keychain/headers/SecItem.h#L212-L255) allows synchronizable items to propagate, including changes and deletion. Local success cannot establish remote delivery. Only the expiring invitation may use it. Keep workspace and account credentials device-only.

The sealed slot costs two bounded payloads per workspace plus metadata and one short exchange per explicit check. No persistent connection or idle polling. Disclosure includes service-visible routing, timing and claimant account, plus the chosen sharing channel. A forwarded link can be claimed by the wrong person. The owner must recognize the claimant. The service can delay or drop messages. Publication grants access even before collection. Losing the key and all trusted copies can still lose data. Production hosting, authentic GitHub consent, entitled physical-device handoff, independent security assessment and distribution remain distinct gates.

## Historical baseline before dev.91

### Before implementation, 23 December 2026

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

## Replay and recovery

Run only with synthetic identities, disposable installations and loopback services. Build the matching CLI, private worker and self-host executable with the lock. Use the existing [lane definitions](../../tools/lane.py) for tool versions, environment and preparation. In particular build the policy and each staging bundle locally. Do not deploy.

* `cargo test --locked -p formola-sync --test worker private_invitation_survives` exercises separate processes, refusal, cancellation before the cut, owner exit, a wrong device, an interrupted opening, successful retry and rejection after use. Run `node services/relay/journeys.mjs cargo test --locked -p formola-sync --test worker -- --ignored hosted::` for the signed-in counterparts.
* Set `FORMOLA_SELF_HOST` to the built executable. `cargo test --locked -p formola-sync --lib only_the_current_published -- --ignored` checks the withdrawn second grant and confirms that a replacement checkpoint retires the earlier Welcome. `cargo test --locked -p formola-sync --lib request::` checks bounded Keychain payloads, expiration, account mismatch and reopening.
* `python3 tests/native.py` exercises the real process boundary and installed app model. Run the `journeys` lane separately for the isolated account directory. Both `testJoinFromAPrivateReplyAfterQuitting` cases start before the account or service, write a real local issue and verify the identity and issue contents on reopening. One adds a teammate, the other adds a personal device. Live mismatch, removal, recovery, account continuity, drafts, lost replies and offline edits remain covered.
* On macOS exercise `SyncInterfaceTests.testJoinFromADeviceRequestAndPrivateReply` through named accessibility controls, with real helper, worker, server and disposable clipboard content. Check the private conversation independently of the sender's label. Replay `SyncWithAccountTests.testJoinAfterTheOwnerHasLeft` against the isolated hosted build. Both paths restart the requesting installation and quit the owner before collection. Review the actual captured states including constrained windows and failed choices. A Linux model run does not establish these results. Physical-device, keyboard and VoiceOver evaluation with the shipping signature and independent SY-08 review remain separate.

Independent review caught premature request consumption, an owner reply overwritten by an abandoned grant, a stale account projection, an initial load race and unclear instructions after refusal. Put the pending reply on the existing staged cut. Promote only after verified publication. Restrict directory retries to the same workspace and generation. Tie the recipient's claim to the verified reply during installation and clear it after durable handoff. In the first integrated test the second store write still used the old revision, leaving the request reusable. Advancing the observed revision fixed the replay. No timer or security gate was relaxed.

The last walkthrough found a service switch after cancelling replacement, a sign-in that could continue after closing Join, a misleading skipped setup step and old instructions in the downloadable build. Keep a proposed replacement separate from the copied request, cancel the window's pending action on close and count destination, key and first copy as the three stages. In a configured build, request for an independent server, start replacing with a hosted request and cancel. Copy again must use the same independent request without GitHub. Close Join while the keychain is opening. Verify no subsequent sign-in or clipboard change. These checks still need a Mac with controllable prompt timing.
