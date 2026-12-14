# Name the outcome

These are proposed strings and test fixtures. No command or delivery example reports a live result. Apply [writing and delivery](../../governance/snapshot/chapters/language.md), [interaction and delegation](../../governance/snapshot/chapters/interaction.md) and [privacy](../../governance/snapshot/chapters/privacy.md).

## COPY-01 (D) · Use issue language

Use the same nouns across clients so a person can move between them. Keep API spelling in the interface reference. Name the action in controls and the resulting state in the list.

| Concept | Human wording | Avoid |
| --- | --- | --- |
| Workspace and record | Community hall, New issue, Find issues | Repository, ticket object, initialize |
| Fields | Title, Description (`body`), Status, Labels | Payload, lifecycle, metadata |
| `open` and `done` | Open, Done. Use Mark done and Reopen | Toggle state, resolve entity |
| Find and organize | Filter, Clear filters, History | Build query, event stream |
| Choose an edit | Compare titles, Keep this title, Save | Prefer local, resolve head |

Use "Marked done" when the issue status changes to Done. Marking an issue done cannot confirm whether the venue has a ramp. Leave the author's title intact. Show the full issue and workspace on demand, especially when two titles match.

M · Check language keys against status variants and action availability. H · Follow the [same sample issues](study.html) across list, detail, terminal and documentation. A reviewer must be able to describe the result of each verb before using it.

## COPY-02 (B) · Match claims to evidence

Separate retention, transfer and review. An edit may be durable and pending at once. Put blocked work first. Keep other facts in detail. Hide sync indicators for local-only work. The initial browser surface has no enrollment action. Use the [replication contract](replication.md) for the exact conditions of a completed exchange.

| Observed condition | Copy | Next action and recovery |
| --- | --- | --- |
| New, readable workspace has zero issues | No issues yet | New issue |
| A filter excludes every issue | No matching issues | Clear filters. Preserve the search until cleared |
| First read in progress | Opening issues | Return to workspace selection if available. Never flash an empty result before the read completes |
| Previous results visible during refresh | Showing previous results | Keep selection. Discard results from superseded requests |
| Created issue falls outside current filter | Created outside this filter. | Show issue. Preserve a way back to the exact filter |
| Required title missing | Enter a title. Your draft is open. | Focus Title without discarding Description or Labels |
| Native or terminal transaction committed | Saved on this device | Continue editing. Show History for retained changes |
| Browser transaction committed | Saved in this browser | Before first save explain "Clearing site data can remove these issues." Offer Export when available |
| Browser reports storage full | Storage is full. Copy your draft before closing this tab. | Keep text selectable. Retry after space is available |
| Local save failed with confirmed rollback | Could not save this issue. Your draft is open. | Copy draft or retry the same edit. Only promise the draft while it remains available |
| Client lost contact before the write result | Could not confirm the save. | Check status. Preserve draft and request identity. Reconcile before repeating |
| View opened read-only | Read-only. Changes are unavailable here. | Keep viewing. Copy only when permitted |
| Issue edits allowed, workspace sharing denied | Add devices from the owner device. | Continue editing. Show this reason at the unavailable action only when policy confirms it |
| Local revision changed before save | This issue changed while you were editing. | Compare the current value and draft. Reapply against the reviewed revision or dismiss and keep the draft |
| Sync enabled, confirmed local change awaiting transfer or receipt | Pending sync | Inspect pending changes. Sync now when allowed |
| Connection attempt failed | Could not reach the sync service. | Leave Pending sync visible for outstanding changes. Retry after backoff. Continue local work |
| Service reports capacity reached | Sync is paused. The service has reached its limit. | Show a retry time only if supplied. Keep local work and export available |
| Workspace reached the upload limit | Sync paused. This workspace has reached its sync limit. | On the owner device show capacity and recovery actions. Preserve local edits and offer Export |
| Service accepted an owner change, new snapshot still pending | Waiting for owner | Explain which device must finish syncing. Continue local work |
| Confirmed device removal | This device can no longer sync this workspace. | Keep the local copy. Let the person inspect or export unsent changes |
| Host accepted a change but incoming work remains | Checking changes | Show while checking. A receipt alone cannot justify Synced |
| Completed exchange, observed host position applied and verified, no pending transfer or uncertain receipt at the same local check | Synced | Show last check time. Explain that other devices may be offline. Invalidate on a new change |
| Concurrent edits retained | Review conflict | Show all alternatives. Require a reviewed choice before editing again. For a deletion against an edit, preview the issue before choosing Keep or Delete |
| Update cannot be verified | Sync paused. Could not verify these changes. | Preserve the last verified state. Inspect details and recover from a trusted copy |
| Some selected changes committed | Saved 1 of 2 changes. One needs review. | View results by issue. Retry only eligible outstanding work |

Synced may coexist with Review conflict. Every enrolled device could hold the same two titles. Put Review conflict on the issue and Synced in workspace status. Compare complete label sets, even when two devices added different labels.

Before enabling sync, identify the endpoint and authorized devices. Explain that recoverable deletions and conflicting versions travel with current issues. State that stopping sync leaves copies already shared. Ask separately before removing remote data.

M · Inject each condition, including delayed reads, failure after commit, stale revisions and lost acknowledgments. Assert the displayed state, available operations and accessible announcement against independent receipts and reopened records. H · Ask where each edit lives, which change another device might lack and how to recover. An empty page with a continuation is still searching. Show a miss only at exhaustion. A false success or hidden draft blocks release.

## COPY-03 (D) · Fit the surface

Use short labels where the issue stays visible. Include the affected issue when context disappears. The following revisions preserve the intended action while removing ambiguity.

| Surface | Before | Proposed |
| --- | --- | --- |
| Native | Operation successful | Marked done. Offer Reopen on the issue |
| TUI list | Action menu available | `/ Find   n New   ? Commands` |
| TUI selection | Toggle completion | `d Mark done` for an open issue in list mode |
| Web | Stored permanently | Saved in this browser |
| Human CLI error | Revision mismatch | This issue changed. Read it again before editing. |
| Documentation | Manage the status field | Select the issue and choose Mark done. Find it again under Done. |
| Agent handoff | All set | Added Setup to the room booking. Checked its labels on this device. Sync is off. |

### Inspect open issues

Proposed CLI documentation fixture. Start in the selected Community hall workspace with the seven sample issues loaded. Request up to 20 open issues. Use the full ID for the wheelchair access issue in place of `<uuid>`. See the [command contract](contract.md) for types, defaults and error handling.

```sh
formola issue list --status open --limit 20 --json
formola issue get <uuid> --json
```

Expect six open issues in this fixture. Check the selected title and status against the fixture. Keep JSON output parseable on both success and failure. Human wording never replaces the stable error code.

M · When implemented, run both examples with a fixture ID. Parse output and compare the result to an independent read. Check that typing `d` in a text field never marks the issue done. H · Review the shortest and longest translated strings at the [design review sizes](design.md). Verify the Arabic sample title stays readable beside a left-to-right label and identifier. Have a fluent speaker review the actions in context.

## COPY-04 (B) · Explain delegated work

An optional helper acts under a specific grant. Show the recipient, fields and reviewable changes before granting access. This example uses a local workspace with sync off. The helper already has permission to read the two selected titles and labels.

| Fact | Example display and behavior |
| --- | --- |
| Suggestion only | "Add Setup to 2 issues?" Show the room booking and welcome signs, including each existing label. Offer Apply and Cancel |
| Permission granted once | "Allowed once on this device." Show the two IDs, labels-only change and actual expiry in details |
| Accepted, waiting | "Queued for 2 issues." Offer Stop while waiting |
| Execution started | "Adding Setup." Let the person inspect progress without blocking other work |
| First label committed, second stopped before dispatch | "Stopped after 1 change. Setup was added to the room booking. Skipped the signs." Show the saved field and any remaining work |
| Reread confirms the first result | "Checked the room booking. Setup is present." Do not claim the booking itself was confirmed |
| Alternate outcome if the second write lost its response | "The second label change is unconfirmed. Checking the signs issue." Use only during an actual status check. Retain uncertainty if the receipt cannot be recovered |

If corrected to "only the signs" before execution, show the revised selection and invalidate the previous approval. Limit the correction to this request. After a commit, reveal the completed change. Offer to remove only the added label if still current and authorized. A cancellation cannot recall content already sent.

A transfer needs its own decision. For a remote suggestion, use "Send the selected title and description to {provider} for a suggested title?" Render the actual recipient, preview, retention terms and Send or Cancel before disclosure. Hide the action when those facts are missing. Declining leaves manual editing available. Applying a returned suggestion still requires permission to change the issue.

M · Test refusal with zero transfer, a narrower correction, expiry while queued, interruption on both sides of commit and a concurrent label change. Compare receipts to the item history. H · Require a reviewer to identify the actor, data destination, changes that survived Stop and exact scope of recovery without opening a diagnostic log.
