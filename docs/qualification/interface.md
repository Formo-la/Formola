# Native interface continuation

This is the continuation record for the native macOS interface. The [project tracker](resume.md) links here. Keep it current at verified milestones and before any pause.

## Accounts and devices after dev.85

Follow [the walked journeys and replay](account-journeys.md) and [decisions 68 to 71](../genesis/decisions.md) ahead of the historical handoffs below. A local profile remains independent of sign-in. Use `AccountModel` for the current account. Keep GitHub suggestions optional. Expose Sync through the workspace, menu, command search and Account. Offer hosted setup when the signed build names its service and capacity permits. Keep self-hosting explicit. Confirm storage and recovery before activation. Preserve an independent key file, exact readback, safe-keeping confirmation and the separate-copy recovery warning. Never silently send local data on sign-in.

Start at Account or Join for personal discovery. The app shows a workspace title only when known locally. Otherwise show role, position and device count. Open an existing local workspace. For another one, the owner starts `SyncModel.offer` in Sync. Use `OfferPanel` to share the link once or offer the optional system keychain transfer for that owner's own Mac. Select an existing person for another device. Choose Invite person for a new collaborator. A delivered invitation can still be uncollected. Warn before replacing one.

Route incoming links through Join and the worker's local inspection. Confirm service, authenticate when hosted and accept through `AppModel.apply`. Reopen `pendingInvite` after a quit. `refreshOffer` checks for the claimant and retries delivery. `reviewOffer` obtains the explicit grant and `closeOffer` withdraws an unapproved invitation. Check access and use `AppModel.join` with `route: .invitation` for the final review and installation. Never copy a return message or use a test to ferry one. Preserve the key selection during the immediate recovery attempt. Keep failed and successful attempts separate.

Only for the earlier advanced path use `AppModel.requestDevice` from Join and `SyncModel.add` with a pasted request. A trusted direct exchange is essential. Reuse the person for an additional device. A grant gives access at publication even if nobody has opened the link. Copy the current owner reply from Sync. Return through Join and paste it on the originating Mac. Use `AppModel.read` and `join`, render the worker's `admission` decision and check the sender independently. After a missed reply remove the uncollected device before re-inviting. Keep live comparison for people who need it. The [private worker contract](../../contracts/sync/README.md#private-reply) owns secrets, authorization, deadline, rollback and replay. No client-side decoding, membership decisions, mirror roster or fabricated delivery state.

The native owner retains focus, keyboard behavior, presentation, accessibility and platform-specific disclosure. Review future interactions against these journeys before changing them. Current links require paste in the app. There is no public link resolver, email sender, sign-in-only entry or always-on invitation service. Hosted setup requires the independently configured service and SY-08 approval before production use. A development build is a preview for test workspaces.

## The account and sync after staging.97

25 December 2026, from main `f9f12cd`. The owner's four points about staging.97, [decision 72](../genesis/decisions.md) and the [walkthrough](account-journeys.md#one-place-for-sync-and-the-account) written before the code. CORE-01, UI-04, UX-07, QA-02, HOST-07 and COPY-02. Owned paths are `apps/mac`, the words in `docs/genesis/language.md` and this record.

| Point | Now |
| --- | --- |
| Picking the status an issue already has showed "Formola couldn't accept that value." | `WorkspaceModel.update` leaves out every issue that has the value, for status, priority, person, date, cycle and labels, from menus, keys and drags. Nothing is sent or said. With several selected only the others change, and Undo knows which. A pick waits for earlier changes to the same issue and meets what they left. `stop` lets everything someone chose reach the engine first. The engine still refuses a patch that changes nothing, as [storage](../genesis/storage.md) says. A field with two versions isn't settled, so picking the one that shows still asks for a look. The Assign and Due menus mark what is set |
| Signing in was at the bottom of the Account page | The account comes first. Signed out it says what an account is for. Signed in it says who, and how many of the account's workspaces aren't on this Mac yet. Signing in there turns nothing on |
| Sync and the account read as two unrelated things | `SetUpPage` asks where the encrypted copy is kept, in place of two pages and a folded-away address in Settings. Both answers stay in sight and say what they need. Signing in on the way goes on by itself, unless `AppModel.elsewhere` counts workspaces that aren't on this Mac |
| Sign in with GitLab and Bitbucket, later | [What it would need](../genesis/hosting.md#later-other-providers) |

## Recovery after PR 29

Use the [installed and browser entry points](handoff.md). The model keeps native editing, composition, selection, local in-flight text and timers. The store decides whether a durable save happened. Only a confirmed refusal returns a submitted title to its field. An uncertain operation stays in the journal for Check again. Interrupted batch Undo covers only confirmed changes. Render the existing toast actions, including after reconnect. Changing a sentence cannot change retry behavior.

The worker owns membership, pause, access, queue and receipt facts. `SyncGlance` derives presentation. `SyncRun` owns one interaction. The window's monotonic timer coalesces wakeups under decision 60 and uses the [shared cases](../../contracts/sync/triggers.json). Keep platform scheduling out of authorization. No new visuals or enrollment are implied.

## Review branch changes

20 December 2026. [Decision 42](../genesis/decisions.md) supersedes the fixed-size rule below. Preserve PR 13's buttons for row and empty-space clicks. Review changes only in `review/sustainable-growth`. The compact frames become defaults, with minima in [UX-03](../genesis/design.md). Follow native appearance or the existing always-dark preference. Check both window backgrounds and foregrounds including Quick capture and sheets. Keep Agent in More with availability text and the existing command key. [Import](../../apps/mac/README.md#review-branch) uses the private helper, only from first run with no live workspace. Verify both native file types, a canceled picker, malformed input, a fresh identity and reopening the previous selection.

The Linux run can parse the shell and exercise the model against the real helper. Its numerical sRGB check over the declared floor, panel and raised fills gave minima of 5.57 to 1 dark and 5.54 to 1 light for text roles, 4.29 and 5.16 for the backlog mark. This calculation excludes compositing, system states and actual rendering. Run the [Mac interface workflow](../../.github/workflows/interface.yml) on this revision before merge. It covers the existing 400 ms click test and a new light-mode resize and selection check. Inspect all four scene minima, resized menus, title bars, keyboard focus, larger text, VoiceOver, increased contrast, input composition and dark-to-light transitions on macOS. Prior main results do not qualify these changes.

## Mandate

On 19 December 2026 the owner, who also owns the approved design, assigned the production native macOS interface. The assignment, in summary:

- Implement Formola's native macOS experience in `apps/mac` with the approved design system from the canvas. The canvas governs the visual and interaction experience. Bible 6.1.0 governs engineering, writing, accessibility and interaction quality. The Rust engine governs product behavior.
- Qualify the renderer against the design and platform requirements before committing to the shell. Preserve typography, density, interaction patterns, motion and customization. Feel native.
- Build complete working journeys on real engine-backed workspaces through the native helper and [the single integration contract](handoff.md). Never implement database access, domain rules, permissions, history, filtering semantics, conflict resolution, persistence or synchronization in the interface. No mock data or simulated success. Keep unsupported capabilities disabled and record missing systems support here for the systems owner.
- Keep the interface responsive, keyboard-friendly and accessible. Follow the writing and AI/UX rules. Optional functions stay discoverable without crowding the default view. No god files, arbitrary size limits, speculative layers, unneeded dependencies or reinvented libraries. First-party TypeScript uses Effect.
- Run it, inspect it visually, exercise interactions, verify persistence by reopening, test failure states, keyboard navigation, recovery and design parity. Keep CI fast. Commit and push verified work to the private repository without rewriting history.
- Excluded: deployment, public release, signed distribution, live integrations, real user data and any change to the underlying architecture to compensate for missing systems work. The remaining qualification gates stay open.

## Governance and base

- Bible 6.1.0 at `335584330517f275df1e85d7f8cee3266f02ddcd`, [lock](../../governance/bible.lock). Genesis 3 profile with [decision 36](../genesis/decisions.md).
- Base `6583183fe66a1cadaff2516ae2ecc32b5628ea25`. Applicable IDs: CORE-01 to CORE-05, UI-01 to UI-11, AI-01 to AI-03, AG-01 to AG-05, SE-08 to SE-10, PRIV-01, QA-01 to QA-07, ARC-01, ARC-03, ARC-06, UX-01 to UX-09.
- Contract: [local v2](../../contracts/local/v2) through [FormolaProcess](../../apps/mac/README.md), one serial session per workspace off the main thread.

## Ownership

- Interface owner and integration owner for this assignment: the implementing session. One writer. No other leases.
- Owned paths: `apps/mac/` except `Sources/FormolaProcess` behavior, `tests/native.py` for the new Swift environment, `.github/workflows/` for the Mac evidence job, this file, the tracker entry, decision 36 and the Keys appendix in `docs/genesis/design.md`.
- Not owned: Rust crates, contracts, CLI behavior, web, services. Report gaps below.

## Assignment: app icons, 19 December 2026

- Outcome: a development icon for "Formola Development" in CI builds, and the production dark and light icons as editable sources with a reproducible renderer. Production packaging, signing, notarization, release, GitHub avatar and favicon stay under W11.
- IDs: BR-01 (mark by context), O-01 (icon placements, W11), M-10 (dither only on brand objects, W11), S8-G03 (a light icon implies no light interface), UX-02, UI-02.
- Owned paths: `apps/mac/Icon/` (sources and renders), `tools/icon.py`, `tools/mac-development.sh`, `.github/workflows/development.yml`, this record. Not owned: brand rules in `docs/genesis/brand.md`, the canvas.
- Stop points set by the owner: confirm the ƒ source before drawing, choose the development variant before building, approve renders before merge.
- Base: `main` at `02647ff`, later merged with `02bc69b`. Branch `interface/app-icon`.
- Decided: the ƒ is the approved canvas drawing, the same path as FMark; no new ƒ. The slab moves onto Apple's 824 px grid. Development variant C, a flat amber band along the base, chosen by the owner and moved below the ƒ's tail.
- Format: `.icns` from `iconutil`, `CFBundleIconFile` AppIcon. It needs no Xcode project and works from macOS 14. Run 50556514702 pictured it in Finder and the Dock on macOS 15.8.3 and 26.7.3; macOS 26 accepts it as a conforming icon, adds its glass edge and draws no gray box. Icon Composer's `.icon` is not needed now; forum reports show its fallback for older systems changing between Xcode releases.
- Approved: the owner approved the renders on 20 December 2026 (16 to 1024 px on light and dark, Finder and Dock on macOS 15 and 26). Production light and dark stay artwork only until W11.

## Verified

- Linux x86_64, Swift 6.1.2, helper from `cargo build --locked -p formola-cli` at the branch head. `TEST_HELPER=$PWD/target/debug/formola swift test --package-path apps/mac --filter ModelTests` ran 9 journeys against the real helper with 0 failures: first run, sample and reopen, segments as engine queries, tools with Undo and restart persistence, stale rejection, create, delete and restore, a draft surviving a restart then saving, Escape, a comment and journal reconciliation of a committed and a lost write.
- The first real runs found interface defects, now fixed: overlapping refreshes dropped the newer list; a recovered draft marked unchanged fields as unsaved; a pause commit sent before the engine's two-second rule was declined yet shown as saved. A field is now saved only when the re-read record holds the submitted text.
- `python3 tools/check.py` and `python3 tools/audit.py` pass. Fonts are fetched by `tools/fonts.py` from the SUR-04 pin and verified by size and SHA-256, because the audit admits no binary files.

- macOS 15.8.3 arm64 runner (`macos-15-arm64` image 20261215.0602), Xcode 16.4, Swift 6.1.2, helper from `cargo build --locked -p formola-cli`. [Run 50445500493](https://github.com/Formo-la/Formola/actions/runs/50445500493) on `interface/mac-shell`: 11 model journeys and 6 interface tests passed. The interface tests host the real views over the real helper in windows, save pictures and drive the list by keyboard: Down, Down, Space selects, P opens Priority, 1 sets Urgent through the engine, Escape clears. The issue window saves a title after the two-second pause. The release build is 5,033,832 bytes and contains no development helper path.
- [Run 50446398429](https://github.com/Formo-la/Formola/actions/runs/50446398429): 12 model journeys and 6 interface tests passed on macOS, adding Trash recovery dates, +1 on comments and issue tabs reopening after a restart. Settings renders in the canvas style.
- The repository's Systems workflow passed on the same branch head, including the macOS lane, which runs every Swift test through `tests/native.py`.
- Pictures from each run were reviewed against the canvas. Fixed after review: menus opened over the toolbar, Delete counted comments as issues, the issue title bar was too tall. Native grouped forms drew light in offscreen pictures, so Settings now uses the canvas sections around native controls.

## Independent review of PR 6

A separate reviewer read the committed branch at `d2bc807` against the handoff contract, the adapter, UX and COPY rules and Bible 5.0.0. Each finding was checked against the code and the engine before fixing.

| Finding | Resolution | Evidence |
| --- | --- | --- |
| Blocker: after a stale commit, Keep my text and Use latest both failed and later typing was lost | Draft calls now run in order and take the generation and base from every reply. A stale result re-reads the draft so typing is still checkpointed. Keep my text discards and restarts the draft on the latest revision, as the engine requires | `testStaleDraftKeepMyText`, `testStaleDraftUseLatest` |
| False "changed while you were editing" from an old generation or base | Same serial chain and adoption | Same journeys |
| No recovery after a lost reply or stopped helper | Refusals before sending are failures and leave no journal entry. Lost replies keep the entry, stop the batch and mark the workspace disconnected. The footer offers Reopen | `testStoppedHelperAndReopen` |
| A pending draft could never be resent | Check again reconciles like a reopen. After it confirms no receipt, Send again resubmits the same operation. Since decision 67 the draft settles itself when the issue opens again, and nothing is resubmitted | At first the model code path alone. Now `TypingTests` with a helper that never answers |
| Send again was offered before any check | It is enabled only after Check again finds no receipt, keeps the entry until the outcome is known and reports it | `testJournalChecksTheOriginalOperation` |
| ⌘⌫ and ⌘↵ took text-editing keys | Delete forwards ⌘⌫ to a focused text view. ⌘↵ sends only from the reply field | Interface review |
| The footer always said "Saved on this Mac" | "On this Mac" until a write is confirmed in this session | Interface review |
| `next` ignored in search, Trash, people, comments and history | Pages are followed up to a bound and the views say when results are partial | Model code path |
| Outside changes showed late | `observeRegistry` runs before the first snapshot. Open documents refresh when the change feed has more pages | Model code path |
| Focus lost when a row left the list | Focus moves to the next row, then the previous one, then New issue | Interface review |
| Letters acted without a selection, and with Shift | They now need a selection and ignore Shift | Keyboard journey |
| Closing a tab hid a failed commit | The tab stays open and says why | Model code path |
| Stale panel showed only the title, tab and token accessibility, delete wording | Both versions shown, tabs are buttons, the assignee token reads the full name, Delete states the 30-day window | Interface review |

A probe also found that a deleted comment has no body, which would have emptied the Discussion. Comments now decode without one. `testOwnCommentEditDeleteAndRestore` covers it.

## Merged

PR 6 merged into `main` as `0b754d8` with a merge commit after the Mac interface, Systems and Mac development build workflows passed on its head. The first development artifact from `main` is `Formola-Development-0.1.0-dev.4-macos-arm64` from [run 50456237297](https://github.com/Formo-la/Formola/actions/runs/50456237297), SHA-256 `ea96865857dcd4586a2f13c7f31dc42ad142b60fbde3855537d81165b658ed6d`, which was downloaded and checked against its `SHA256SUMS`.

PR 7 (Quick capture) merged as `6eeed5f` after the same three workflows passed. Its push to `main` published `Formola-Development-0.1.0-dev.6-macos-arm64` from [run 50457355963](https://github.com/Formo-la/Formola/actions/runs/50457355963). Each later change to the Mac app or engine on `main` publishes the next `0.1.0-dev.<run>`.

Before decision 42, windows had fixed sizes under decision 37 (owner request, 19 December). Since the sustainable-growth merge, the approved sizes are defaults with content minimums, and windows resize and zoom. The interface tests host views at the default sizes and check one resize keeps the selection.

PR 9 (fixed window sizes, decision 37) merged as `02bc69b`. PR 10 (app icons) merged as `2a46f3f` after the owner approved the renders; its push to `main` published `Formola-Development-0.1.0-dev.13-macos-arm64` from [run 50557758412](https://github.com/Formo-la/Formola/actions/runs/50557758412), the first build with the development icon. Its checksum and contents were verified after download.

On 20 December the owner, going away, authorized approving everything to get Formola deployed and released. What that changed and what it could not:

- Merged and verified: PR 10. Its own checks and the push to `main` passed every workflow, including the macOS 26 job.
- Refused by the platform: creating a GitHub pre-release for dev.13. This session type may not create, edit or delete releases. That restriction was respected; no workflow was added to create releases instead. Development builds stay downloadable as Actions artifacts.
- Still blocked, and not claimed: a production release needs the W11 team constant, a Developer ID signature and notarization credentials, none of which exist in the repository or CI, plus human evidence (VoiceOver, input methods, accessibility on Apple hardware, the Rune comparison) that an approval cannot substitute. No service was deployed; there are no deployment credentials and the hosted gates (SY-07, M, security review) remain open.

## Owner review of dev.13, 20 December 2026

The owner used `Formola-Development-0.1.0-dev.13` on macOS 26.3.1 with a small workspace and reported ten problems, each with pictures, then asked for all of them to be fixed. Branch `interface/usability-fixes` from `main` at `862ad0b`. IDs: UX-02, UX-03, UI-01 to UI-10 and the motion tokens. Owned paths: `apps/mac/Sources/FormolaInterface`, the model's Discussion and Back state, their tests, decision 38 and its lines in `design.md`.

A status write and refresh takes 1 to 5 ms through the release helper on Linux and 6 ms on the macOS runner, so none of the slowness came from the engine. The change is still shown only after its receipt. Showing it any earlier would have been simulated success, and it wasn't needed.

| Problem | Cause | Fix | Evidence |
| --- | --- | --- | --- |
| 1 · A white outline stayed on the clicked row | The keyboard focus ring followed clicks and nothing cleared it. It was drawn 2 pt outside the row | The ring shows only while the keyboard moves through the list, inside the row, in the system focus color. A click, Escape or a click on empty space puts it away | Run 2 pictures 25 and 26: the ring after Down, gone after Escape |
| 2 · The status square read as a checkbox | The mark had no name on screen and did nothing when clicked | The mark names its status on hover and opens Set status. Rows have a Change status action. The approved squircle vocabulary stays | Run 2 picture 24 |
| 3 · Nothing animated | Transitions had no animation driving them | The motion tokens play: status fill 160 ms, regroup 180 ms, menus 100 ms, toast 120 ms, capture 120 ms, Properties 180 ms. Reduce motion shows each final state at once | Pictures can't show motion. Owed: a look in the next development build |
| 4 · A local change waited on a spinner | Items 6 and 7, plus a spinner shown for any write in flight | A spinner appears only if a save takes longer than 300 ms | Timing above. Owed: a look in the next development build |
| 5 · The toast covered the open menu | Both sat at the bottom with nothing to separate them | One transient layer at a time: the toast steps aside while a menu or the command field is open and returns after | Run 2 picture 23: Status open, toast hidden |
| 6 · A click took about a second to select | A double-tap gesture on each row made every single click wait out the double-click time | One tap handler: a click selects at once and a second click on the same row opens it | [Run 50589121675](https://github.com/Formo-la/Formola/actions/runs/50589121675): a mouse click selects the row in under 400 ms, and a click on empty space clears it (picture 21). A row tap gesture never took the test's click while the mark's button did, so each row became a bare button (PR 13) |
| 7 · Changed rows kept a spinner and the old mark | Rows sat in a ForEach per group with a second explicit identity. A row that changed group was shown from a stale copy | One ForEach for headings and rows, one identity each | Run 2: after each of two status changes the moved row's mark is read from the screen as In progress (picture 22) |
| 8 · Each change pushed the reply down | Every history event had its own line | Adjacent changes by one person share one line, which opens to list them. A history-only view lists every change | `testAdjacentChangesShareOneLine` |
| 9 · No way back from a sub-issue | Only the tab bar and Properties led back | A sub-issue names its parent above the title. The issue window has Back, which returns to the issue shown before | `testSubIssueLeadsBackToParent`, run 2 pictures 27 and 28 |
| 10 · Clicking the status icon did nothing | The mark wasn't a control | Clicking it selects the issue and opens Set status beside the mark, or above it near the bottom | Run 2: a click on the mark opens Status beside it, and 4 then redraws the row In review (picture 24) |

Also found in the pictures: Properties showed today's date for an issue with no due date. It now reads No due date, with Today, Tomorrow and In a week.

Also found while testing: a status change to an issue that wasn't loaded, such as a Done sub-issue, did nothing and said nothing. It now reads the issue first. A document held its workspace `unowned`, so a load still running when a workspace closed could crash the app. The document now holds it strongly and the workspace releases its documents when it stops.

Runs on `interface/usability-fixes`: [run 1](https://github.com/Formo-la/Formola/actions/runs/50583740740) compiled everything on macOS 15 and passed the 20 model journeys. The two new interface tests failed only because SwiftUI's accessibility tree isn't reachable in-process. [Run 2](https://github.com/Formo-la/Formola/actions/runs/50584219023) read rows from pixels instead and passed everything except the row click. [Run 3](https://github.com/Formo-la/Formola/actions/runs/50584479072) was not started by GitHub: "recent account payments have failed or your spending limit needs to be increased". Reruns on the head were refused the same way. On 20 December the owner told me to merge anyway, so PR 12 merged without a passing workflow. The row click (item 6) and the rest of the head are unchecked on macOS until Actions billing works and the workflows run on `main`.

PR 12 merged as `472db8f`. The owner then made the repository public, which lifts the billing block for standard runners. Main's rerun published `Formola-Development-0.1.0-dev.16-macos-arm64` from [run 50588444546](https://github.com/Formo-la/Formola/actions/runs/50588444546), and its checksum was verified after download. The only failure on `main` was the row click test. PR 13 made rows buttons, and all 29 Mac tests passed on its branch.

## Owner review of dev.18, 20 December 2026

The owner tested `0.1.0-dev.18` by hand and reported eight problems. They asked that the design be treated as a starting point wherever a literal rule fails in use. Decision 46 records the design changes (numbered 39 before the sustainable-growth merge). Branch `interface/usability-round-2`.

| Problem | Fix |
| --- | --- |
| 1 · Start work offered a move to In progress on an issue already there | The sheet says, and sends, only what changes. When nothing would change it says so and offers only Close |
| 2 · The GitHub note showed every time | Notes about missing features have Don't show this again, remembered in this Mac's interface defaults. Applies to the branch note and Publish |
| 3 · Medium priority showed nowhere | Rows show every set priority. The Priority tool shows the issue's priority |
| 4 · Assign was in More while Share had a slot | Toolbar: Status, Priority, Assign, Start work, Share, More. Agent moves first into More, with ⌘R, until it can send anything |
| 5 · Only a small grey circle showed your issues | Your avatar is a bright disc everywhere. The Assign tool and the selected line show the assignee, "You" for you |
| 6 · The +1 read as "+11" | A thumbs up with its count beside it, filled when it's yours, naming who reacted on hover. The issue revision each +1 records no longer shows as "changed the issue" |
| 7 · A long Plan pushed the Discussion away | A plan longer than seven shows five items and Show all, with a progress bar |
| 8 · Nested plans were invisible | A plan item with its own plan shows that plan's progress. The original per-item read is now confined to older helpers without row progress |

Also found: a document's first load could land after typing began and replace the typed text, and Escape within a quarter second of typing did nothing. Loads now run in turn with draft writes and keep fields being typed in. Escape before the first checkpoint restores the text directly (`testTypingDuringOpenIsKept`). Model journey `testStartWorkReactionsAndNestedPlans` covers 1, 6 and 8. The Mac test `testToolsLongPlanAndReactions` pictures 3 to 8.

## Owner review of dev.23, 20 December 2026

The owner tested `0.1.0-dev.23` with a fresh data folder and reported five problems. Decision 47. Branch `interface/usability-round-3`.

| Problem | Fix |
| --- | --- |
| 1 · An empty Issue window sat beside the list | The issue window closes itself while no issue is open and closes with its last tab. It is never restored or opened empty |
| 2 · New issue seemed to do nothing | In an empty workspace the title field opens in place of the button, outlined while focused. After the first issue it moves to the top and keeps focus |
| 3 · An unlabeled grey bar under Plan | Removed. "1 of 3 planned done" says it |
| 4 · Sub-issues looked like top-level issues; nesting was invisible | The title bar shows the path (ƒ TEA-1 › TEA-8). The tab shows the parent key, and the line above the title reads "Sub-issue of". A plan item with its own plan has an opener that shows its sub-issues in place as a tree, and names their progress. Every confirmed local write now refreshes open issues. The old pill never appeared because the parent tab wasn't refreshed after a sub-issue was added in another tab |
| 5 · Properties used stock controls | Status, Priority, Assignee and Due are Formola value rows (mark, value, chevron) that open native menus. A date can be picked in a popover. Labels and Parent use the same rows |

Model journey `testPlanTreeFollowsChangesAndPathIsKnown` covers the refresh, the tree data and the path.

## Owner review of dev.25, 21 December 2026

The owner tested `0.1.0-dev.25` in a new workspace and reported four problems. Decision 48. Branch `interface/usability-round-4`.

| Problem | Fix |
| --- | --- |
| 1 · Enter created issues that didn't show, and each Enter made another | The in-place title field sat inside the list, and the list's keys (s, n, d, a, p, space, arrows, Return) ran before the field. A Mac test typing "First issue" got "Firtlue" and Return opened nothing. While the field has focus those keys are now the field's. Enter empties the field at once and restores the text only if the engine refuses, so a second Enter can't make a copy |
| 2 · "Plan" should be "sub-issue" | SUB-ISSUES, "N of M done", Remove as Sub-issue (menu and VoiceOver), change summaries, history wording, Trash, Delete and Copy as Markdown. Engine names stay |
| 3 · Haptics and one sound | Drag a sub-issue to reorder: the others make room, a haptic bump marks each new place, the engine places it on release and the release doesn't open it. One short sound when the engine confirms Done, silent when macOS interface sounds are off or Settings › Sound is off |
| 4 · Switching workspaces was hidden | The workspace name in the list header is a menu with every workspace (open one checked), New Workspace and Open a Copy. ⌘K lists Switch to each other workspace, New workspace and both kinds of copy. The menu bar's Switch Workspace works with one workspace |

Model journeys `testCreateInEmptyWorkspaceShowsAtOnce`, `testOpenCopyFromAnOpenWorkspace` and `testStatusReportsConfirmedChanges`. Mac tests `testEmptyWorkspaceCapturesInPlace` (types with real key codes, checks the exact title, the drawn row and that a second Enter makes nothing) and `testDragReordersSubIssues`.

## Saved views, decision 49, 21 December 2026

Assigned after Genesis merged the views engine in PR 18. Branch `interface/saved-views`. The design is approach A on the canvas Views page: the formula is the view.

**Built on the engine.** `view.list`, `view.put`, `issue.list` and `issue.count` with `query`, negotiated through `supportsViews`; writes also need `canWrite` and `view.put`. All, Mine and Urgent use preset keys. Show Done composes the displayed preset with Done. Older helpers retain flat requests. A saved view runs by `personal/<uuid>` or `shared/<uuid>`; an edited one runs its inline query. Nothing but `limit` and `cursor` goes with a query. Each selection or edit has its own request identity, so stale pages and counts are dropped and cursors start over. Totals are the engine's: from the page, or from `issue.count` and its own continuation while pending; never from rows. Groups follow the engine's order, one header per bucket across pages, none for hidden buckets, none in a flat list. Every write is journaled with its operation and incarnation and confirmed by its receipt.

**In the window.** The segment keeps All, Mine and Urgent; a saved view takes one slot after them, ⌄ lists yours and shared with the engine's counts, New View and Display. The formula line reads the view as tokens; click or Return opens one (values with is or is not, either-or groups), Delete removes it, + adds one by typing a field or value. A change shows a dot with Revert and Save. Save View asks Only me (on this Mac) or Everyone in the workspace, which needs `canShare`. Rename, Duplicate, Share (a copy with a fresh ID) and Delete with Undo. A save over a view changed elsewhere asks Use Theirs or Keep Mine as New; nothing retries on its own. A view deleted elsewhere returns to All with Save My Copy for unsaved changes. Group headers and rows offer Only and Hide. Display sets layout, grouping, up to three order terms, the properties on each issue, density and Done and Canceled. Board lays the view's groups out in columns at 600 pt and wider; dragging a card is the ordinary status or priority write; Done and Canceled fold. ⌘K names every view and every view action. No new letter keys. VoiceOver hears "Views", "Filter, label is Sync", "edited", the count once per change and each confirmation.

**Design and engine differences, reported, not worked around.**

| Design | Engine contract | In this build |
| --- | --- | --- |
| Due as a filter and as an order ("due is late", "by due") | No due filter or due ordering (views.md, group boundaries) | Not offered |
| Group or board by assignee, label or cycle | Status, priority and none only | Not offered |
| Layout, properties and density "remembered for you, on every device"; "make this the default for everyone" | Presentation lives only inside a definition; no per-person preference (VE-06) | Display changes belong to the view and show the dot until saved |
| Unsaved changes kept across restarts | No view drafts in the engine (VE-06) | Kept for the session; the last view shown reopens, stored by identity only |
| Personal views on every device | Personal is this installation only, never replicated | Says "Only you, on this Mac" |
| Reorder views by dragging in the menu | Catalogs are maps without order (VE-08) | Sorted by name, then identity |
| Copy link to a view | No view links (VE-11) | Not offered |
| The engine reports a missing value (VE-10) | Not reported; labels are free text | A person no longer in the workspace is struck through and explained; the query is unchanged |
| Who changed or deleted a shared view (VE-12) | Personal changes have no shared history event; the catalog only says what exists | "X was deleted. You're back on All." without a name |
| Board hand ordering | No rank for issues in a group (VE-17) | Cards follow the view's order |
| Sub-issue progress as a row property | Not in the presentation properties | Not offered |
| Counts per view in the menu (VE-07) | No dedicated method | `issue.count` per view, debounced, bounded by the 64-view catalog limit |

A save reads a fresh catalog first and writes only if the view itself is unchanged since editing began, because the scope revision also moves with unrelated edits. A changed or deleted view is shown for the person to decide.

**Independent review.** A separate reviewer read the change against the handoff and probed the helper. It found ten defects, all fixed with tests: the formula test didn't compile; a status bucket stayed hidden after switching to priority, which the engine refuses; rename and delete could write a stale definition because personal writes leave no change-feed item (the catalog is now read on every catch-up and both carry a base); a restored built-in view didn't set its segment; drafts of views deleted elsewhere were dropped and a failed Keep Mine lost them; Show Done in the menu bar and ⌘K ignored saved views; the CLI's `not status done, canceled` wasn't recognised as hiding closed work; a lost reply's Check again was overwritten; the condition editor could jump to the next condition; and names were limited by characters, not code points. Model journey `testViewEdgesFromReview` covers them.

## Owner review of dev.33, 21 December 2026

The owner tested `0.1.0-dev.33` in a new, empty workspace and reported five problems. Branch `interface/views-round-2`.

| Problem | Fix |
| --- | --- |
| 1 · Filter by was one long unstyled list | Choices sit under a heading per field (Status, Priority, Assignee, Label, Cycle, Parent, then Key and Text for what was typed), each value with the list's own mark, in the app's menu style. Chips use the interface face, not mono |
| 2 · The filter line didn't say what to do | Conditions read as a sentence joined by "and". The built-in filter reads "Status is not Done or Canceled", never "open". A second value of a field joins the first ("Todo or In progress") instead of a second condition that narrows it. Unsaved changes get a labelled row: "Changes to All aren't saved", Revert, Save View…. The condition editor uses Formola rows and marks with "Remove Condition"; no stock controls and no second "Done". "Formula" is gone from the screen |
| 3 · Views were offered in a workspace with no issues | One engine count tells an empty workspace apart. With no issues the window shows only "No issues yet" and New issue, whatever is filtered; the tabs, ⌄, Filter and view commands appear once there is an issue |
| 4 · ⌘K couldn't be closed | Escape closes it wherever focus is in the panel or the list, a click outside closes it, and ⌘K or the search icon toggles it. The field takes focus after the panel appears |
| 5 · N did nothing; ⌘K showed N | N starts a new issue anywhere in the window but a text field or ⌘K, including after clicking a tab or a chip. ⌘K no longer shows single-letter keys, which work only in the list |

Model journey `testFiltersReadPlainlyAndEmptyIsEmpty`. Mac tests `testCommandsCloseAndNWorks` and the empty-workspace part of `testEmptyWorkspaceCapturesInPlace`.

## Owner review of dev.35, 21 December 2026

The owner tested `0.1.0-dev.35` and reported three problems. Decision 50. Branch `interface/views-round-3`.

| Problem | Fix |
| --- | --- |
| 1 · A new view started as All, its status filter worked backwards, and naming came last | New View opens an empty view in its own tab with the name field in place; nothing is filtered, so Done shows too. Save View in the same row writes it as yours or shared. An edited list becomes a new view the same way; the second sheet is gone. Status and priority are ticked as what shows, everywhere: the editor has no "is not", and a status picked from + joins the one status condition |
| 2 · Every issue created in a filtered view disappeared | The create row takes the view's status, priority, assignee, label and cycle, shown as removable chips ("Gets High × Me ×"), and the issue lands in the view. The toast with Open remains for conditions that can't be met by a value (text, keys, "is not") |
| 3 · A saved view left the tabs when you switched away | Pin to Tabs keeps up to four views next to All, Mine and Urgent. Recent leads the ⌄ menu and ⌘K. ⌘1 to ⌘9 select the tabs in order, from the Workspace menu |

Model journey `testNewViewsPicksPrefillAndPins`. Mac test `testCreateInsideAView` and the new-view picture in `testSavedViews`.

## Label colors, 21 December 2026

Resumed after the consolidation (PR 22 and 23) under Bible 5.1.0 and UI-11. Branch `interface/label-colors`. The engine already keeps a palette of label colors in `workspace.settings` and accepts it in `workspace.update` from the owner device; the app never read it, so every label was grey.

- Shared roles gain the `labels` family in `contracts/design/roles.json`: the nine palette tokens, derived from existing roles where they match (red is signal, orange progress, blue review, purple agent). `tools/design.py` reads the engine's palette enum from the v2 schema and rejects a role set that differs, and any label color under 3:1 on floor, panel or raised in either appearance. `tools/check.py` proves both with a renamed token and a faint yellow.
- The model reads the palette and changes one label by sending the whole map, as the engine stores it; neutral removes the entry. Only the owner device may, and the interface says so elsewhere.
- Labels show their color in rows and board cards (when the view shows labels), the filter picker, the Label menu and the issue header. The Properties drawer and Settings › Labels change it.

Model journey `testLabelColorsFollowThePalette` (set, read, clear, restart). Mac test `testLabelColors` with pictures 58 and 59. Physical VoiceOver review of the color menus is still owed.

## Recurring cycles and the Quick capture shortcut, 21 December 2026

Owner direction: extend the authoritative layer where an approved feature needs it. Branch `interface/cycles-and-shortcuts`.

- **Engine.** `workspace.settings` returns `cycleWindows`, additive under the extensible response rule: six `{cycle, start, end}` windows from the cycle holding the day before the trusted time (UTC), computed by the existing `cycle_bounds`. The parameter schema and digests are unchanged, so older helpers simply omit it. The first version pushed the browser Wasm 456 bytes over its PERF-01 limit, so dev.46 left the projection out of the browser. [The browser size record](runs/browser-size.md) restores it on every host. That work also found that dev.46's native store read settings with a clock of zero: windows always counted from cycle 1, so a schedule more than six cycles old never offered its current cycle. Store reads now carry the trusted clock. Domain, store, real browser and Mac model tests cover an old schedule, a time before the anchor, the last supported date, cycles off and the settings reply.
- **Cycles in the window.** Turning cycles on now sends a start (today unless chosen); the engine always required one, and the old toggle sent none. Settings sets the first start and the length (1 to 4 weeks) and shows the current cycle. Cycle appears in More, the context menu and ⌘K only while cycles are on, with now and next marked; the issue header and Properties show "Cycle 14 · Dec 9 – 22" and change it; the list footer shows the current cycle. The engine refuses new dates while any issue is in a cycle, and the app says so.
- **Quick capture shortcut.** Settings records a new shortcut: click, press keys with Command, Option or Control; Escape cancels, Delete or Reset restores Option-Space. It lives in a new closed `shortcuts.json` device record, so a build that doesn't know it still reads General. A change releases the old hot key and registers the new one; a shortcut another app holds is refused by name.

Engine `cargo test -p formola-core` and Clippy. Model journey `testRecurringCycles`; preference test `testShortcutsRecordStandsApart`; Mac tests `testCyclesInTheWindow` and `testQuickCaptureShortcut` with pictures 60 to 63. Physical keyboard and VoiceOver review of the recorder is still owed.

## Owner review of dev.49, 22 December 2026

The owner tested `0.1.0-dev.49` and reported five problems. Decision 51. Branch `interface/view-menu`.

| Problem | Fix |
| --- | --- |
| 1 · "New view, not saved yet" wrapped to two lines | One word for a new view, "Unsaved", and "Unsaved changes" for an edited one. It can't wrap. Where saving isn't possible it says so in one line, with the full reason in its help text. "Only me" now has the arrow of a menu, and the lone + reads "Add filter" until there is a condition beside it |
| 2 · A double-click on a tab did nothing | It edits a saved view's name in its tab, with the field a new view uses and the whole name selected. Return saves, Escape cancels, a click elsewhere keeps what was typed. Rename in the tab's menu, ⌄, ⌘K and the menu bar opens the same field; the rename sheet is gone |
| 3 · Pinned names were cut off | Tabs are as wide as their names. All, Mine, Urgent and the view shown always have a tab; pinned views follow while they fit, and the others wait under More tabs at the top of ⌄ with their ⌘ number. A wider window shows more. Only one name longer than the whole room is shortened |
| 4 · The menu bar was barely used | View: the views with ⌘1 to ⌘9, Saved Views, Filter, Group By, Layout, Show or Hide Done, Display, New, Save, Save as New, Revert, Pin, Rename, Duplicate, Share, Delete and Properties. Issue: Open, Open in New Window, Status, Priority, Assignee, Due, Label, Cycle, Add Sub-issue, Copy Key and Copy Link join the four tools. Workspace gains Changes to Check. A sheet opened from the menu bar appears over the window it is about |
| 5 · ⌘K stayed tall for one result | The panel's height comes from its results, up to 320 points, and eases to the next height in 160 ms, or at once with Reduce Motion. While issues are being looked up it can grow but not shrink, so it settles once and "No matching issues" never flashes. The arrow keys now keep the chosen row in sight |

Found while checking: tabs kept their wide size when the window narrowed and pushed the list off its edge, the first animation of ⌘K changed the height in one step, and the current cycle's dates were cut off in its menu. All three are fixed, and the first two fail a test if they return.

The tab arithmetic is `TabLayout`, a presentation helper with its own model test, `testTabsKeepWholeNames`. Mac tests `testTabNamesAreWholeAndEditedInPlace` (real clicks and keys), `testUnsavedRowIsOneLine`, `testViewMenuHasEveryViewControl` (reads and presses the hosted menu) and `testCommandsFitTheirResults` (records the heights the panel passes through), pictures 64 to 74. The development build lists its real menu bar beside the icon evidence. ⌘1 to ⌘9 on hardware and a VoiceOver pass over naming a tab are still owed.

## Owner review of dev.57, 22 December 2026

The owner tested `0.1.0-dev.57` and reported two problems. Decision 52. Branch `interface/starter-tabs-and-motion`.

| Problem | Fix |
| --- | --- |
| 1 · Mine and Urgent couldn't be taken out of the tabs | Unpin from Tabs in the tab's own menu, ⌄, the View menu and ⌘K takes either one out, and Pin to Tabs puts it back in its own place after All. The view itself stays in ⌄, the View menu and ⌘K under Starter Views. Reset Tabs, last in ⌄ and the View menu and in ⌘K, puts both back and leaves your pins where they are. All stays, with Unpin dimmed and the reason in its help text. No tab that shows ever offers Pin |
| 2 · Motion felt abrupt | Movement and size use one spring without a bounce, 300 to 360 ms, and changes in place fade for 150 to 200 ms. The tab highlight slides to the next tab, tabs close or open the gap, filter chips and the unsaved row slide in and the list follows, ⌘K fades in, board columns unfold, and both windows' toasts glide. Reduce Motion is unchanged: final states at once |

Tabs share the line as Safari's do: equal when the names fit, otherwise each as wide as its name and an equal part of the rest. Model tests `testStarterTabsComeOutAndBack`, `testEarlierTabsStillOpen` (tabs saved by earlier builds) and `testTabsKeepWholeNames`. Mac tests `testViewMenuHasEveryViewControl` and `testTabHighlightGlides`, which reads where the highlight is drawn as it moves. How it feels still needs a person at a real display.

## Accounts, people and sync, 22 December 2026

The owner assigned the complete account, identity, synchronization and collaboration experience, across the engine, the services and the app. The Account panel was a placeholder. Decisions 53 to 67. Branch `interface/accounts-and-sync`, [PR 29](https://github.com/Formo-la/Formola/pull/29).

| Where | What it does |
| --- | --- |
| Settings, Account | Your name and color in this workspace, this Mac's name, sync, people, an own server, the Formola account with its sessions, sign-out and closing it. Joining and recovering a workspace start here too |
| Sync window | Turns sync on in five steps: what the server sees, where the data is kept, the recovery key, the first copy, the next device. Then devices and people, invitations, the recovery key, pause, disconnect, turn off, and a page for leaving with a copy of your own |
| Settings, Privacy | Who has the recovery key and which copy it opens, the devices that read the workspace, published copies, and that Formola doesn't encrypt what stays on this Mac |
| Join window, also from first run | Takes an invitation as text, as 52 typed characters or from the Mac's camera. Both screens show six words and what they stand for before anything is shared. Opens a recovery key too |
| List window | The footer says how sync stands and opens a small panel with the last check, the changes waiting and the one thing to do next |
| Issue window | A card for each disagreement shows every version, who wrote it and what each choice keeps. Typing goes on while others change the rest of the issue |
| Trash | Your own text of an issue that another device deleted for good waits on top. Make a new issue of it, add your comments again or throw it away |

A person, an account, a device and a membership stay four things. Naming yourself needs no account. Signing in uploads nothing. Turning on sync names its server and readers first. Every refusal has its own words, and a run that stops says where things stand and how to go on.

**Preview.** Only development builds offer sync, for test workspaces and with an own server. `Launch.sync` holds that line until the review in [SY-08](../genesis/replication.md). Formola's own service has no address in any build, so the panel says it isn't running yet. The hosted windows are finished and tested against the real Workers on one machine.

**Journeys.** Each layer runs the next one for real. Nothing is simulated but GitHub.

| Tests | What they go through |
| --- | --- |
| [The worker](../../crates/formola-sync/tests/worker), 43 with an own server and 9 with Formola's services | A process per action, as the app starts it: setting up, two devices, two people, removal, every interruption, a server restored from a backup, one account on two devices, sign-out, a full account, recovery, closing. A server in between cuts, delays or changes single answers |
| [The Swift process layer](../../apps/mac/Tests/SessionTests/SyncTests.swift), 8, and [the preview's keychain](../../apps/mac/Tests/SessionTests/DevelopmentCustodyTests.swift), 3 on macOS | Protected slots, saved keys, separated and joined copies, helpers whose digest differs |
| [The Mac model](../../apps/mac/Tests/ModelTests), 47 with an own server and 10 with an account | Offline start, connecting an account without a second person, two Macs, a disagreement of every kind, someone joining and being removed, recovery, sign-out and closing without losing work. [Twenty-seven of them](../../apps/mac/Tests/ModelTests/SyncTroubleTests.swift) cut a connection, a keychain, a person or Formola itself off in the middle and check that what the app says afterwards is true. [Ten more](../../apps/mac/Tests/ModelTests/SyncChangeTests.swift) do that to a removal, an addition and a new key |
| [Typed text](../../apps/mac/Tests/ModelTests/TypingTests.swift), 43 in the model, 21 about [what is sent and saved](../../apps/mac/Tests/ModelTests/SendingTests.swift), 12 with [two copies of Formola](../../apps/mac/Tests/ModelTests/TypingCopiesTests.swift) and [8 in windows](../../apps/mac/Tests/InterfaceTests/TypingWindowTests.swift) | A helper that stops, refuses or never answers, a second window, a second copy, an input method, an issue that is deleted for good while someone writes in it |
| [The windows](../../apps/mac/Tests/InterfaceTests), 8 with an own server and 2 with an account, on macOS | The same through real windows. The tests find controls the way VoiceOver does, by name, and fail on a control without one. Pictures of each page are kept |

**Independent review.** Four reviewers read `c6f930e` on their own, one each for the engine with sync, the services, the Mac's process and model layers, and the windows. The first two also ran their own probes against the real programs. All 64 findings are resolved. These changed the most.

| Finding | Resolution | Evidence |
| --- | --- | --- |
| A change cut short was called "nothing happened" and went ahead later | The app reads the state after every run and names what is pending, who may still read and what finishes it. Only Stop takes a change back | [Interrupted runs](../../apps/mac/Tests/ModelTests/SyncTroubleTests.swift), `testARemovalThatGotCutOff` |
| An edit that waited across a new encrypted copy stopped that device's sync for good | An observed value nobody has any more counts as replaced. Text of something deleted for good stays with its writer | [Cuts](../../crates/formola-core/tests/cuts.rs), [two devices](../../crates/formola-sync/src/e2e/cuts.rs), `testTextThatLostItsIssue` |
| One wrong clock could empty Trash for everyone, and small deletions caused a copy a day | Two clocks have to agree, and an unasked copy comes once a month at most | [Trash](../../crates/formola-sync/src/e2e/trash.rs) |
| Whoever runs the server could learn an invited person's name before words were compared | The first message proves that its sender has the whole code | [Pairing](../../crates/formola-sync/src/pairing.rs) |
| Adding a device the day of a large first upload could end sync for good | The server is asked for the pause before anything is stored. A paired device can be admitted ten minutes longer, and a refused addition is withdrawn | [Accounts](../../services/accounts), [hosted journeys](../../crates/formola-sync/tests/worker/hosted.rs) |
| Closing an account lifted a block, a report and the day's allowance | The closed record stays while they need it, and signing in opens the same account again | [Closure](../../services/accounts/src/closure.ts) |
| A server that restarted, a locked keychain or a sign-in page of a network switched automatic sync off | Each has its own words and its own next try | [Words](../../apps/mac/Tests/ModelTests/SyncWordsTests.swift) |
| Two workspace switches in a row left one running without a window | Opening and closing happen one after another | [Model journeys](../../apps/mac/Tests/ModelTests/JourneyTests.swift) |
| Any change to an issue interrupted typing in it, and 64 edited issues blocked the 65th | Decision 65. Typed text is stored whatever happens to the issue | [Engine](../../crates/formola-core/tests/drafts.rs) and [store](../../crates/formola-store/tests/drafts.rs) cases, browser reloads |
| Pages promised more than was true about history, the recovery key and who can still read | Rewritten and tested word for word where a journey reaches them | Window journeys |
| Return agreed to things that need a look, Escape did two things, and VoiceOver never heard why something failed | Those two agreements take a click, Escape does one thing, and every outcome is announced with its reason | Window journeys, which also listen to what is announced |

**Second review.** Two more reviewers read everything up to `6005da4`, one the engine, sync and services, one the Mac app, and ran their own probes against the real programs. They found nothing in pairing, sessions, closing an account or the handling of secrets. Their 16 findings, one of them severe, are fixed. Each fix has a test, and each of those tests on Linux fails when the mistake is put back.

| Finding | Resolution | Evidence |
| --- | --- | --- |
| Severe. After someone else changed the same text, or moved the issue to Trash, what you went on typing was on screen but not stored, and quitting lost it | Typed text is stored at once whatever happened, and remembers what its writer saw. Decision 65 | [Engine](../../crates/formola-core/tests/drafts.rs), [Mac journeys](../../apps/mac/Tests/ModelTests/JourneyTests.swift), browser reloads |
| An owner couldn't turn sync off once the server had lost the workspace or gone back to a backup | Only no answer at all stops it now. Decision 62 | `a_server_without_its_data_keeps_nobody_on_it` |
| The server's clock dated what the owner signs, and a restore that lost a sub-issue dropped its text | The owner's own clock signs, and the text is kept. Decision 61 | `the_server_never_dates_what_the_owner_signs`, `a_restore_that_loses_a_part_keeps_its_text` |
| The app said that a saved key isn't in use, or that sync is still on, when it couldn't know | It says that it can't tell yet and what to keep until it can | `testAKeyFileThatIsThereIsNeverForgotten`, `testTurningSyncOffIsCertainOnlyWithAnAnswer` |
| Sync stayed paused after a quick reopen, and an edit stopped being sent when another sync action began | Both go on by themselves | `testSyncGoesOnOnceAnEarlierRunIsOver`, `testAnEditGoesOnAfterSomethingElseWasAskedFor` |

One reviewer broke 133 runs of setting up, removing and changing the key on purpose: 105 lost or refused requests, 24 crashes just before a protected write, 4 with the person or the app gone. Nothing was left wrong. The same was then done to adding a device: 60 lost or refused requests, 28 runs with the person or the app gone on either side, and a crash before each protected write. Again nothing was left wrong, but it showed a weakness. One lost answer after both people had met ended the whole addition, and could waste a key file just saved. A request without an answer is now sent again, and what was asked for stays (`one_lost_answer_keeps_no_new_device_out`, `nobody_saves_a_second_key_because_a_server_is_silent`).

**Third review.** Two reviewers read everything up to `8f0aaee`, one following each typed letter, one following sync, and wrote a test for nearly every finding, most of them also run against the commit before. Neither found synced text lost, a sent edit overwritten or anything readable on a server. Their 22 findings are fixed, ten about typed text and twelve about sync.

| Finding | Resolution | Evidence |
| --- | --- | --- |
| Closing a tab, quitting, Reopen, or an issue deleted for good elsewhere lost a half-written reply, a comment being changed and letters the engine didn't have yet | Decision 67. Every text someone types waits in the engine's draft with what its writer saw. Quitting asks only when Formola can't keep one | [Typing](../../apps/mac/Tests/ModelTests/TypingTests.swift), [engine](../../crates/formola-core/tests/drafts.rs), [leaving a group](../../crates/formola-store/tests/separate.rs) |
| A draft an earlier build had left in a disputed field could never be read again after one write | Both forms are read. A file written by the build before opens | `a_draft_of_an_earlier_build_stays_readable_whatever_is_written_to_it` |
| With one issue in two windows or two copies of Formola, later text replaced earlier text unasked | A tab and a window share one document. Another copy's text is shown before it is replaced | `testAWindowOfItsOwnSharesEveryLetterWithTheTab`, `testNeitherReplacesTheOthersText` |
| A save that certainly hadn't happened stayed open, and Escape couldn't end it | Its text waits again at once. One whose answer got lost is settled from its receipt | `testEscapeAfterASaveThatDidNotHappen`, `a_lost_save_is_settled_for_good` |
| A changed comment replaced a newer version its writer hadn't seen, and half-composed letters were saved | They choose between both versions, and composed letters count only once they are done | `testACommentThatChangedMeanwhileIsNeverReplacedUnseen`, `testNothingHalfComposedIsSaved` |
| A failed or stopped "Turn off sync" took back a pending removal without a word, so that person could read on | The change stays until the server has confirmed the end | `a_failed_or_stopped_end_changes_nothing` |
| Stop wasn't heeded while the server was silent, and the change went ahead later | It is remembered and comes first once the server answers | `testAStopWhileTheServerIsSilentIsHeededLater` |
| A request behind another waiting change was dropped, and its last page talked about the other one | The page says what hasn't begun and what has to finish first | `testASecondChangeNamesTheOneInFront` |
| A new key in use was called unused, any key was said to fit while a change waited, and a key that opens nothing was called the saved one | What this Mac and the server hold decides, never the failure alone | `testAKeyThatIsInUseIsNeverCalledUnused`, `only_the_key_in_use_fits` |
| Writing while a new copy arrived stopped sync with a false alarm | It simply runs again | `writing_while_a_new_copy_arrives_is_no_fault` |
| A backup from the middle of a change wasn't recognised, a removal waited for ever on a restored server, and an owner was told to leave their own group | Every device recognises it, the removal goes on, and the owner is shown how to turn sync off and on again | [Restored servers](../../crates/formola-sync/tests/worker/restored.rs), `testAServerThatForgotSomethingHoldsNobodyBack` |
| A server that asked for one second each time was asked every second without end | One more try by itself, then the next edit or look | `testAServerThatAsksForABreakGetsOne` |

**Every rule broken once.** A test that has never failed proves little. So each rule the third review added was broken on purpose, one at a time: 89 in typed text on the Mac, 57 in the engine's drafts, 38 in the worker and its library, 58 in what the app says and 37 in how it runs sync. Of these 279 mistakes 102 went unnoticed at first, some only because the wrong test was asked. Now a test fails for each. A few rules turned out to be needed by nobody and are gone, and one mistake changed nothing anyone could tell apart.

Writing those tests found faults the reviewers hadn't:

- A helper that had stopped was explained as a wrong version of Formola.
- Text that another running copy was storing at that very moment was refused at once. It now waits a quarter of a second for its turn.
- After a lost answer the window could stay at "Could not confirm the save." when the next helper was busy at its first look.
- Letters typed right after pressing Send went into the comment that was being sent whenever the engine was busy for a moment. What is sent, or saved in a comment, is now what stood there at that press. The fourth review found three cases this had missed.
- A reply sent just after another running copy went on with it stayed in its field, ready to be sent twice.
- A removal asked for again after a Stop was called pending while the server was silent.
- Edits held back by a new key whose file got lost stayed on this Mac after the key was replaced, until the next edit or look.

The first runs on real Macs found more. The Pause switch had no name for VoiceOver, and a press on a tab's close button was reported as failed although the tab closed. A confirmation opened below the edge of the window. AppKit tells nobody about letters an input method is still putting together, so they were lost when another tab came in front.

**Fourth review.** Two reviewers read everything up to `42e9e50` with fresh eyes, one following each typed letter, one following sync. Each finding came with a probe that showed it. They found no way to read a workspace without being in it, no overwritten edit and no lost letter that had reached the engine. They did find 14 problems about sync and 14 about typed text, and seven small ones. All are fixed.

| Finding | Resolution | Evidence |
| --- | --- | --- |
| Removing someone took one step for each of their devices. A silent server could leave the second one in, and the new key was never made | Decision 62. Everyone named leaves in one change, and the new key goes with it | `testEveryDeviceOfSomeoneLeavesAtOnce`, `a_person_leaves_with_every_device_at_once` |
| A new device that missed its first copy waited for ever | It hears that it needs another invitation. The owner's next change in the same run waits a moment for it | `testAMacThatMissedItsCopyIsInvitedAgain`, `a_new_device_gets_its_copy_or_hears_that_it_is_gone` |
| After a change the server had taken, or while a new key waited for its file, a server back from a backup was asked again without end | Every look compares what the server holds, before any file is asked for. The page and the line name the way out | `testNothingGoesOnWithAServerThatLostSomething`, [restored servers](../../crates/formola-sync/tests/worker/restored.rs) |
| An owner who had disconnected could neither go on nor turn sync off, and one whose server is gone for good had no way out | The first can turn it off. The second leaves with a copy, offered where turning off failed | `testADisconnectedOwnerCanTurnSyncOff`, `testAnOwnerLeavesAServerThatIsGoneForGood` |
| An addition that had to be dropped vanished without a word, and a second try at a stopped removal said "Nothing changed" although the device was out | Whatever finds it out says so, also when the window is closed. The page names who is out and what became of the key | `testAnAdditionNeverVanishesWithoutAWord`, `testRemovingAgainWithoutTheNewKey` |
| Of up to three files of a key, nobody said which one counts. "Finish" never said why it failed, not even for the wrong file | Each page names the file that counts, the useless one and the reason | `testReplacingTheKeyAgainNamesTheUselessFile`, [words](../../apps/mac/Tests/ModelTests/SyncWordsTests.swift) |
| After a lost answer or with a second copy open, Send posted the same text again, and letters typed after the press went along | What Send was pressed for is kept until it is there. The rest gets an identity every window arrives at | [Sending](../../apps/mac/Tests/ModelTests/SendingTests.swift), `testOnlyTheRestOfAReplyIsPosted` |
| "This comment changed while you were editing" came up after someone's own Save, for a moment or after every restart, and Save followed by Cancel saved | A comment under change remembers what its writer saw and asked to save, also in the engine. Cancel takes back a save that waits | `testNobodyIsAskedAboutTheirOwnTextAfterALostAnswer`, `testWritingOverTwoVersions`, `testCancelTakesASaveBack` |
| With an input method, a sent text stayed in its field and went out again, and "Use latest" was undone | The field ends the composition when its text changes by itself, and before every Send, Save and choice | `testAnInputMethodEndsWithTheText` |
| After some days of use the helper's session was used up, and Formola named a Reopen it didn't show | Another session goes on in time, unnoticed. Any request that finds the helper gone offers Reopen | `testAnotherSessionGoesOnUnnoticed`, `testReadingFindsAStoppedHelperToo` |
| "Make a new issue" in Trash made another one on every try. Return twice made two sub-issues | Each part has an identity that follows from the lost one, and another try goes on where the last one stopped. A field empties at once | `testKeptTextIsWrittenDownOnce`, `testSubIssuesOneAfterAnother` |
| A tab that couldn't be read at launch was gone with the reply in it, and an unread discussion looked empty | The tab stays with "Try again". What showed before stays, and the window says so | `testTabsThatCannotBeReadComeBack`, `testAFailedLookHidesNothing` |
| A tab or a line break kept a title from being saved, and its length got the blame | Titles take one line, Tab leaves them, and a refusal names its reason | `testATitleIsOneLine`, `testCharactersNobodySeesAreNamed` |

**After the fourth review.** One reviewer left a hurried person behind: a program that types, sends, saves, closes, reopens and quits at random, with a helper that fails now and then, and sometimes with a second copy of Formola or someone else on the same issue. It asks after every step whether a word got lost or doubled, and whether anyone is asked about a text of their own. The rules of this round were also broken on purpose, 202 times: 92 in typed text, 79 in what the app says and does about sync, 31 in the worker, its library and the engine's notes. 33 of these mistakes went unnoticed at first. Now a test fails for each, and five rules that nothing needed are gone.

Both found more than the reviewers had. The first 510 walks turned up two rare faults, and later rounds two more. The first run on a real Mac showed the last one:

- A look at an issue and a reply on its way to the engine could cross. The older answer counted, and a word that had been sent stayed in the reply. Only the engine's last word counts now.
- Someone saved a comment and began again before the window had read it, or took the save back too late. They were asked to choose from their own two texts.
- A look at the engine crossed with the first letters of a reply. The window took its own letters for someone else's, and they stayed behind when the reply was sent.
- Formola stopped right after a part of a reply had got there. The rest came back twice, and so did the text of a deleted comment.
- A reply that was too long got shorter, and the title was saved at that very moment. That failed, and the title's length got the blame.
- Coming back to a half-written sub-issue title selected all of it, so the next letter replaced it.

Each has a test of its own now. On a Mac a file watch tells every open copy of a change at once. The tests on Linux have one now too, so that a race shows up before a Mac has to find it.

**Kept for a person at a real Mac.** Comparing six words on two screens, reading an invitation with a camera, the keychain question a new preview build asks, VoiceOver and keyboard use of these windows, and how the new motion feels.

## Development builds

Assigned 19 December 2026: automated development builds from `main`, downloadable without compiling, kept separate from production distribution.

- `tools/mac-development.sh` builds **Formola Development.app** with `-DFORMOLA_DEVELOPMENT` and the release helper, records the helper's SHA-256 in Info.plist, ad-hoc signs it and zips it. `.github/workflows/development.yml` runs it on pull requests as a check and on `main` to publish a 90-day artifact named `Formola-Development-<version>-macos-arm64`, version `0.1.0-dev.<run>`.
- The development channel keeps data in `Application Support/Formola Development`, shows "Development build" in the list and its version and commit in Settings, and refuses a helper whose digest differs. CI opens the sample through the packaged helper and checks that a swapped helper is refused.
- Since 22 December 2026 the download also holds `formola-self-host`, so sync can be tried without a toolchain. `FORMOLA_DEVELOPMENT_HOME` gives a second copy of the app a folder of its own, and it then stands for another Mac. DEVELOPMENT.txt has the three steps. CI starts that server, makes a code with it and opens such a copy.
- It is not a release: no tag, no GitHub release, no signing identity, no notarization, no Sparkle or update channel. The production channel is unchanged and still needs the W11 team constant, signed helper, custody review, accessibility evidence and release qualification. Production builds cannot compile the development or debug helper paths.

## Gate R for the Mac

Provisional selection, recorded under [the comparison](../genesis/research/comparison.md). R stays open for distribution.

| Item | Record |
| --- | --- |
| Choice and range | SwiftUI scenes and views with AppKit text views, menus, sheets and windows. macOS 14 and later. |
| Builds and rights | Apple SDK only. No third-party Swift packages. Inter, Geist Mono and Instrument Serif under OFL 1.1, fetched by `tools/fonts.py` from the SUR-04 pin and verified by SHA-256, notices beside them. |
| UX-08 mappings | Title and description use `NSTextView`: spelling, text services, undo and marked text, with composition reported to the draft. Menu bar commands carry the decision 36 keys. Rows have native context menus. Real choices use native sheets. Printable keys act only in the focused list. A 2 pt focus ring in the system focus color shows during keyboard movement, separate from the selected fill. Rows, tools and menus have spoken names and toasts are announced. |
| UX-09 | Density, Reduce motion and Typeface persist on this Mac through `DevicePreferences` and reset together. A system motion reduction wins. Colors follow macOS (light and dark pairs) or stay dark by choice under decision 42. |
| Contract trace | One `Session` per workspace on a serial queue. Each action is a negotiated v2 method or a trusted device call. No domain rule, query semantics or persistence in Swift. |
| Measured, runner, in process | Cold open with sample 49 ms, first layout 25 ms, warm reopen 17 ms, priority write and refresh 6 ms. Shared runner, debug helper, not display latency. |
| Owed before R can close | Rune RN1 matched pair on a Mac. VoiceOver and Full Keyboard Access with a person. Japanese and Arabic input on hardware. Input to paint latency, idle redraws and wakeups under PERF-03. Signed bundle cold launch. Independent human observation of the Core journey. |

## Decisions

- Gate R for Mac: SwiftUI and AppKit, the provisional baseline. No task failure of the baseline was found, so Rune was not trialled. The owner authorized shell work with the remaining R evidence owed.
- The canvas keys and the More slot replace the old appendix (decision 36).
- The engine's synthetic sample still uses the earlier Core titles. The canvas shows a neutral shop project. The interface shows whatever the engine returns.

## Profile path consistency

The helper, native configuration and local recovery bindings use one POSIX spelling for existing data paths. Earlier builds could reject physical `/private/var` preference directories on macOS. Keep the exact legacy Foundation spelling for preferences when it denotes the same physical directory. Arbitrary aliases and links remain invalid. Temporary-directory model and window journeys exercise the same setup as the app. The [preference tests](../../apps/mac/Tests/SessionTests/PreferenceTests.swift) check record identity and rejection of final and intermediate links. Signing and executable verification remain separate.

## Interrupted or uncertain

None.

## Missing systems support

Each item below stays visible and unavailable in the interface, with its reason. Owner: systems.

| Interface need | Observed gap | Interface state |
| --- | --- | --- |
| Start work creates a branch, Connect GitHub | `github.*` methods are reserved, not advertised by the local helper | Start work sets In progress and assigns you; branch creation is explained as unavailable |
| Agent | `session.*` methods are reserved, not advertised | Agent opens a sheet that says it isn't available. Nothing is sent |
| Publish a read-only copy | No publication path for the native host | Shown in Share and in Settings, Privacy as unavailable |
| Sync in a release build | SY-08's independent review and a signed build's protected keychain are outstanding | Settings and first run leave it out or say so. Development builds offer it as a preview |
| An account outside the [restricted trial](../../services/STAGING.md) | Formola's service admits listed testers and four workspaces, and only the staging build has its address | Account says that this build isn't connected to it and that nothing here needs an account |
| Sign in with GitLab or Bitbucket | The account service knows GitHub alone. A [todo for later](../genesis/hosting.md#later-other-providers) | GitHub is the only sign-in, and nothing hints at another |
| Photos as avatars | No replicated kind of asset for them | Initials on one of eight colors, as the canvas draws them |
| Times in the Discussion | Comments and history events carry no time | The Discussion shows order, author and change, not when |
| Duplicate | No operation defines what a copy carries | Disabled in More |
| Neutral sample project | The synthetic sample still uses the earlier Core titles | The interface shows what the engine returns |
| Signed helper | Release builds need the distribution team constant (W11) | A release build says it can't verify its helper and opens no data. Debug builds accept `FORMOLA_DEVELOPMENT_HELPER` only |

## Remaining

- Interface: everything the canvas shows for the Mac that has an engine behind it is in place. What remains sits in the table above.
- Added after the merge of PR 6: Quick capture. It is off by default, stored in the device's General record, registers Option-Space as a system hot key only while on, never monitors keystrokes, and opens a floating panel that takes typing without activating Formola, so focus returns to the previous app. Turning it off or quitting releases the shortcut.
- Added 19 December: plan editing (add a sub-issue, move up and down, remove from the plan) through `issue.create` and `plan.move`, editing, deleting and restoring your own comments, the Properties inspector, Open in New Window. The engine refuses edits to someone else's comment, and the interface offers them only on your own.
- Evidence: gate R record with macOS runner measurements, VoiceOver and keyboard review on Apple hardware, Japanese input composition, and human observation. A runner cannot replace these.
- Next safe action: start from `main`, branch as `interface/<topic>`, and check the `Mac interface`, `Systems` and `Mac development build` workflows plus the uploaded pictures before merging. What remains needs an outside review, a deployed service, the systems owner or a person on Apple hardware.
