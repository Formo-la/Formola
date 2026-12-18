# The issue window and its peers

Experience specification for the Mac, browser and terminal. Read with [words and failures](language.md), [stored behavior](storage.md), [shell choices and measurements](research/interfaces.md) and [brand](brand.md). The [layout study](study.html) records the earlier comparison only. The approved experience in the December 15 design, as recorded in the parity audit, replaces that recommendation. Dimensions at unpictured sizes, exact values marked P and tests marked F need verification. M denotes a machine check and H a human review.

## UX-01 D · Start with the work

The resting view is the work. At rest a window shows content and one way to add more. In the list, show the workspace, search icon, visible + for New issue, filters and groups, then the save location. Keep the toolbar away until selection. No permanent sidebar, setup checklist or dashboard. One quiet, dismissible invitation per unconfigured Power is the limit. Offer only GitHub initially, at the foot of the list, never in each row or as a primary action. “Connect GitHub. Link pull requests to issues.” Dismissal persists on this device.

**First run** is one screen. Offer New workspace with one local name field. Also offer Join a workspace, recovery and the explicit sample choice under UX-06. No mandatory account, team roster, repository or cycle. Return directly to the last accessible workspace on subsequent use. The workspace menu leads to switch, create, join, people, Trash, Export, Import, Backup and Settings. Repeat these in Commands. Where supported Backup contains Back up and Restore backup. Explain plaintext scope and destination before export. Preview counts, rejected input and new workspace identity before import. Restore a backup separately and check it before replacing anything. Use DATA-04 for exact contents and limits.

**Capture** starts at the top of the list. Focus Title, show “Enter to create” and an accessible Create control. Only a title is required. Commit once outside composition. Keep focus and the original text on validation failure. Reveal the created Todo in its group or offer Open in a toast when the current filter excludes it. Quick capture adds optional Status, Priority, Assignee, Due and Label chips. New from clipboard previews plain text under the same bounds. Never read the clipboard on focus.

### Find an issue

Use All, Mine and Urgent over open work. Mine matches the person bound to this device. Group by In progress, In review, Todo, Backlog, in that order, latest change first within each per DATA-02. Show done appends Done. Reach Canceled through an explicit status filter. Allow exact label, status, priority, assignee and cycle filters. If Cycles is on, show the cycle number and dates with Move to cycle available. Default to off, then 14 days from the configured start. No percentage indicators.

Each heading has the matching count at the query snapshot. Use store totals, never the loaded page length. Announce loading, failed reads and changed results separately. Refresh a stale cursor around the focused ID. At exhaustion distinguish an empty workspace (“No issues yet. Write down the first thing that needs doing.” and New issue) from no matches (“No matching issues”, optional “Nothing here. Breathe.” on Mac, then Clear filter). Show access and verification failures in place of misleading empty results.

A row carries a status mark, key and title. Show priority only for High or Urgent. Show a due date on open rows only when late, today or within seven days in the local civil calendar. Supply an absolute date alongside relative help. Use initials with full assignee name, named labels with palette dots, plan progress and a linked pull request chip when applicable. Let long text wrap on demand. Move secondary fields below the title or into detail before clipping actions. Preserve a complete accessible name. Keep identity by UUID through renaming and key lookup.

### Work in the document

Keep a quiet unboxed Geist Mono formula line at the top, for example `ƒ COR-128 · in progress · urgent · ME · Dec 18`. The thin mark opens Properties, the key opens issue actions and each value opens its picker. Provide a keyboard path to every token. Omit empty tokens, add them via Properties. Wrap at separators if needed. Keep the line reachable without obscuring a focused field.

Edit Title and Description in place. No Edit, Save or Cancel buttons. Commit to the local store on blur, Enter in a single line, after a two-second pause or on close. During composition defer until the input method finishes. Coalesce overlapping triggers, retain later typing across acknowledgments and never let an old reply clear a newer draft. Escape restores only the uncommitted field to its last confirmed value. Use Undo for committed changes. Keep controlled close pending if a draft cannot be secured. Never rely on browser unload. Explain the risk of loss on forced exit. Report a saving state before a receipt. On missing acknowledgment check the same request, preserve the text and offer recovery per COPY-02. On a stale revision show both versions for comparison. Human history may group adjacent typing without changing the receipts.

Use Set status for all six choices. Dim and strike Done titles while preserving contrast. Offer Undo. When a row leaves its group, move focus to the next visible row, then the previous, then New issue. Keep an open document anchored to its ID. Plan lines are independently openable issues with keys and status. Offer Add sub-issue, Move up, Move down and removal from the plan without deleting the child. Show progress as “1 of 3 planned done”. Discussion interleaves comments, replies, mentions, +1, agent updates and attributable history events. Include named author, time and reply target. Keep a history-only view. Use the sync disclosure only when it applies.

**Conflicts** stay local to the affected field. Show the deterministic provisional value from SY-02, visibly marked Review conflict everywhere it affects a result. The greatest unsigned operation UUID has no time meaning. Present each candidate with provenance and a one-step choice beside the field. The terminal can show one at a time with the alternate ready to choose. Editing this field resolves the candidates observed at that revision. Retain concurrent alternatives and recheck on commit. Other fields remain editable. Surface competing live and deleted states from Trash too. A synced issue can still need review.

**Trash** includes the affected plan and Discussion. Show the scope and restoration period before Delete, then offer Undo. Trash shows the key, title, deletion date, recovery deadline or retention pending and Restore until actual purge. Commit each confirmed deletion group atomically. Report partial outcomes between groups. Explain the 30-day recovery window and subsequent local maintenance or authorized sync cut under DATA-07. A retained deletion marker protects against stale replicas. Do not imply erasure of exports, posts, public copies or disconnected devices.

## UX-07 D · Power by selection

An object's tools appear when it is selected, in one fixed place and order, and leave when it is deselected. Select a row by click, tap or Space. Open its document by Return, double click or the title link. A focused row alone does not grant a selection. Distinguish selection, keyboard focus and an open document in every representation. Escape closes the top layer first, then clears selection. Restore the invoking control or the nearest surviving row.

Raise one bottom toolbar **Status · Priority · Start work · Agent · Share**. Use that order on the phone sheet and in terminal hints. Keep both optional tools in place before setup so their keys, locations and purpose stay discoverable. Activation then opens setup with no external effect. State missing permission or unsupported host explicitly. Do not simulate a success. No new slots for extra actions.

One search and command field serves every surface. It groups matching rows under Issues and available commands under Do something. Scope results by workspace, selection, access and active layer. Arrows move, Return opens or invokes, Escape dismisses. Drop stale results when the query or context changes. Show the key on each assigned command. It works directly in that scope. For actions without a dedicated chord show the command sequence wherever listed. The command field can invoke them independently of menus.

### Context menus

Target the object under the pointer. Right-click within a selection keeps the set, outside it targets the new object. Provide the same list by keyboard via the platform context action or Actions in the command field. Preserve normal spelling, clipboard and input method menus in text. Show actual local key equivalents, reasons for disabled items and submenus for choices.

| Target | Inventory in order |
| --- | --- |
| One issue | Open, Open in new window where supported, Status, Priority, Start work, Agent, Share, Assignee including Assign to me and Unassigned, Due, Labels, Move to cycle, Properties, Plan, Discussion, History, Copy key, Copy branch name when linked, Duplicate, Delete |
| Several issues | Count, Status, Priority, Assignee, Due, Add label, Remove label, Move to cycle, Delete. Keep the three single-target toolbar slots unavailable with “Select one issue”. |
| Empty list area | New issue, New from clipboard, Find issues, Filter, Clear filter, Show done, Group by, Sort by, Trash, Settings. Offer status grouping or a flat list and latest change first or ascending key by prefix then number. |
| Selected sentence | Create sub-issue, Start a thread, Agent, Copy, then standard editing actions where writable. Quote the selection, retain the source and check its revision before using it. A thread opens a composer. Agent opens a grant. |

Use platform additive and range selection, plus Space toggles, with a visible count. Freeze target IDs and revisions at invocation. Each change stands on its own, with a revision check per issue. Delete targets are whole DATA-07 groups. Collapse overlapping roots into one reviewed scope. “Saved 1 of 2 changes. One needs review.” links to individual results. One grouped Undo attempts only confirmed, still valid inverses and reports any new conflicts. Never imply local Undo retracts a remote ref, command, post or disclosure.

### Feedback

One white primary action per window when a primary action is needed. A foreground sheet takes that role from the parent. Use a bottom toast above the toolbar with at most one action. Move it aside for menus and sheets. Keep it out of the focus path until requested, pause dismissal on focus or hover and retain recovery in history or Trash. Announce changes politely without moving focus. Keep blocking errors persistent with the next action.

Use a sheet for a real choice. Confirm irreversible actions including Remove device and Unpublish. Delete is a narrow UI-07 exception because it affects descendants and other devices and recovery expires. Show the exact count and safe exit. Explicit grants for outbound data and execution remain required. A keyboard shortcut cannot bypass authorization.

## UX-03 D · Mac windows

Use a separate list about 380 × 680 pt and document about 720 × 640 pt. This allows the list to stay small beside an editor. Put the wordmark in the custom list title area and only the key in the issue title bar. Keep native drag regions, close, minimize and zoom. Tabs along the bottom of the issue window are the default. Windows opens one per issue. Reuse a matching open document. Keep Properties in a drawer opened on demand. Constrain drawers, menus and sheets to available bounds, using an in-window page when narrow. At larger sizes widen the writing area to a readable measure and let the list keep its own frame.

Restore frames clipped to current displays, workspace, ordered open IDs, selected tab and row, with inaccessible IDs omitted. Do not write document text or credentials to restoration metadata. Keep draft recovery separate. Tab closure, window closure and Quit use the same commit rule. Support native menus, clipboard, input methods, keyboard traversal and VoiceOver through AppKit window ownership and SwiftUI content. A stalled local helper cannot own the UI event loop. Keep drafts and reconcile receipts after restart before resubmitting.

General offers Open issues as Tabs or Windows, Quick capture and Keep window on top. Floating is an explicit per-device preference, off initially. Quick capture is off initially. While enabled and Formola is running, register a changeable system shortcut, Option+Space by default. On contention leave the existing binding intact and offer remapping. No keystroke monitor. Keep the native shell reachable with no windows, expose Quit and the setting, and release registration on disable or full quit. Show a compact capture window over the current app and restore prior focus on dismissal. Use the same single workspace writer on commit. Do not keep a helper or network connection awake for the shortcut.

## UX-04 D · Browser and phone

Only the web uses a split view. Above 56 rem give the grouped list and document independently scrollable regions with a visible divider, named headings and skip links both ways. At 56 rem and below use one pane with Back. At 40 rem and below tapping the row raises a sheet with the same five tools. Keep a title link to open the issue directly. Return opens it from the keyboard. Place secondary text below the title. Pad for touch, safe areas and the software keyboard. Phone means a browser.

Use semantic lists with heading counts, links and buttons. Load bounded cursor batches near the edge and on keyboard traversal, without page controls. Preserve the focused row, anchor, accessible reading order and scroll offset while recycling offscreen content. Offer a nonvirtual reading mode if assistive technology loses context. Announce counts once per settled result, preserve loaded rows on failure and put Retry at the failed boundary. Back closes a sheet first, then restores query, filter, scroll and focus from device state. Keep user content out of history entries and routes.

Use the proposed constant HTTPS route `https://app.formo.la/open#<opaque-workspace-id>/<opaque-issue-id>` for private links. Include no key, name, bearer capability or search. Validate the exact host, path and two canonical opaque IDs. Clear the fragment immediately, suppress referrers, external resources and URL logging. Resolve locally after checking workspace access. Give the same unavailable result for absent and inaccessible targets. Desktop associated links must verify the app and origin. Otherwise stay on the web or accept a pasted link in Open link. Never initiate pairing, a command or a grant from a URL. Warn that link recipients, history and clipboard managers can see identifiers.

Explain browser storage limits and site-data removal before relying on offline work. Keep the local-first browser proof separate from release of enrollment. Require SY-07 evidence including isolated origin and update controls, durable cross-tab writes, eviction recovery, reviewed cryptographic provider, pairing and recovery. Hosted sign-in uses a browser redirect with sign in, waiting for GitHub, signed in and canceled or failed states. Show reachable workspace handles before pairing. Reveal names only after authorization and local decryption.

## UX-05 D · Terminal

Use the same grouped work with a visible focus cursor and separate selection marker. Space selects, exposes the formula line under the row and raises the tool hints. Return opens detail. Keep `/ Find · n New · : Commands · ? Keys` discoverable, wrapping in narrow modes. Present context actions through commands. Use Tab and Shift+Tab between controls, arrows within pickers, Return on the focused action and Escape back. Avoid single-letter confirmations. Preserve Ctrl+C interruption with draft recovery. Treat bracketed paste as text and sanitize control sequences in all rendered content including logs.

Use side by side at 120 columns, stacked at 80 to 119 and single view below 80. Below 40 columns or 12 rows keep the draft and show “Enlarge the terminal to continue.” Restore input mode, cursor and alternate screen on exit, cancellation and recoverable errors. Offer Black, Terminal colors and Follow system. Honor `NO_COLOR`, use explicit labels and fall back to plain output or the CLI for unsupported terminals. Do not depend on a patched font.

| Terminal screen | Path and result |
| --- | --- |
| Commands and keys | `:` opens the combined field, `/` focuses issue results, `?` opens the key sheet. Use `: Filter` for the same scoped choices. |
| Start work and GitHub | `b` previews repository, base and proposed branch or opens setup. `g` shows GitHub's verification site, short-lived device code and expiry, then repository and rules. Keep codes out of history. Show the resulting ref, checkout action and editor mapping. |
| Sync | Open the footer through commands. Show local, pending with count and list, offline with waiting edits, sending and checking, or synced here. `S` requests a run. When paused, offer Sync once and keep pause enabled. Show failures and paused states explicitly. Use the typed pairing alternative and compare six words. |
| Share and Publish | `c` separates private link, local exports, assistant and publishing. `P` enters the published copy review with chosen fields, expiry and a written plaintext warning before submission. Show Update and Unpublish for existing copies. |
| Agent | `r` shows the command, scope, branch and duration. Scroll the safe log, keep Stop reachable and show the result locally. Only authorized progress or outcome comments enter Discussion. Apply the same grant without a second draft PR question. |
| Settings | `,` opens the shared inventory, terminal theme and optional vim motions. Omit Mac window controls. Keep settings reachable in a single column. |

## Keys · normative appendix

Apply printable shortcuts, including shifted characters, only in the focused list when no editor, input method composition, selection of text or modal layer owns the key. Require a selection for object actions. Inside menus digits choose displayed items only. Direct text and native editing commands take precedence. On the web allow disabling printable shortcuts. Preserve browser and assistive technology shortcuts, including search in page and refresh. Use a visible search icon even when a browser reserves the shortcut. Cmd means Command, Mod means Command on Mac and Control elsewhere when available. Mac and web letters are unshifted unless Shift is named. Terminal characters are case-sensitive. For “menu” and any action without a dedicated chord, display the field shortcut, exact command and Return. For example, Cmd+K then Due then Return, or `:` then Due then Return. Use the accessible Find button if the browser owns the shortcut. Focus the exact matching command, preserve the selection and require its ordinary authorization. Never execute on partial input.

| Action | Mac | Web | Terminal |
| --- | --- | --- | --- |
| New issue | N or Cmd+N | C | n |
| Find and commands | Cmd+K, also Cmd+F | Mod+K if available | / or : |
| Move, select, open, back | Arrows, Space, Return, Escape | Same | Same, optional j and k to move |
| Status, Priority, Assignee | S, P, A | S, P, A | s, p, a |
| Assign to me, Show done | I, Shift+H | I, Shift+H | menu |
| Due | menu | menu | d |
| Start work, Agent, Share | Cmd+B, Cmd+J, Cmd+Shift+S | B, J, Shift+S | b, r, c |
| Publish, Connect GitHub | menu | menu | P, g |
| Sync now, Settings | Cmd+R, Cmd+comma | menu | S, comma |
| Create from capture or send from comment composer | Cmd+Return in that control only | Focus the action and press Return | Focus the action and press Return |
| Delete, Duplicate | Cmd+Delete, Cmd+D | menu | menu |
| Copy link, Copy branch name | Cmd+Shift+comma, Cmd+Shift+period | menu | menu |
| Copy as Markdown, New from clipboard | Cmd+Shift+M, Cmd+Shift+V outside text | menu | menu |
| Keys | menu | menu | ? |

Return creates directly in a single-line capture. Keep Return for newlines in multiline text. No terminal key for rapid deletion. M check a unique command per effective scope, layout, input mode and platform, including modifier and case. H try a browser conflict, an alternate keyboard layout and composition with a pending save.

## Powers, access and sharing on all three surfaces

UX-01 and UX-07 apply to optional tools too. Installation, workspace configuration, device authorization and acting on one issue are separate choices. Use [extension constraints](extensions.md), [service limits](hosting.md), [sync rules](replication.md) and COPY-02 through COPY-04 for binding conditions and wording. Offer setup only when available. Keep local work possible through denial, timeout, disconnection or a full service.

| Settings | This device | Workspace |
| --- | --- | --- |
| General | Mac window choices, shortcut enablement, terminal theme, glyph and motion preferences | Owner manages name and label colors |
| Powers | GitHub, Agents with command, Plugins with manual installation, Public API integration, all initially off. No plugins installed. | Owner configures Cycles, initially off |
| GitHub | Connect or Disconnect credentials, editor and folder mapping, grants for posts and checks | Owner selects one repository, branch pattern, base and the two PR rules |
| Privacy | Recovery key handling, inspect Devices and Published copies | Owner controls membership, publishing and whether Members may publish, initially off. Manage existing copies even when new ones are disabled. |
| Account | Profile, sign in or out, Join a workspace, Sync, Pause, endpoint and own-server setup | Confirmed display name and avatar in the roster. Owner binds a person to devices. |

Use the same Account panel from sign-in and Settings. The Public API switch controls third-party setup and assistant connections. Ordinary local scripting remains available. Keep device choices, paths, credentials and grants out of sync and exports. No analytics setting or background diagnostics. Disabling a Power stops its future use and offers grant removal. Identify what remains elsewhere. On the web, use a deliberate handoff to an installed, authorized device for host-only tools. Show setup when absent. Re-select the target, check access, preview and authorize there. Never execute a command or forward credentials through a handoff.

### Save location, account and devices

Keep the footer visible. Before a receipt show destination and draft state. After a confirmed local write use “Saved on this Mac”, “Saved in this browser” or “saved on this machine”. Omit sync words until enabled. Open setup or details from the footer or Account > Sync.

1. Review what travels, including conflicting and recoverable deleted versions. Use the full SY-07 and COPY-02 access list including network and account metadata, roles, sizes and timing, the web delivery risk, publishing and GitHub disclosures. Never imply local disk encryption.
2. For Hosted by Formola sign in through GitHub, using a device code on Mac and terminal and redirect on web. Review public profile access, including any public email. The hosted service keeps the numeric GitHub ID. Optionally import display name and avatar into the workspace. No private repository permission or workspace key is requested. Allow the own-server path before sign-in with that operator's admission rules.
3. Confirm the actual operator and endpoint. Hosted service is free subject to admission. Show a full-service state and continue locally when closed. Changing destinations requires an explicit new choice.
4. Owner saves and reopens the separate recovery kit including the key, verifies the sealed archive locally and confirms before activation. Explain loss, theft, access prerequisites and recovery only through a retained checkpoint. Show the last confirmed recovery point. Recover to a fresh group and pair again.
5. Offer Add device or Later. Use Invite person for someone new. Join a workspace accepts a single-use QR or typed code. Verify identity independently, bind person and device, compare all six words on both screens and stop without releasing keys on mismatch, expiry or reuse. Enforce eight devices including the Owner. A Member cannot authorize another device.
6. Report activation only after confirmation. Show outstanding transfer separately. Signing out stops sync here. Offer Export and explain that both local and hosted copies remain and the Owner removes the slot separately. Confirm the device name on Remove device and explain that existing copies remain readable there.

After a local change, focus gain, reconnection or Sync now, show the actual transfer state. Open pending count to inspect waiting changes and Try again now within backoff. Offline edits stay here. Offer Pause sync and Resume sync. No idle polling. Synced describes only this device's last verified position, with time. Preserve actionable evidence for capacity, owner waits, removal, verification errors and uncertain receipts.

### Start work and Agent

Connect GitHub separately. Continue with GitHub, select the repository, review branch rules and finish. Display the real permissions including Contents write, wider than branch creation, Pull requests write, Checks read and Metadata read. Separately opt into a comment with key, title, status, priority, assignee and plan progress or a status check with Checks write. Name repository readers and fields for each. Bot actions require a separate installation token from a trusted repository administrator’s issuer under EXT-03. Disconnect any time. No promise that repository rules will ignore a check.

Start work previews the base and generated branch, readers, title disclosure, resulting assignment and In progress change. Offer “Don't ask again” only for the unchanged, authorized scope under EXT-03. On confirmed ref creation show Copy checkout command and Open in editor, which requires a device folder mapping. Report GitHub and local outcomes separately. Formola never pushes code. Show a linked number such as #482 on its row, a pull request card with state, checks, diff size and fetch time in detail, and events in Discussion. The two rules start on. On observation, link the matching pull request, move to In review on open and Done on final merge as EXT-03 permits. Attribute it through the observer, offer Undo and respect manual changes.

Agent on an issue or sentence previews the configured command, device, exact issue scope, granted fields, own branch, duration up to 30 minutes and proposed operations. Explain the command controls onward transfers and may use OS access including files, network and Git credentials. A line-only input includes that span plus previewed identifiers and branch. Offer a key-only branch suffix. For a whole issue the person may grant read of this issue and plan, progress comments, draft pull request and In review up front. No second prompt within that grant. Require individual approval for proposed title, description or plan edits. Never infer permission to merge or act elsewhere. Keep Stop visible with a live safe log and show the final outcome locally. Only granted comments, including any final progress report, enter Discussion. Distinguish cancellation requested from confirmed termination.

### Share

- Workspace link offers Copy link for existing members under UX-04.
- Separate readable local outputs. Copy as Markdown includes title, description and plan. Copy for AI adds branch, pull request and history. Preview actual fields and warn about clipboard readers. Export as image previews a local card and destination under [BR-03](brand.md). No model or publisher is contacted by these actions.
- Connect an assistant presents the local command `formola assistant --stdio`, scoped read and one approval per proposed edit. Keep it apart from the longer Agent grant. Public API points to the local library, CLI and stdio contract.
- Publish a read-only copy requires fresh policy and authorization. When disallowed, disable new publication and give the reason. Show the operator, a red written warning that anyone with the link can read the unencrypted copy, field choices, exact page and image preview and expiry of 1, 7 (default) or 30 days or explicitly none. Show retention limits before submission. Reveal the link only on confirmation. Edits stay private until Update with review. Provide Update and Unpublish in Published copies, check uncertain receipts and explain external copies can remain. The public page has an abuse path. Open-count badges need their own decision.

## UX-02 D · Fit the window

Dark is the reference appearance. The [profile decisions](decisions.md) specialize UI-05. Use flat `#000000` floor and wells, `#0a0a0a` panels and `#141414` raised content. Allow 7 to 18 px radii by scale for controls, menus and real containers. A nested card may group a PR or conflict with its actions. Avoid decorative card grids, blur, surface gradients, texture and grain. Reserve the fading divider for the site under BR-02. Do not rely on the fade for separation.

P · Use 4 px within icon groups, 8 px between controls, 12 px section padding and 16 px window insets, scaling with text. Use 13 px Inter for interface text, 12.5 to 13 for rows and 11 to 11.5 for metadata. Use Geist Mono for keys, IDs and formula, Instrument Serif for the wordmark and site equation. See [font evidence](research/interfaces.md) for the missing sign and fallback. Use logical pt on Mac and rem on web with these reference values at a 16 px browser default. Respect larger system text and zoom. Rows start at 32 px and grow with content. Maintain at least 24 × 24 logical targets with 44 × 44 for touch. Use 16 px line icons above toolbar labels. Every icon-only button has an accessible name and a tooltip on focus and hover. Keep actions discoverable on touch without hover.

Selection lifts to raised fill with a lit top edge and 1 px ring. Add an independent 2 px light focus outline offset 2 px, including in selected rows. Leave room so scrollports cannot crop it. Show selection in the accessibility tree. Separate controls by geometry and label even in forced colors. Use a dark inner edge on the white action for focus against white.

### Color and mark tokens

P where exact values are missing. Body `#ededed`, secondary `#c1c1c1`, quiet readable text and ring `#858585`, top edge `#c1c1c1`, focus and primary fill `#ffffff` with black button text. Use agent `#a5b4fc` only for that state. Reserve other chroma for status, urgency, disclosure warnings and named semantic label dots. The palette map supplies label tokens, never arbitrary row fill. Use opaque text including Done. [Measured contrasts](research/interfaces.md) rule out the darker grays for information. Retest the rendered pairs, including terminal themes. Use platform colors and visible text if the palette cannot apply.

| Status | Rounded square, bottom fill | Terminal | ASCII | P color |
| --- | --- | --- | --- | --- |
| Backlog | Dashed outline | ⬚ | `[.]` | `#929292` |
| Todo | Empty outline | □ | `[ ]` | `#c1c1c1` |
| In progress | Half | ⬓ | `[-]` | `#eabf60` |
| In review | Three quarters | ▣ | `[=]` | `#7dc6f7` |
| Done | Full with check | ■ | `[x]` | `#72d69d` |
| Canceled | Cross | × | `[c]` | `#bdbdbd` |

Use an increasing count of small bars for Low, Medium and High, a red `#ff8484` square with a black ! for Urgent, and no mark for none. In plain mode use one through three vertical strokes or `[!]`. Supply text labels and an explicit ASCII choice for missing, ambiguous or wide glyphs. Change all marks as one vocabulary, including examples, without changing state names. Check normal text at 4.5 to 1 and meaningful non-text boundaries at 3 to 1. The light app icon does not imply an approved light interface.

### Motion tokens

The supplied audit reports twelve timings without reproducing the table. Only the two-second working pulse is given for product motion. The other names and durations below are **P**, a testable allocation pending direct comparison with the motion board. Do not claim frame parity. Play each one-shot transition once per change in under a second. Avoid idle decoration. Apply the still immediately for reduced motion, terminal redraws and while typing except for text and necessary editing feedback. Do not delay input, focus, receipts or announcements for transitions.

| Token | Trigger and duration | Still |
| --- | --- | --- |
| selection | Select or clear, 100 ms edge change | Final ring and selected state |
| tools | Toolbar enters or leaves, 160 ms | Tools present or absent |
| capture | Open inline capture, 120 ms | Focused title |
| picker | Open a menu, 100 ms | Final list and highlighted choice |
| drawer | Toggle Properties, 180 ms | Final pane with heading |
| sheet | Show choices or dismiss, 200 ms | Final sheet or restored control |
| status | Fill changes, 160 ms | New mark and name |
| regroup | Move a row, 180 ms | Final group and restored focus |
| feedback | Toast appears, 120 ms | Message with optional action |
| conflict | Alternatives appear, 140 ms | Named alternatives beside field |
| transfer | Sync phase changes, 120 ms | Text and waiting count |
| agent | Pulse dot while observed working, 2,000 ms per cycle | Fixed agent dot and Working text |

Stop continuous work indicators on completion, failure, cancellation, lost evidence, hidden or minimized window, or a request for still motion. Do not queue a replay. Offer a persistent motion-off choice. Verify zero idle redraws under PERF-03. Marketing motion has separate [brand limits](brand.md).

## UX-06 B · Isolate examples and verify

Use **Core**, eight issues, seven open and one Done, five people. COR-128 “Sync conflicts when editing offline on two devices” is In progress, Urgent, assigned to ME and due 2026-12-18. The open pull request #482 in `formola/desktop` predates a manual status override. Treat that date as a fixture clock. Use simulated repository data and no grants. Exercise a real connection only in a separate authorized test repository. Keep Community hall with seven issues for long titles, Arabic, mixed direction and nontechnical terms.

Development previews are visibly marked and absent from live operations. First run can offer “Start with a sample workspace. 8 sample issues to try things on. Delete them any time.” Only explicit selection creates a separate removable workspace owned by the person. Keep Sample visible on every surface. Block sync and publication until an explicit rename out of sample mode. Strip simulated external bindings on conversion. Never reuse simulated identities, credentials or repository association as authorization. Require fresh setup for external effects.

### Acceptance evidence F

Record build, OS, viewport, font scale, theme, input path, screen reader, fixture, expected and observed local state, receipts, timing and recovery. Use synthetic data only. Run actual actions and independent state checks alongside images. The earlier static comparison verifies none of these requirements.

| Scope | M and H evidence before release |
| --- | --- |
| UX-01 and UX-07 | M test the four menus, five tools, search cancellation, command parity, all statuses, group counts during changes, caret and focus after reorder, stale saves, multi-target failure and grouped Undo. H exercise capture to recovery, approval, disconnection, conflicts, retention and every COPY-02 failure. Verify whose data left, who received it and what remains. |
| UX-02 | M measure colors, targets, type fallback, focus clipping, all motion timings, typing stillness and idle redraw. H inspect monochrome, high contrast, larger text, reduced motion and mixed direction. Require a separately reviewed light design before offering it. |
| UX-03 | 380 × 680 and 720 × 640 pt defaults, 640 × 480, 900 × 600 and 1440 × 900 pt available frames and each supported minimum. M restore tabs, windows and selection after display changes. H native menus, clipboard, VoiceOver, Japanese composition, Arabic selection, hotkey collision, windowless capture, cold launch, minimized idle and helper failure. |
| UX-04 | 320, 390, 640, 641, 768, 896, 897, 1280 and 1600 CSS px. M test scrolling, counts, routing, Back, keyboard, eviction, forced colors, zoom to 200% and both OS appearance preferences. H real phone, screen reader, focus and pairing. Check dark appearance remains readable under light OS preference. |
| UX-05 | 39 × 11, 40 × 12, 80 × 24 and 120 × 40. M assert TestBackend cells, paste, keyboard repeat, idle, interrupted grants, colors and restoration through a pseudo-terminal. H real emulator, missing glyphs, wide text, resize, draft recovery and all optional flows. |
| UX-06 | M assert clean startup, isolation, removal, rename gate, no external traffic in sample or preview and correct fixture counts. H repeat tasks with both fixtures and the [large dataset](budgets.md). |

Include offline start after setup, fresh launch, overlong paste, read-only storage and restart between request and acknowledgment. Track missed actions, time to first correct result, focus losses and recovery. Reopen a layout decision if repeated observations show people lose context. Block release for data loss, inaccessible actions, accidental disclosure or false success regardless of speed.
