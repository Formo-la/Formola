# Say where work stands

These strings specify what the person should see. They describe design states and synthetic examples. [Claim gates](claims.md) apply to demonstrations, the site and public copy. Follow [writing](../../governance/snapshot/chapters/language.md), [interaction](../../governance/snapshot/chapters/interaction.md) and [privacy](../../governance/snapshot/chapters/privacy.md). M denotes planned checks and H denotes human review.

## COPY-01 (D) · Name one thing once

Use issue language across the Mac, web, terminal, docs and commands. Preserve the author's text. Keep wire spellings in the [local contract](contract.md).

| Object | Words and actions |
| --- | --- |
| Workspace | Core. New workspace, Join a workspace, Invite person. A deliberately created example has a separate Sample label. |
| Issue | New issue, Title, Description, Labels, Set status, Delete, Trash, Restore. Show the key with its workspace when ambiguous. A key identifies an issue within that workspace. |
| Status | Backlog (`backlog`), Todo (`todo`, default), In progress (`progress`), In review (`review`), Done (`done`), Canceled (`canceled`). Open counts the first four. All, Mine and Urgent operate on the current view. Show done adds Done. Canceled has its own filter. |
| Priority | Urgent, High, Medium, Low, No priority. Only High and Urgent appear on compact rows. |
| People | Assignee, Unassigned, Assign to me. Mine uses the person linked to this device. A display name or initials cannot verify who holds a device. Owner and Member describe devices. |
| Time | Due opens the date picker. Show Tomorrow or 2 days late. Offer the full calendar date. Move to cycle. Show Cycle 1 with dates only after enabling Cycles. |
| Document | Plan contains ordered sub-issues. "1 of 3 planned done" counts completed lines. Discussion contains comments, replies, reactions and recorded changes. A mention alone promises no notification. |
| Selection | Status, Priority, Start work, Agent, Share. Use Set status as the command. Keep GitHub, Agents, Plugins and Public API under Powers. The Public API starts locally. Name an active Online session explicitly. |
| Transfer | Copy link for a workspace member. Publish a read-only copy for anyone with its link. Use "encrypted" for a verified sync path. Do not attach it to a local issue, clipboard or export. |

M compare the six values, filters, menu and operation labels across clients. H follow [Core](design.md) from capture to a merged pull request. Check that one can distinguish a status change from an assertion that work passed review.

## COPY-02 (B) · Match words to evidence

Keep the save location visible, including in a local workspace. Opening it leads to setup or sync details. Before the first commit show the destination alone, such as "On this Mac". During a draft or failure put the draft state beside that destination. Never apply a previous "Saved" to new input. Add sync status only for an enabled workspace. Show the most urgent problem first and keep all independent facts inspectable.

### Keep edits recoverable

| Observed condition | Visible words | Available action and behavior |
| --- | --- | --- |
| First read or older results during refresh | Opening issues / Showing previous results | Keep selection. Ignore stale replies. Never infer empty from a page with a continuation. |
| Read complete, workspace empty | No issues yet. Write down the first thing that needs doing. | New issue |
| Active filter, exhausted result | No matching issues | Clear filter. Preserve unrelated search context. On Mac the optional line "Nothing here. Breathe." cannot replace this action. |
| Created outside filter | Created outside this filter. | Open. Restore the prior filter on return. |
| Blank title | Enter a title. Your draft is open. | Focus Title. Keep all other fields. |
| Uncommitted edit / write in flight | Unsaved changes / Saving | Commit on blur, Enter in a single line, pause or close per [editing rules](design.md). Escape restores the last commit while still drafting. Reconcile an in-flight write before offering Undo. |
| Confirmed local commit | Saved on this Mac / saved on this machine / Saved in this browser | Use the Mac, terminal or browser string respectively. Browser requires transaction completion. Inspect History. |
| Before relying on browser storage | Clearing site data can remove your local issues and unsent changes. | Export. If persistence is unavailable, say "Temporary preview. Closing this tab can discard your work." Offer a copy before exit. |
| Out of space | Storage is full. Copy your draft before closing. | Copy draft. Retry after freeing space. Preserve input and block silent close. |
| Write rolled back | Could not save this issue. Your draft is open. | Retry or Copy draft. Claim a draft only while available. |
| Lost write response | Could not confirm the save. | Check status against the original operation. Keep the draft. Avoid blind replay. |
| Stale local revision | This issue changed while you were editing. | Compare with draft. Reapply against the reviewed revision or keep the draft. |
| Key range exhausted | No issue keys are available. Your draft is open. | Copy draft, Export or start a new workspace. Preserve every existing key. |
| Read-only | Read-only. Changes are unavailable here. | View or copy where permitted. State a narrower restriction at the affected control. |
| Partial batch | Saved 1 of 2 changes. One needs review. | View results per issue. Retry only eligible remaining edits. A grouped Undo checks each saved revision again. |
| Concurrent titles | Two titles are available. Showing one for now. | Compare titles, Keep this title or Use other title. Show all candidates for larger sets. Editing the title chooses a replacement for the versions reviewed. Keep other fields editable. |
| Delete versus edit | This issue was edited and deleted. | Show both, including the text at risk. Offer Keep or Delete after review. Keep other work available. Pause purge while unresolved. |

Show Review conflict beside provisional values. A provisional title is deterministic for a given candidate set. Never call it "newest". Distinguish a concurrent alternative from a rejected stale draft. A verified exchange can bring both titles to this device.

Confirm deletion with "Move COR-128, its plan and Discussion to Trash? You can restore them for at least 30 days. Deleting here leaves published copies in place." Show the actual issue count and affected set. Report "Moved to Trash" and offer Undo. In Trash, offer Restore with the deadline when known. For all synced deletions the clock starts on verified Owner receipt. Until that is known show "Waiting for the owner device to record this deletion." Use "Restore until at least {date}" after verification. Keep Restore available until actual purge. Explain that local cleanup follows the window, at the next authorized checkpoint for synced work. Existing exports, backups and other copies may survive. Apply [storage](storage.md) and [retention](replication.md) rules.

Before Export say "This file contains readable workspace data, including retained history, deleted content and conflicting versions." Let the person choose a new destination. For Import say "Open as a new local workspace. Check its issues before using it." If validation fails, keep the original and offer Choose another file. For Back up say "Keep the backup in protected storage. It may contain readable issues." Restore into a new location, check it before switching and keep sync disconnected.

### Turn on sync

Use one sequence on every enrolling client, including a phone browser only after [SY-07 and SY-08](replication.md). Access it from the footer or Settings > Account > Sync. Before those gates, keep the browser local, with no sign-in promise.

1. Ask where. "Where should the encrypted copy be kept?" Show Formola's server and Your own server side by side, with what each needs: "Sign in with GitHub. The first time, that creates your account." and "No account needed." One is chosen already. An answer that isn't available stays in sight and says why. Show the disclosure below for the chosen one, and capacity. Ask for this device's name, which the others see and which can't change later. Offer Not now. Nothing about the workspace leaves the device before this ([decision 72](decisions.md)).
2. Sign in, for Formola's server only. The button says what for: "Sign in to sync". Use device authorization on Mac and terminal, redirect on web. Own-server users skip GitHub and follow the selected server's admission rules. If the account has workspaces that aren't on this device, say so and offer to add one before making another.
3. Confirm the endpoint. Check your own server's address and show the exact one before anything is sent there. Confirm before transmitting workspace data. Switching operators requires new authorization.
4. Save the recovery key. For the Owner show the recovery warning below. Save the full recovery kit, reopen the saved kit and verify the local sealed archive and require "I saved my recovery key" before activation. Never echo a secret into routine output.
5. Add a device. Offer Add device and Later. Pairing a Member requires verification even after sign-in. Joining follows the invitation flow below.
6. Finish. "Sync is on for this workspace." Use only after activation. Show any remaining transfer or recovery checkpoint work separately.

#### Show what leaves

The panel reflects [SY-07](replication.md), [hosted sign-in and publication](hosting.md) and [separate transfers](extensions.md). Use the actual operator names. Keep these facts visible at consent. Omit inapplicable hosted-account language for an independent endpoint. Never imply that its operator follows Formola's retention policy.

- "Hosted sign-in links your GitHub account ID to workspace IDs and device slots. GitHub can return your public profile, including a public email address, during sign-in." Explain the optional import of a name and avatar into the workspace. The hosted service retains the numeric ID and discards email. Public access can include public repositories and gists. Only your profile is fetched for identity. It requests no private email or private repository access.
- "The service sees your network address, request headers, connection times, sizes and traffic patterns. It can link workspace, account and device IDs and see roles, pairing, admission and failures."
- "It receives request credentials and session information. It sees sync positions, generations, key changes, control records, encrypted data and checksums. It can see a publishing slot, its policy version, whether publishing is enabled and whether Members can publish." Distinguish what is processed from the records kept under the [service rules](hosting.md).
- "The service keeps account links while connected, session records for up to 30 days and the encrypted workspace until replacement, removal or service closure." Link the exact provider and account deletion terms. These words apply to the proposed hosted service only.
- After verification only, "The sync service cannot read issue keys, titles, descriptions, Discussion, labels, workspace names, people or branches from encrypted sync data." On web add "Code delivered by the app site can read this workspace while it is open."
- "Publishing sends the fields you choose to a separate service in plain text. GitHub branch names and pull request posts can disclose issue details to repository readers." Show badge counts separately. Warn at each command, plugin, copy and export about its own destination.

#### Sign in and pair

| State | Visible words | Next action and limits |
| --- | --- | --- |
| No account connected | Sign in with GitHub. On the way to sync, Sign in to sync | First on the Account page. Say that syncing through Formola's server needs an account and nothing else does. Signing in there turns nothing on. Never request repository permission here. |
| Device code or redirect outstanding | Waiting for GitHub | Show the actual app, verified destination and expiry, Cancel and a return path. "Only enter a code you requested." Keep secrets out of history. |
| Authentication confirmed | Signed in with GitHub | Choose storage or Join a workspace. Show locked workspaces without their contents until admitted. |
| Canceled / failed / expired | Sign-in canceled / Could not sign in / Code expired | Continue locally or start a fresh sign-in. Expire the prior attempt. |
| Owner authorizes joining | Add device / Invite person | Bind the intended person, device and role. Share a private invitation link once. Use Accept invitation on the new Mac. Check for acceptance and review the requesting device in Sync. Return to Join to check access. Keep technical exchanges under advanced options. Show the request deadline and warn that a newer copy can supersede it. For live pairing keep Scan code or Enter code and the five-minute deadline. |
| Live pairing in progress | Compare all six words on both devices. | Verify identity separately. Require They match on both devices. Offer Stop on both devices. "The words differ. Pairing stopped." Release no workspace key on mismatch. Expired or reused invitation requires a new one. |
| Full roster including Owner | This workspace has {limit} devices. Remove one before adding another. | Use the verified roster limit. On Owner open Devices. On Member identify the owner action. Never evict automatically. |
| Sign out on this Mac | Signing out stops sync on this Mac. Your issues stay here. The server keeps its copy. | Offer Export first. "The Owner removes a Member slot separately." If offline say "Could not confirm sign-out on the server." Show session expiry and remote session controls. Localize the destination elsewhere. |
| Remove device | Stop sending new changes to this device? Existing copies can stay on it. | Show the exact device. After confirmed removal and key transition explain the cutoff. Before that say "Removal pending". |

If the reserved endpoint or handle changes before activation, show "Setup expired. Save the new recovery kit before continuing." Explain that an older group can still occupy a slot after total device loss. Offer offline export and the operator's retirement policy.

Recovery warning after review only. "Save the full recovery kit with this key separately. After signing in again as the owner, you can recover work through a retained checkpoint if one is available. Later or unsent edits may be missing. Anyone with the key and a copy of that checkpoint can read it. If you lose the kit and all trusted copies, you can lose the workspace." Explain the key is part of a recovery kit. Show the last confirmed recovery point or "No recovery checkpoint confirmed". If freshness cannot be established, say so. Confirm starting a new group and pairing devices again. Substitute the operator's retrieval requirement for an own-server recovery.

### Describe one exchange

| Observed condition | Visible words | Action and limit |
| --- | --- | --- |
| Local changes await transfer or confirmed receipt | Pending sync · 3 | List the waiting changes, including uncertain receipts. Count logical changes. Sync now respects backoff. |
| Offline with local saves | offline, edits stay here / offline · 2 changes waiting | Open waiting changes. Try again now when eligible. Reconnect triggers a bounded run unless paused. |
| One failed request | Could not reach the sync service. | Keep pending work visible. A failed attempt alone cannot prove offline status. |
| Actual work under way | Sending 1 change and checking for new ones | Use only for observed activity. After an upload receipt while still applying incoming work use Checking changes. |
| Observed position verified and applied locally, no pending change or uncertain receipt | Synced · just now | Show actual check time. "This device checked for changes. Other devices may be offline." Invalidate on new work. Expire “just now” once to the absolute check time without a ticker or an idle network poll. |
| Person paused | Sync paused | Resume sync. Offer Sync once to authorize one run while staying paused. Preserve pending counts. |
| Hosted admission closed / account full | Hosted sync is full. Keep working locally. / This account has reached its workspace limit. | Continue locally or choose another eligible endpoint. Identify the relevant limit of two hosted workspaces owned or eight linked per account. Never offer payment. |
| Service at capacity during a run | Sync paused. The service has reached its limit. | Continue locally. Show retry time only when known. |
| Workspace upload limit | Sync paused. This workspace has reached its sync limit. | Show owner options and Export. Keep pending changes. |
| Incomplete owner transition | Waiting for owner | Explain which owner action is missing. Continue local work. |
| Confirmed removal | This device can no longer sync this workspace. | Inspect or export unsent changes. Preserve the local copy. |
| Verification failed | Sync paused. Could not verify these changes. | Keep the last verified state. Inspect details or recover from a trusted copy. |

### Separate sharing decisions

| Action | Wording and required controls |
| --- | --- |
| Copy link | "Only members with access can open this issue." The opaque link grants nothing. Resolve locally. On failure say "This issue isn't available on this device." |
| Copy as Markdown / Copy for AI / Export as image | Preview the actual readable fields. "Other apps and clipboard services may read this text." For image export show the destination. Copy for AI does not itself send data to a model. |
| Publishing unavailable | "Publishing is off for this workspace." If applicable, "Only the owner device can publish." Offer existing-copy management even when new publication is disabled. |
| Publish a read-only copy | "Anyone with the link can read this copy. The publishing service stores it in plain text, outside encrypted sync." Preview page and image. Include Title and offer key, status, priority, description, labels, due date and direct Plan titles and statuses. "Check the selected text for secrets." Name the recipient. Offer 1, 7 (default) or 30 days, or No expiry. Explain that the duration starts on acceptance. Show the confirmed end time on the receipt. Keep it on update unless changed. |
| Before Publish, Update or Unpublish | "Readers can keep copies. The page and image close when they expire or you unpublish. Active data is deleted when you unpublish or within 24 hours of expiry. Provider recovery copies may remain for up to 30 days after deletion." Keep the limit beside the decision. No expiry requires explicit selection. |
| Confirmed publish / update | Published / Published copy updated. Show Copy public link and expiry. |
| Unknown publication outcome | "Could not confirm publication." Check status before retry. Do the same for updates and removals. |
| Unpublish | "Stop serving this copy and its image? Copies already saved elsewhere will remain." After confirmation say "Unpublished". On expiry say "This copy has expired." If cleanup misses its deadline say "Access stopped. Deletion is overdue." only when cutoff is verified. Use generic "Copy unavailable" for a public miss. |
| Publish a badge | "Anyone can read the open issue count and when it was updated." Preview separately. Show the observed time and warn that cached counts can outlive removal. Require the designated Owner device. Explain that a changed count updates after verified sync, subject to rate limits. Publishing an issue grants no badge access. |

Display the public link only after confirmation. Say "Local edits won't update this copy" for a snapshot. Only eligible signed-in devices in a converted or ordinary hosted workspace may publish. Under Published copies offer Update on the originating eligible device and Unpublish to the authorized creator or owner. Show Report abuse on public pages. Disabling new publications leaves existing copies in place. Report "Waiting for the service to confirm" until remote enforcement is acknowledged. Reconcile overlapping posts. A denial or failure preserves the private issue.

M inject each state, including lost replies, delayed reads, tab eviction, removal, divergent fields, provider outage and cancellation. Compare controls and announcements to independent receipts and reopened records. Capture sign-in, clipboard and network destinations with synthetic data. H ask where the edit lives, who can read it, what survives and how to recover. A hidden draft or unsupported success blocks release.

## COPY-03 (D) · Show the next action

Use the [shortcut appendix and state examples](design.md). Show one primary action. Report a change where it happened. A toast sits above the toolbar, yields to menus and sheets and offers at most one action. Use a choice sheet for alternatives. Confirm irreversible consequences and obtain permission before any new external disclosure, even if a local edit can be undone.

| Surface | Replace | Proposed copy or action |
| --- | --- | --- |
| Mac | Operation successful | "Moved COR-128 to Done." Offer Undo against the committed revision. Move focus to the next visible issue when the old group loses this row. |
| Terminal at rest | Action menu available | `/ Find · n New · : Commands · ? Keys` |
| Terminal selection | Toggle completion | `s Status   p Priority   b Start work   r Agent   c Share`. Show `d Due` among shortcuts. Narrow views keep the path to more commands. |
| Web | Stored permanently | Saved in this browser |
| CLI error | Revision mismatch | This issue changed. Read it again before editing. |
| Documentation | Manage the status field | Select COR-128. Choose Status, then Done. Use Show done to find the issue again. |
| Agent handoff | All set | Added one progress comment to COR-128. Checked it in Discussion. The draft pull request is still unconfirmed. |

### Inspect Core

Proposed CLI v2 example for [the contract](contract.md). In a selected Core test workspace with the original eight issues, run these read-only commands before changing any status.

```sh
formola issue list --status open --json
formola issue get COR-128 --json
```

Expect seven open issues across the complete result and one Done outside it. COR-128 reads "Sync conflicts when editing offline on two devices". It is Urgent and In progress, assigned to the current person (ME) and due December 18, 2026. Pull request #482 in `formola/desktop` is open. A later manual status choice explains In progress. Use synthetic integration records for a sample, without contacting that repository.

M run the proposed commands against W0 fixtures, parse success and error output and compare to an independent read. Test that typing `d` cannot change a field. H review translated strings, a right-to-left Community hall title with a left-to-right key and the controls remaining at the narrowest size.

## COPY-04 (B) · Name the recipient and authority

Apply [Powers and outbound disclosures](extensions.md). A suggested change, a grant and a completed action require different evidence. Render real values before permission, including the destination, exact fields and duration. Treat these as alternative examples from Core, independent of the fixture's initial state.

### Connect a repository

"Connect GitHub. Link pull requests to issues." Offer one quiet, dismissible strip. At setup show the repository, grant holder, device and actual GitHub permission labels. For the proposed repository grant say "Read metadata and checks. Read and write contents and pull requests. Contents access also allows changes to files." Show every repository the token could reach. Name the app operator. “The app operator can also create credentials with the permissions you install.” "Members of this workspace can see pull request details, including branches, checks and change counts, even without repository access." Keep repository access distinct from hosted sign-in.

Before either optional bot post show "Requires a separate bot installation." Name the repository administrator's credential issuer, rights, retention, requester and repository data it receives. Warn "The issuer can use its permissions independently. Readers and automation may retain posts." List triggering changes. Obtain a separate choice for each flow.

- "Create this branch in formola/desktop? People who can read the repository can see the issue key and title words in its name." Show the generated name, base, planned assignment and status. Explain "Creating the branch can start repository workflows." A saved authorization applies only to its reviewed scope. "Branch created" needs confirmation. Offer Copy checkout command and Open in editor. If the local write fails say "Branch created. Could not update COR-128." Reconcile before retry.
- "Move to In review when a pull request opens." "Move to Done when the last pull request merges." Explain "Changes appear when a connected device checks GitHub." Show the last check time. "Moved to In review after #482 opened." Undo applies to the local status only. A repeated event must respect a later manual choice.
- Optional comment. "Post the issue key, title, status, priority, assignee and plan progress to this pull request? Anyone who can read the repository can see them." Preview the post under the actual posting identity. Explain write access to pull requests. Declining keeps linkage available.
- Optional check. "Show the issue key and status in a GitHub check? Repository readers can see both. This requires write access to checks." Show the actor and any additional fields. Repository rules may make checks required. Never promise an unblockable merge.
- "Stop GitHub updates on this device? Existing branches, posts and copies will remain." Distinguish disconnecting locally from revoking a GitHub authorization.

### Run a command

On the grant show the configured executable and arguments, device, folder, separate branch and selected text. For example, "Your agent command runs on this Mac on agent/cor-128-sync-conflicts." Render the offer only where the selected tool can run. "Formola gives this issue's text to your command. Your command controls where it goes next." For a selection-only grant substitute "the selected text" and preview any additional context.

"These permissions limit requests to Formola. The command may also use files, network access and credentials available on this machine. It can send data elsewhere or push code." Never imply automatic sandboxing, retention terms or a verified downstream provider. For a provider Formola operates or contacts directly, require its actual name, content, purpose, retention and a separate transfer decision. Without these facts omit that transfer.

| State | Required presentation |
| --- | --- |
| Proposed | "Run on COR-128?" Show the exact choices. "Read this issue and its plan", "Post up to 3 progress comments to Discussion", "Open a draft pull request in formola/desktop", "Set status to In review". Preview the allowed GitHub fields and audience before granting. |
| Authorized | Show selected operations only, their limits, exact expiry and "You can stop the session. Its grant ends within 30 minutes." A preauthorized request needs no duplicate prompt. Ask separately for changes to Title, Description or Plan, a merge or a different target. Deny unsupported actions. |
| Accepted / running | "Queued for COR-128." Then "Working on COR-128" only on observed start. Show Stop and the live activity log. Distinguish the command's report from confirmed effects. |
| Correction before dispatch | "Use the selected line only." Show the narrower preview, invalidate the incompatible grant and keep the change local to this request. |
| Change confirmed | "Posted 1 progress comment to Discussion." Show its actor and affected issue. Only a fresh read warrants "Checked the comment on COR-128." |
| Stop requested | "Stopping. Existing changes will remain." Cancel queued operations, close the grant and reconcile in-flight effects. Never announce process termination on a request alone. |
| Partial or uncertain | "Formola access ended. One comment remains. Could not confirm the draft pull request." Offer Check status. If the process may still be running, say so. Do not replay blindly. |
| Verified completion | "Draft pull request opened. Checked its branch on GitHub. COR-128 is In review." Display only fields actually verified. A successful process exit alone cannot support this message. |

In Share, Connect an assistant shows the local command `formola assistant --stdio`. "Allow this assistant to read COR-128 and suggest changes? Review each edit before applying it." Identify the calling tool and its possible onward access. An assistant gets no implicit write grant. Plugins start with "No plugins installed." Review each local installation and grant separately.

M exercise refusal with zero dispatch, changed commands, expiry while queued, partial progress, process escape assumptions, lost receipts and a concurrent edit. H identify what left the device, which tool could send it onward, what Stop preserved and what was actually checked without reading logs.

### Authorize machine access

Use [MA-02](access.md) for the terminal controller and any matching shell controls. In both previews show the bound workspace, key, issue UUID and current revision from [the Core transcript](contract.md). Keep service, issue and recipient names visible before approval. Substitute only verified values. Show minutes left and an absolute local time with zone. Keep Stop reachable by keyboard. Show payload text as quoted data. Identify a proposed instruction as a proposal.

| Evidence | Example for a synthetic session |
| --- | --- |
| Read-only preview | “Allow Test device to read the title of COR-128 for 15 minutes? It can keep a copy.” Show the actual title. Offer Allow read and Cancel. |
| Additional permission selected | “Test device will also see In progress. It can move this issue to In review once and add up to 3 comments. Members can see these changes after sync. Public updates and GitHub posts from these changes require separate review.” Offer Allow these actions and Cancel. |
| Peer cannot reach the device | “Device unavailable. Nothing queued.” Never infer the result of an earlier request. |
| Lost reply | “The status change may have been saved. Check the receipt before trying again.” Offer Check status locally. |
| Verified commit followed by Stop | “Access stopped. COR-128 moved to In review on this device.” Show sync state separately. |
| Grant closed with an unresolved effect | “Access ended. The last change is unconfirmed.” Keep the operation reference available locally. |

For appearance use [UX-09](design.md) wording. With forced contrast or larger text, explain any constrained choice where it is set. Preserve warning text and the safe action. Never represent a local preference change as an issue save.
