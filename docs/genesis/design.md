# The issue window and its peers

Experience specification for the Mac, browser and terminal. Read with [words and failures](language.md), [stored behavior](storage.md), [shell choices and measurements](research/interfaces.md) and [brand](brand.md). The [layout study](study.html) records the earlier comparison only. The approved experience in the December 15 design, as recorded in the parity audit, replaces that recommendation. Dimensions at unpictured sizes, exact values marked P and tests marked F need verification. M denotes a machine check and H a human review.

## UX-08 B · Belong on the host

Apply [UI-08 and UI-09](../../governance/snapshot/chapters/interaction.md) from the first line of implementation. Keep one product contract and adapt the interaction to the host. The [engine and contract](architecture.md) own the decisions behind each issue. Shells bind actions to that contract, project results into controls and preserve drafts. A different renderer cannot change a transition, give itself permission, silently select a conflict winner or infer a successful save. Compare the same outcome and recovery path, including accessible names and current authority.

The audit governs the five tools, their order, document model and default visual character. UX-02 owns the reference values. Preserve familiar host behavior when a literal treatment interferes with editing, window management, accessibility or safety. Keep the original action reachable. A substitution must be narrow. Record the host and version, collision, replacement, retained meaning, responsible owner, comparison with a conventional control and evidence to repeat on OS, toolkit or token changes. Any change to product meaning requires a separate [decision](decisions.md).

### Map the same task

These are required mappings for the named targets. See [host evidence](research/native.md) for their limits. The [platform scope](architecture.md) controls which are candidates now. None has passed the pre-shell gate R. Use these expectations for both native controls and custom renderers.

| Host and owner | Fit controls, input and appearance | Specific check |
| --- | --- | --- |
| Mac · W5 | Keep UX-03 windows and Command equivalents. Use standard menus, responder chain, spelling, selection, text services, pasteboard, marked text and undo. Prefer platform controls and type in menus, dialogs and system chrome. Observe effective appearance, contrast, text sizing and motion changes per window. | With VoiceOver and keyboard navigation, select the issue and open it. Compose Japanese text, move focus, copy a mixed-direction line and restore the active tab. Mouse selection, range selection and text selection stay distinct. |
| Terminal · W4 | The emulator owns type, zoom, input method, paste and text selection. Use UX-05 keys and stilled states. Keep keyboard Copy and Paste under the emulator's conventions. Never emit a clipboard escape sequence automatically. | Verify a paste containing a newline and command characters cannot invoke an action. Test speech output, wrapping and screen restoration through the actual emulator and multiplexer. Include a usable plain text route. |
| Web · W7 | Prefer native links, buttons, form fields and headings. Protect browser and assistive shortcuts, selection, autofill controls, paste and composition. Read current scheme, contrast, forced colors and reduced motion, including changes while open. Keep user zoom and platform text scaling available. | Use the UX-04 list and Back with keyboard and screen reader. Test focus under recycling, native context menus and clipboard denial. Offer explicit selectable text on denial. Never auto-read clipboard contents. |
| Narrow and touch · W7 | Use available space, zoom and input capabilities. A narrow desktop window still accepts a keyboard. Fit the five actions in the same order in the phone sheet. Keep role names visible without hover. Respect safe areas, keyboard occlusion, hardware keys, scrolling and platform Back. | On iOS Safari with VoiceOver and Android Chromium with TalkBack, edit, rotate, traverse the sheet and return to the same row. Test external keyboard and larger text. A desktop viewport simulation cannot qualify either browser. |
| Windows desktop · future shell owner | Use system caption controls, drag and resize regions, window menu, focus visuals, text scaling independent of display DPI, contrast theme resources and UI Automation. Use Control equivalents where free, Tab between controls, arrows inside a list and the context key or Shift+F10. Honor IME candidates and system clipboard commands. | Before expanding scope, test Narrator, high contrast, multiple monitor scales, keyboard-only menus and composition over a focused field. A Windows terminal result cannot qualify this shell. |
| Linux desktop · future shell owner | Qualify a particular desktop, display backend and toolkit. Respect window manager decorations and button order, platform Control equivalents, focus traversal, preedit, font and animation settings. Honor the desktop appearance portal when available. Keep primary selection and explicit clipboard copy distinct where both exist. | Test Orca through AT-SPI, compositor shortcuts, missing settings, scaling and paste on each claimed backend. Do not infer one desktop's behavior from another or from CLI support. |

Measure actual fit. When all five graphical labels cannot fit, wrap the single toolbar into ordered rows, then use a scrollable action sheet if needed. Wrap terminal hints between complete commands. Use the same logical sequence for reading and keyboard traversal. Distinguish the focus outline, text selection and multi-issue selection. Keep focus and the save location in view. Never shrink text or discard an action to make the geometry match. The [width probe](research/native.md) shows why even a normal list window can need this adaptation.

### Prove parity

Gate R uses the [shared comparison](research/interfaces.md) on each proposed renderer before starting its product shell. Compare with actual host controls and exercise representative failure and denied actions through fakes. Unsupported native integration keeps the affected host pending. Independent domain and store work can continue. A platform-specific widget or a common renderer is replaceable without moving the rules in Rust.

At integration replay the [same local journey](fixtures.md) on each eligible host. Start from defaults, capture, edit, find, select, set priority and status, recover from a stale change and reopen. Repeat with an override, after a live system change and after reset. Inspect the same candidate values, authority, disclosures, final state and recovery. W4, W5 and W7 own mechanical and human evidence under UX-06. W11 requires independent verification on real targets before [claims](claims.md).

## UX-01 D · Start with the work

The resting view is the work. At rest a window shows content and one way to add more. In the list, show the workspace, search icon, visible + for New issue, filters and groups, then the save location. Keep the toolbar away until selection. No permanent sidebar, setup checklist or dashboard. One quiet, dismissible invitation per unconfigured Power is the limit. Offer only GitHub initially, at the foot of the list, never in each row or as a primary action. “Connect GitHub. Link pull requests to issues.” Dismissal persists on this device.

**First run** is one screen. Offer New workspace with one local name field. Also offer Join a workspace, recovery and the explicit sample choice under UX-06. No mandatory account, team roster, repository or cycle. Return directly to the last accessible workspace on subsequent use. The workspace menu leads to switch, create, join, people, Trash, Export, Import, Backup and Settings. Repeat these in Commands. Where supported Backup contains Back up and Restore backup. Explain plaintext scope and destination before export. Preview counts, rejected input and new workspace identity before import. Restore a backup separately and check it before replacing anything. Use DATA-04 for exact contents and limits.

**Capture** starts at the top of the list. In an empty workspace it opens in place of New issue, where the person is looking (decision 47). Focus Title, outline the field while focused, show “Enter to create” and an accessible Create control. Only a title is required. Commit once outside composition. Keep focus and the original text on validation failure. Reveal the created Todo in its group or offer Open in a toast when the current filter excludes it. Quick capture adds optional Status, Priority, Assignee, Due and Label chips. New from clipboard previews plain text under the same bounds. Never read the clipboard on focus.

### Find an issue

Start with All, Mine and Urgent over open work. All always has a tab. Mine and Urgent are starter views a person can take out of the tabs and put back (decision 52). Use [the same query model](views.md) for optional named views. Mine matches the person bound to this device. Group by In progress, In review, Todo, Backlog, in that order, latest change first within each per DATA-02. Show done appends Done. Reach Canceled through an explicit status filter. Allow exact label, status, priority, assignee and cycle filters. If Cycles is on, show the cycle number and dates with Move to cycle available. Default to off, then 14 days from the configured start. No percentage indicators.

Each heading has the matching count at the query snapshot. Use store totals, never the loaded page length. Announce loading, failed reads and changed results separately. Refresh a stale cursor around the focused ID. At exhaustion distinguish an empty workspace (“No issues yet. Write down the first thing that needs doing.” and New issue) from no matches (“No matching issues”, optional “Nothing here. Breathe.” on Mac, then Clear filter). Show access and verification failures in place of misleading empty results.

A row carries a status mark, key and title. Show any set priority, so a change is never invisible (decision 46). Show a due date on open rows only when late, today or within seven days in the local civil calendar. Supply an absolute date alongside relative help. Use initials with full assignee name, your own on a bright disc so your work stands out (decision 46), named labels with palette dots, sub-issue progress and a linked pull request chip when applicable. Let long text wrap on demand. Move secondary fields below the title or into detail before clipping actions. Preserve a complete accessible name. Keep identity by UUID through renaming and key lookup. Clicking the status mark selects the issue and opens Set status beside the mark. The mark's name appears on hover and in the row's accessible name. A click selects at once and a second click opens. The focus ring appears only while the keyboard moves through the list (decision 38).

### Work in the document

Keep a quiet unboxed Geist Mono formula line at the top, for example `ƒ COR-128 · in progress · urgent · ME · Dec 18`. The thin mark opens Properties, the key opens issue actions and each value opens its picker. Provide a keyboard path to every token. Omit empty tokens, add them via Properties. Wrap at separators if needed. Keep the line reachable without obscuring a focused field.

Edit Title and Description in place. No Edit, Save or Cancel buttons. Commit to the local store on blur, Enter in a single line, after a two-second pause or on close. During composition defer until the input method finishes. Coalesce overlapping triggers, retain later typing across acknowledgments and never let an old reply clear a newer draft. Escape restores only the uncommitted field to its last confirmed value. Use Undo for committed changes. Keep controlled close pending if a draft cannot be secured. Never rely on browser unload. Explain the risk of loss on forced exit. Report a saving state before a receipt. On missing acknowledgment check the same request, preserve the text and offer recovery per COPY-02. On a stale revision show both versions for comparison. Human history may group adjacent typing without changing the receipts.

Use Set status for all six choices. Dim and strike Done titles while preserving contrast. Offer Undo. When a row leaves its group, move focus to the next visible row, then the previous, then New issue. Keep an open document anchored to its ID. Sub-issues are independently openable issues with keys and status, listed under SUB-ISSUES (the engine calls this list the plan; the screen never does, decision 48). Offer Add sub-issue, drag to reorder, Move up, Move down and Remove as sub-issue without deleting the child. Show progress as “1 of 3 done” in words, with no bar. More than seven sub-issues show the first five and Show all. A sub-issue with its own sub-issues has an opener that shows its sub-issues in place, level by level, and names their progress (decisions 46 and 47). Discussion interleaves comments, replies, mentions, +1, agent updates and attributable history events. Show +1 as a thumbs up with its count beside it, filled when it is yours, naming who reacted on hover. A +1 is not also a change line. Join adjacent changes by one person into one line that opens to list them, so history never pushes the reply away (decision 38). Include named author, time and reply target. Keep a history-only view. Use the sync disclosure only when it applies.

**Conflicts** stay local to the affected field. Show the deterministic provisional value from SY-02, visibly marked Review conflict everywhere it affects a result. The greatest unsigned operation UUID has no time meaning. Present each candidate with provenance and a one-step choice beside the field. The terminal can show one at a time with the alternate ready to choose. Editing this field resolves the candidates observed at that revision. Retain concurrent alternatives and recheck on commit. Other fields remain editable. Surface competing live and deleted states from Trash too. A synced issue can still need review.

**Trash** includes the affected sub-issues and Discussion. Show the scope and restoration period before Delete, then offer Undo. Trash shows the key, title, deletion date, recovery deadline or retention pending and Restore until actual purge. Commit each confirmed deletion group atomically. Report partial outcomes between groups. Explain the 30-day recovery window and subsequent local maintenance or authorized sync cut under DATA-07. A retained deletion marker protects against stale replicas. Do not imply erasure of exports, posts, public copies or disconnected devices.

## UX-07 D · Power by selection

An object's tools appear when it is selected, in one fixed place and order, and leave when it is deselected. Select a row by click, tap or Space. Open its document by Return, double click or the title link. A focused row alone does not grant a selection. Distinguish selection, keyboard focus and an open document in every representation. Escape closes the top layer first, then clears selection. Restore the invoking control or the nearest surviving row.

Raise one bottom toolbar **Status · Priority · Assign · Start work · Share · More** on Mac under decisions 42 and 46. Status, Priority and Assign show the selected issue's current value. Keep Agent in More while unavailable and preserve its shortcut for an explanation. Preserve the original order including Agent before Share where it works. Keep optional actions discoverable in More, context menus and Commands when unavailable. Promote only usable actions on Mac. Start work offers only the changes that aren't already true. Explain the limits of any local subset. Activation then opens setup with no external effect. State missing permission or unsupported host explicitly. Do not simulate a success. No further slots beyond More.

One search and command field serves every surface. It groups matching rows under Issues and available commands under Do something. Scope results by workspace, selection, access and active layer. Arrows move, Return opens or invokes, Escape dismisses. Drop stale results when the query or context changes. Show the key on each assigned command. It works directly in that scope. For actions without a dedicated chord show the command sequence wherever listed. The command field can invoke them independently of menus.

### Context menus

Target the object under the pointer. Right-click within a selection keeps the set, outside it targets the new object. Provide the same list by keyboard via the platform context action or Actions in the command field. Preserve normal spelling, clipboard and input method menus in text. Show actual local key equivalents, reasons for disabled items and submenus for choices.

| Target | Inventory in order |
| --- | --- |
| One issue | Open, Open in new window where supported, Status, Priority, Start work, Agent, Share, Assignee including Assign to me and Unassigned, Due, Labels, Move to cycle, Properties, Sub-issues, Discussion, History, Copy key, Copy branch name when linked, Duplicate, Delete |
| Several issues | Count, Status, Priority, Assignee, Due, Add label, Remove label, Move to cycle, Delete. Keep the three single-target toolbar slots unavailable with “Select one issue”. |
| Empty list area | New issue, New from clipboard, Find issues, Filter, Clear filter, Show done, Group by, Sort by, Trash, Settings. Offer status grouping or a flat list and latest change first or ascending key by prefix then number. |
| Selected sentence | Create sub-issue, Start a thread, Agent, Copy, then standard editing actions where writable. Quote the selection, retain the source and check its revision before using it. A thread opens a composer. Agent opens a grant. |

Use platform additive and range selection, plus Space toggles, with a visible count. Freeze target IDs and revisions at invocation. Each change stands on its own, with a revision check per issue. Delete targets are whole DATA-07 groups. Collapse overlapping roots into one reviewed scope. “Saved 1 of 2 changes. One needs review.” links to individual results. One grouped Undo attempts only confirmed, still valid inverses and reports any new conflicts. Never imply local Undo retracts a remote ref, command, post or disclosure.

### Feedback

One white primary action per window when a primary action is needed. A foreground sheet takes that role from the parent. Use a bottom toast above the toolbar with at most one action. Move it aside for menus and sheets. Keep it out of the focus path until requested, pause dismissal on focus or hover and retain recovery in history or Trash. Announce changes politely without moving focus. Keep blocking errors persistent with the next action.

Use a sheet for a real choice. Confirm irreversible actions including Remove device and Unpublish. Delete is a narrow UI-07 exception because it affects descendants and other devices and recovery expires. Show the exact count and safe exit. Explicit grants for outbound data and execution remain required. A keyboard shortcut cannot bypass authorization.

## UX-03 D · Mac windows

Use a separate list of 380 × 680 pt and document of 720 × 640 pt as resizable defaults under decision 42. Allow the list down to 380 × 480 pt and document to 720 × 480 pt. A separate issue starts at 640 × 600 pt with a 640 × 460 pt minimum. Trash starts at 460 × 520 pt with a 460 × 360 pt minimum. Test smaller displays and enlarged text before fixing final minima. This allows the list to stay small beside an editor. Put the wordmark in the custom list title area and only the key in the issue title bar. Keep native drag regions, close, minimize and zoom. Tabs along the bottom of the issue window are the default. Windows opens one per issue. Reuse a matching open document. The issue window appears only while an issue is open and closes with its last tab, so one window is the resting state (decision 47). Keep Properties in a drawer opened on demand, its values drawn as Formola rows that open native menus. A sub-issue names its parent above the title, its tab shows the parent key, and the title bar shows the path from the top-level issue. Back returns to the issue shown before (decisions 38 and 47). Show one transient layer at a time: a toast steps aside while a menu is open. Constrain drawers, menus and sheets to available bounds, using an in-window page when narrow.

Restore frames clipped to current displays, workspace, ordered open IDs, selected tab and row, with inaccessible IDs omitted. Do not write document text or credentials to restoration metadata. Keep draft recovery separate. Tab closure, window closure and Quit use the same commit rule. Support native menus, clipboard, input methods, keyboard traversal and VoiceOver through the baseline AppKit and SwiftUI mapping or an equivalent verified at R. A stalled local helper cannot own the UI event loop. Keep drafts and reconcile receipts after restart before resubmitting.

First run supports a new workspace, the sample and [opening a copy](../../apps/mac/README.md#review-branch) under decision 43. Distinguish exports from archives. Describe the new identity before confirmation and keep the source intact. Use native pickers and a scrolling entry screen. An uncertain receipt requires checking registrations before retrying.

General offers Quick capture under decision 36. Tabs are the default for issues. Quick capture is off initially. While enabled and Formola is running, register a changeable system shortcut, Option+Space by default. On contention leave the existing binding intact and offer remapping. No keystroke monitor. Keep the native shell reachable with no windows, expose Quit and the setting, and release registration on disable or full quit. Show a compact capture window over the current app and restore prior focus on dismissal. Use the same single workspace writer on commit. Do not keep a helper or network connection awake for the shortcut.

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
| Find and commands | Cmd+K | Mod+K if available | / finds, ? lists commands |
| New issue | N | N | n |
| Move, select, open, back | Arrows, Space, Return, Escape | Same | Same, optional j and k to move |
| Status, Priority, Assignee, Due | S, P, A, D | S, P, A, D | s, p, a, d |
| Start work, Agent, Share | Cmd+B, Cmd+R, Cmd+L | B, R, L | b, r, l |
| Copy, inside Share | Return | Return | Return |
| Confirm, Cancel | Return, Escape | Return, Escape | Return, Escape |
| Create or send in a text field | Cmd+Return | Cmd+Return | Return |
| Delete | Cmd+Delete | Cmd+Delete | from commands |
| Settings | Cmd+comma | Cmd+comma | comma |
| More | the last toolbar slot, no key | same | ? lists commands |

Decision 36 adopts this table from the approved canvas. Nothing outside it has a key on Mac or web. Publish, Sync and Connect GitHub run from menus and commands.

Return creates directly in a single-line capture. Keep Return for newlines in multiline text. No terminal key for rapid deletion. M check a unique command per effective scope, layout, input mode and platform, including modifier and case. H try a browser conflict, an alternate keyboard layout and composition with a pending save.

## Powers, access and sharing on all three surfaces

UX-01 and UX-07 apply to optional tools too. Installation, workspace configuration, device authorization and acting on one issue are separate choices. Use [extension constraints](extensions.md), [service limits](hosting.md), [sync rules](replication.md) and COPY-02 through COPY-04 for binding conditions and wording. Offer setup only when available. Keep local work possible through denial, timeout, disconnection or a full service.

| Settings | This device | Workspace |
| --- | --- | --- |
| General | Mac window choices, shortcuts and Appearance under UX-09, including terminal theme and glyphs where applicable | Owner manages name and label colors |
| Powers | GitHub, Agents with command, Plugins with manual installation, Public API integration, all initially off. No plugins installed. | Owner configures Cycles, initially off |
| GitHub | Connect or Disconnect credentials, editor and folder mapping, grants for posts and checks | Owner selects one repository, branch pattern, base and the two PR rules |
| Privacy | Recovery key handling, inspect Devices and Published copies | Owner controls membership, publishing and whether Members may publish, initially off. Manage existing copies even when new ones are disabled. |
| Account | First the account, sign in or out. Then Sync with its one choice of a server, Pause, People, Profile and Join a workspace | Confirmed display name and avatar in the roster. Owner binds a person to devices. |

Use the same Account panel from sign-in and Settings. The Public API switch controls third-party setup and assistant connections. Enabling it alone cannot start a listener or grant issue access. Ordinary local scripting remains available. Keep device choices, paths, credentials and grants out of sync and exports. No analytics setting or background diagnostics. Disabling a Power stops its future use and offers grant removal. Identify what remains elsewhere. On the web, use a deliberate handoff to an installed, authorized device for host-only tools. Show setup when absent. Re-select the target, check access, preview and authorize there. Never execute a command or forward credentials through a handoff.

### Save location, account and devices

Keep the footer visible. Before a receipt show destination and draft state. After a confirmed local write use “Saved on this Mac”, “Saved in this browser” or “saved on this machine”. Omit sync words until enabled. Open setup or details from the footer or Account > Sync.

1. Ask where the encrypted copy is kept, on Formola's server or one's own. Review what travels, including conflicting and recoverable deleted versions. Use the full SY-07 and COPY-02 access list including network and account metadata, roles, sizes and timing, the web delivery risk, publishing and GitHub disclosures. Never imply local disk encryption.
2. For Hosted by Formola sign in through GitHub, using a device code on Mac and terminal and redirect on web. Review public profile access, including any public email. The hosted service keeps the numeric GitHub ID. Optionally import display name and avatar into the workspace. No private repository permission or workspace key is requested. Allow the own-server path before sign-in with that operator's admission rules.
3. Confirm the actual operator and endpoint. Show operator, price if any, capacity, retention and exit terms before any commitment. No billable offer is active. Show a full-service state and continue locally when closed. Changing destinations requires an explicit new choice.
4. Owner saves and reopens the separate recovery kit including the key, verifies the sealed archive locally and confirms before activation. Explain loss, theft, access prerequisites and recovery only through a retained checkpoint. Show the last confirmed recovery point. Recover to a fresh group and pair again.
5. Offer Add device or Later. Use Invite person for someone new. Use the [ordinary invitation](replication.md#join-at-different-times), automatic transport, explicit owner review and check access on return. Keep legacy private replies and live verification available separately. For live pairing, verify identity independently, bind person and device, compare all six words on both screens and stop without releasing keys on mismatch, expiry or reuse. Show the negotiated device limit including the Owner. Ordinary groups have eight slots. The independent Team16 trial has sixteen. A Member cannot authorize another device.
6. Report activation only after confirmation. Show outstanding transfer separately. Signing out stops sync here. Offer Export and explain that both local and hosted copies remain and the Owner removes the slot separately. Confirm the device name on Remove device and explain that existing copies remain readable there.

After a local change, focus gain, reconnection or Sync now, show the actual transfer state. Open pending count to inspect waiting changes and Try again now within backoff. Offline edits stay here. Offer Pause sync and Resume sync. No idle polling. Synced describes only this device's last verified position, with time. Preserve actionable evidence for capacity, owner waits, removal, verification errors and uncertain receipts.

### Start work and Agent

Connect GitHub separately. Continue with GitHub, select the repository, review branch rules and finish. Display the real permissions including Contents write, wider than branch creation, Pull requests write, Checks read and Metadata read. Separately opt into a comment with key, title, status, priority, assignee and sub-issue progress or a status check with Checks write. Name repository readers and fields for each. Bot actions require a separate installation token from a trusted repository administrator’s issuer under EXT-03. Disconnect any time. No promise that repository rules will ignore a check.

Start work previews the base and generated branch, readers, title disclosure, resulting assignment and In progress change. Offer “Don't ask again” only for the unchanged, authorized scope under EXT-03. On confirmed ref creation show Copy checkout command and Open in editor, which requires a device folder mapping. Report GitHub and local outcomes separately. Formola never pushes code. Show a linked number such as #482 on its row, a pull request card with state, checks, diff size and fetch time in detail, and events in Discussion. The two rules start on. On observation, link the matching pull request, move to In review on open and Done on final merge as EXT-03 permits. Attribute it through the observer, offer Undo and respect manual changes.

Agent on an issue or sentence previews the configured command, device, exact issue scope, granted fields, own branch, duration up to 30 minutes, proposed operations and [session limits](extensions.md). Explain the command controls onward transfers and may use OS access including files, network and Git credentials. A line-only input includes that span plus previewed identifiers and branch. Offer a key-only branch suffix. For a whole issue the person may grant read of this issue and its sub-issues, progress comments, draft pull request and In review up front. No second prompt within that grant. Require individual approval for proposed title, description or sub-issue edits. Never infer permission to merge or act elsewhere. Keep Stop visible with a live safe log and show the final outcome locally. Only granted comments, including any final progress report, enter Discussion. Distinguish cancellation requested from confirmed termination.

### Machine clients

Keep the UX-07 Agent action for the person's command. Connect an assistant remains a separate Share choice. [Local agent and Online session](access.md) are deliberate machine grants. Require one trusted local controller on the participating device. Always offer the terminal route. An installed shell may also act as controller in Settings > Powers > Public API. Keep setup out of the resting list. Never authorize a remote request through a browser handoff.

Start with an exact read preview. Show the actual recipient, device, plaintext disclosure, fields, expiration and effect limits. Choose progress comments and a status move independently. Require the Online session owner and peer checks before releasing data. Keep Stop and the outcome log available on the trusted device without a GUI. Closing the active controller ends access. Explain what committed or remains unknown and offer local receipt inspection. Never imply an offline request will run on reconnect. Human issue work remains available.

### Share

- Workspace link offers Copy link for existing members under UX-04.
- Separate readable local outputs. Copy as Markdown includes title, description and sub-issues. Copy for AI adds branch, pull request and history. Preview actual fields and warn about clipboard readers. Export as image previews a local card and destination under [BR-03](brand.md). No model or publisher is contacted by these actions.
- Connect an assistant presents the local command `formola assistant --stdio`, scoped read and one approval per proposed edit. Keep it apart from the longer Agent grant. Public API points to the local library, CLI and stdio contract.
- Publish a read-only copy requires fresh policy and authorization. When disallowed, disable new publication and give the reason. Show the operator, a red written warning that anyone with the link can read the unencrypted copy, field choices, exact page and image preview and expiry of 1, 7 (default) or 30 days or explicitly none. Show retention limits before submission. Reveal the link only on confirmation. Edits stay private until Update with review. Provide Update and Unpublish in Published copies, check uncertain receipts and explain external copies can remain. The public page has an abuse path. Open-count badges need their own decision.

## UX-02 D · Fit the window

Dark is the reference appearance. The [profile decisions](decisions.md) specialize UI-05. Use flat `#000000` floor and wells, `#0a0a0a` panels and `#141414` raised content. Allow 7 to 18 px radii by scale for controls, menus and real containers. A nested card may group a PR or conflict with its actions. Avoid decorative card grids, blur, surface gradients, texture and grain. Reserve the fading divider for the site under BR-02. Do not rely on the fade for separation.

P · Use 4 px within icon groups, 8 px between controls, 12 px section padding and 16 px window insets, scaling with text. Use 13 px Inter for interface text, 12.5 to 13 for rows and 11 to 11.5 for metadata. Use Geist Mono for keys, IDs and formula, Instrument Serif for the wordmark and site equation. See [font evidence](research/interfaces.md) for the missing sign and fallback. Use logical pt on Mac and rem on web with these reference values at a 16 px browser default. Respect larger system text and zoom. Rows start at 32 px by default or 28 px in Compact. Both grow with content. Maintain at least 24 × 24 logical targets with 44 × 44 for touch. Use 16 px line icons above toolbar labels. Every icon-only button has an accessible name and a tooltip on focus and hover. Keep actions discoverable on touch without hover.

Selection lifts to raised fill with a lit top edge and 1 px ring. Add an independent 2 px light focus outline offset 2 px, including in selected rows. Leave room so scrollports cannot crop it. Show selection in the accessibility tree. Separate controls by geometry and label even in forced colors. Use a dark inner edge on the white action for focus against white. These reference values yield to accessible host cues under UX-08.

### Color and mark tokens

The quiet text floor applies to the specified dark fills only. Recompute contrast on every adaptation. P where exact values are missing. Body `#ededed`, secondary `#c1c1c1`, quiet readable text and ring `#858585`, top edge `#c1c1c1`, focus and primary fill `#ffffff` with black button text. Use agent `#a5b4fc` only for that state. Reserve other chroma for status, urgency, disclosure warnings and named semantic label dots. The palette map supplies label tokens, never arbitrary row fill. Use opaque text including Done. [Measured contrasts](research/interfaces.md) rule out the darker grays for information. Retest the rendered pairs, including terminal themes. Use platform colors and visible text if the palette cannot apply.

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

The supplied audit reports twelve timings without reproducing the table. Only the two-second working pulse is given for product motion. The other names and durations below are **P**, a testable allocation the owner reviews in development builds. Do not claim frame parity. Anything that moves or changes size uses a spring without a bounce, so it settles and can be sent elsewhere midway. A change of color or opacity in place fades (decision 52). Both live in [the roles](../../contracts/design/roles.json) as `moveMs` and `fadeMs`. Play each one-shot transition once per change in under a second. Avoid idle decoration. Apply the still immediately for reduced motion, terminal redraws and while typing except for text and necessary editing feedback. Do not delay input, focus, receipts or announcements for transitions.

| Token | Trigger and duration | Still |
| --- | --- | --- |
| selection | Select or clear a row, 150 ms fade | Final ring and selected state |
| tabs | The highlight slides to the tab shown, and tabs close or open a gap, 300 ms spring | Final tabs and highlight |
| filters | Chips and the unsaved row enter or leave and the list follows, 300 ms spring | Final line |
| tools | Toolbar enters or leaves, 360 ms spring | Tools present or absent |
| capture | Open inline capture, 300 ms spring | Focused title |
| picker | Open a menu, 300 ms spring | Final list and highlighted choice |
| commands | Open ⌘K, 150 ms fade, and follow its results, 300 ms spring. The rows change at once | Final results |
| drawer | Toggle Properties, 360 ms spring | Final pane with heading |
| sheet | Show choices or dismiss, the system sheet | Final sheet or restored control |
| status | Fill changes, 300 ms spring | New mark and name |
| regroup | Move a row, 360 ms spring | Final group and restored focus |
| reorder | Make room for a dragged sub-issue, 320 ms spring | Final order |
| feedback | Toast appears, 300 ms spring | Message with optional action |
| conflict | Alternatives appear, 300 ms spring | Named alternatives beside field |
| transfer | Sync phase changes, 200 ms fade | Text and waiting count |
| agent | Pulse dot while observed working, 2,000 ms per cycle | Fixed agent dot and Working text |

Stop continuous work indicators on completion, failure, cancellation, lost evidence, hidden or minimized window, or a request for still motion. Do not queue a replay. Offer a persistent motion-off choice. Verify zero idle redraws under PERF-03. Marketing motion has separate [brand limits](brand.md).

## UX-09 D · Set personal appearance

Under UI-10, Settings > General > Appearance holds local choices. The initial experience needs no setup. Once installed or cached, a shell can render from local defaults without a preference file, workspace, account or network. Offer only controls whose effects are supported and testable on that host. Use the same path for Reset appearance. Keep shortcuts, window management, Powers, workspace labels and permissions outside that reset.

### Resolve roles once

[Roles v1](../../contracts/design/roles.json) binds the implemented subset of UX-02 and the approved Mac refinements. The design owner reviews changes with the affected renderer owner. Pairs are opaque sRGB in dark and light appearances. Gaps, type sizes and row heights are logical units (points on macOS). Fade and movement durations are milliseconds. `python3 tools/design.py` regenerates the [Mac binding](../../apps/mac/Sources/FormolaInterface/Design.swift). `python3 tools/check.py` checks drift, defaults and reference contrast. Keep tokens out of the domain, workspace store and wire. Use native controls, fonts, scaling, focus and interaction. A new renderer maps the roles it actually needs and tests its native substitutions.

Label colors are the `labels` family, one pair per palette token the engine accepts in `workspace.update`. The generator rejects a token the contract doesn't name and any color under 3:1 on floor, panel or raised. A label keeps its name beside its dot and never stands in for status.

System appearance and motion, the standard face and standard density apply by default. Explicit local preferences override defaults. A view can override row density while active. Mac maps compact to 28 points and standard to 32. Other hints retain their stored spelling and use standard where unsupported. Accessibility and native target sizes take precedence. Reduce Motion skips transitions. Keep dynamic colors in AppKit and resolve text faces consistently for native editors and SwiftUI. A changed reference needs mapping, fixture and visual review together.

| Role family | Reference binding in UX-02 | Platform transformation |
| --- | --- | --- |
| Surface, panel, raised, well | Flat levels and container radii | Use native chrome, dialog and forced-color surfaces as required. Preserve grouping without shadows. |
| Body, secondary, metadata, key, identity | Text hierarchy, key and mark faces | Scale with host metrics. Use readable system and script fallbacks. Keep identifiers directionally isolated and copy their original text. |
| Spacing, row, target, icon | Layout and hit-area metrics | Convert to host units. Expand to fit the line, focus ring, native controls, locale and input target. Terminal uses cells. |
| Focus, selection, primary | Independent outline, ring and primary treatment | Keep separate focus and selection cues in system colors. Native primary styling may replace white. Never style Delete, Unpublish or Remove device as a harmless default. |
| Status, priority, label, agent, warning, conflict | Named marks, meaningful colors and text | Preserve shape and name. Use native high-contrast mappings or text equivalents. A label dot cannot become a status signal. |
| Transition, observed activity | Motion and still pairs | Choose the still during composition and whenever motion is unavailable or reduced. No decorative substitute. |

### Choose and persist

[DATA-08](storage.md) owns device storage. The version 1 graphical appearance record is a sparse object with integer `v` equal to 1 and only the optional enum fields below. Omission inherits the current default. Write a value only on an explicit choice. Store no resolved colors, OS settings, font paths or workspace IDs.

| Field | Values and default behavior |
| --- | --- |
| `scheme` | Follow the system by default or persist `dark`. On Mac, use native light and dark pairs for `system` and keep sheets, quick capture, text fields and focus indicators consistent. The trial needs contrast, accessibility and recovery verification before release. |
| `density` | `default` or `compact`. Use the UX-02 row values. Compact reduces spare vertical space only. When scale, host controls or touch require more room, retain the choice and explain why rows expand. |
| `motion` | `system` by default or `reduce`. A system reduction always wins. The personal choice can only add stillness. Label the control Reduce motion and report an active host constraint. |
| `face` | `default` uses the reference content typography with host fallback. `system` uses host UI and fixed-width faces. Preserve the identity mark and all text scaling. Never shrink enlarged text back to the reference size. |

Contrast always honors system accessibility. Preserve platform contrast themes, use semantic system colors and ordinary control borders in forced colors, and strengthen legibility where increased contrast is requested. Do not disable browser adjustments or use transparency for information. Test readable text and clear separation under every resolved scheme. Let native controls use a safe system accent. Defer extra contrast palettes, an accent picker, a font catalog and arbitrary styling. They introduce unverified color combinations and failure states. Reconsider a bounded choice only with the design owner, task evidence and the complete safety matrix at R.

For the terminal keep the device controls in UX-05 instead of graphical fields. Use a separate version 1 record with optional theme (Follow system, Black or Terminal colors) and marks (Automatic or Plain). The same validation and recovery rules apply. Follow system is the default. Use the dark mapping if known to be appropriate and supported. Otherwise preserve the emulator's foreground and background. Black is explicit. Terminal colors use the host palette. A nonempty `NO_COLOR` suppresses added color in every mode. Prefer plain marks when width or glyph support is uncertain. Reset restores Follow system and automatic glyph choice, preserving navigation preferences.

### Apply, fail and reset

1. Resolve the current product defaults through the platform mapping. Apply available system preferences, then valid explicit personal choices for discretionary fields. Workspace label tokens describe shared labels only. They cannot override the theme. Apply mandatory accessibility, target size, input, safety and disclosure constraints last. Reject any unsafe combination and fall back by role to accessible host controls and text. Hold the affected mode if a safe equivalent is missing.
2. Re-evaluate on a host signal, window or device change, resume, local setting change or reset. No idle polling. Preserve the active document, focus, caret, marked text, selection, pending write and scroll anchor. Apply required accessibility changes immediately. Defer a discretionary reflow that would end composition. Never turn a redraw into a mutation, confirmation or grant.
3. Validate type, version, names and enums before use. A malformed or unsupported record falls back without rewriting the original. Unknown members, duplicate fields and unrecognized enum values are invalid. With a newer schema, explain that settings need a compatible version and leave writes and reset unavailable for that record. For current-schema invalid values offer an explicit reset. A compatible upgrade preserves explicit choices. A new field changes the schema version. Migrate a changed meaning only by a reviewed version change and reversible conversion.
4. Reset removes supported appearance overrides on this device and re-resolves current defaults. Test restart, other open windows and stale updates. If a write fails, keep any safe preview and say “Appearance changed for this session only.” Offer Retry or Use stored settings. On an uncertain outcome check local storage first. Never report a persisted reset without confirmation. Storage denial, eviction or preference loss cannot block local issue work or weaken authority.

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
| UX-05 | 39 × 11, 40 × 12, 80 × 24 and 120 × 40. M assert rendered cells with the selected test backend, paste, keyboard repeat, idle, interrupted grants, colors and restoration through a pseudo-terminal. H real emulator, missing glyphs, wide text, resize, draft recovery and all optional flows. |
| UX-08 | M compare one action trace per host with the engine fixture and verify an unavailable integration makes no request. H compare the candidate with system editing, focus, commands, copy, screen reader and window behavior. Record and retest each exception. |
| UX-09 | M compare inherited defaults, Compact or terminal plain marks, live OS changes, reset and restart. Include corrupt input, an unknown version, write failure, mixed displays and composition during change. Assert no workspace event or outbound call. H locate Settings by keyboard, distinguish selection from focus and verify the same warning, scope, safe exit and recovery after every change. |
| UX-06 | M assert clean startup, isolation, removal, rename gate, no external traffic in sample or preview and correct fixture counts. H repeat tasks with both fixtures and the [large dataset](budgets.md). |

Include offline start after setup, fresh launch, overlong paste, read-only storage and restart between request and acknowledgment. Track missed actions, time to first correct result, focus losses and recovery. Reopen a layout decision if repeated observations show people lose context. Block release for data loss, inaccessible actions, accidental disclosure or false success regardless of speed.
