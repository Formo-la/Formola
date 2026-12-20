# Trace the correction

Use this register with the [Genesis record](genesis.md), [decision log](decisions.md), [work packages](work.md) and [canvas handoff](handoff.md). The source is the approved final correction, Part II, dated to the 15 December 2026 canvas. Section 4 supplies 96 discrepancy IDs, section 5 supplies 20 technical proposals and section 6 supplies six generic corrections. The 45 section 8 rows live in CAN-01. The IDs here refer to the audit. For example, F-01 in the first column is a GitHub discrepancy. F-01 in the rule column is the product scope rule.

Each row records a specification decision applied or retained in this edition. The corresponding source row establishes intent. The linked rule and its evidence establish the selected mechanism and limits. BIB rows target the upstream Bible at the adopted revision, linked through its exact offline copy. Other rows target Formola. The last column assigns future acceptance to a package. No entry implies that a product test passed. Canvas changes are pending throughout, including where a binding rule already covers the case.

The [foundation amendment](foundation.md) extends these dispositions. Keep all original IDs and review the linked decisions under the current profile.

## Read the evidence

- Model decisions use [allocation and data research](research/model.md), [storage, URL and platform evidence](research/platform.md) and [Core vectors](fixtures.md). Reuse and positioning use [ENG-01 and ENG-02](research/engines.md).
- Device and service decisions use [replication evidence](research/replication.md), [provider research and arithmetic](hosting.md) and [GitHub, process and MCP evidence](research/powers.md).
- Visual, interaction and publication decisions use [SUR-01 to SUR-04](research/interfaces.md), [public claims](claims.md), [shared source dispositions](../../governance/snapshot/chapters/sources.md) and [release rationale](../../governance/snapshot/CHANGES.md).

The audit principles are cross-checks. P1 to P5 map to D-01 through D-06 and UI-06 to UI-07. P6 to P9 map to E-01, A-02, I-02 and COPY-01. P10 and P11 map to C-01, B-06 and M-08. P12 to P15 map to N-01, M-01, M-07 and O-01. P16 to P18 map to J-01, G-02 and O-02.

## A · Audience

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| A-01 | [F-01](README.md) | Software builders get title-first tracking and optional repository work. | W5 · Complete capture offline, then priority, branch, review, merge and sync. |
| A-02 | [EXT-01](extensions.md) | Four Powers start off. Cycles is a planning setting. | W10 · Remove each Power without changing issue content or disabling local CLI use. |
| A-03 | [F-02](README.md) | Use the five-part product map and selection positioning as a hypothesis under ENG-02. | W11 · Trace each destination to a demonstrable task or withhold the link. |
| A-04 | [CLM-01](claims.md) | The site and two images are targets requiring independent release authority. | W11 · Reject a download or installation claim without an available tested artifact. |

## B · Issue model

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| B-01 | [DATA-02](storage.md) | Six values, Todo default. Open is a filter. | W1 · Migrate open to todo and done to done. Compare API, CLI and all six group counts. |
| B-02 | [DATA-02](storage.md) | Priority defaults to none. Show only High and Urgent on rows. | W1 · Round-trip five values and isolate COR-128 via Urgent. |
| B-03 | [DATA-08](storage.md) | Bind one assignee to a person, independently of account and device count. | W8 · Pair a second device to ME and return both Mine rows once each. |
| B-04 | [DATA-02](storage.md) | Use calendar dates and near or late cues. | W5 · Keep the date across zones. Test Tomorrow and 2 days late on Core. |
| B-05 | [DATA-08](storage.md) | Number optional cycles from an owner anchor. Default off and 14 days. | W2 · Move an issue to Cycle 1, disable and restore dates without changing status. |
| B-06 | [DATA-02](storage.md) | Place each child by parent and rank. Project a forest. | W1 · Race reorders and a cycle, preserve alternatives and show one of three done in Core. |
| B-07 | [DATA-02](storage.md) | Union comment creation, keep author edits, replies, mentions, +1 and attributed events. | W3 · Replay duplicate reactions and concurrent replies. Keep a deleted parent placeholder. |
| B-08 | [DATA-08](storage.md) | Owner palette maps labels to tokens. | W2 · Update one token across rows, export and reimport. Read the label in monochrome. |
| B-09 | [DATA-06](storage.md) | Display immutable scoped keys alongside canonical UUIDs. | W2 · First fresh Core key COR-1, stable on rename. Resolve a key after offline creation. |

## C · Windows and navigation

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| C-01 | [UX-03](design.md) | Separate small Mac windows or tabs. Split only on wide web. | W5 · Compare 380 × 680 and 720 × 640 pt with restored focus. |
| C-02 | [UX-03](design.md) | Custom wordmark or issue key title area retains system controls. | W5 · Move, resize, close and enter workspace navigation by keyboard and assistive input. |
| C-03 | [ARC-04](architecture.md) | Keep mode, shortcut and always-on-top local. Resident app owns optional Quick capture. | W5 · Remap a collision. Commit with no prior window and reap the helper. |
| C-04 | [UX-07](design.md) | Open one search and command field from Find. | W5 · Use Cmd+K to choose an issue or execute a scoped action and restore focus. |
| C-05 | [API-06](contract.md) | Ordered status groups and filtered snapshot counts. | W3 · Compare paged Mine totals with full scan. Reveal Done and filter Canceled separately. |
| C-06 | [UX-07](design.md) | Four context menus. Multi-change gives one conditional Undo entry. | W5 · Right-click an unselected row and race one inverse. Identify all unaffected items. |

## D · Selection and commands

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| D-01 | [UX-07](design.md) | Selection reveals one fixed toolbar. | W5 · Focus alone shows no selection. Escape dismisses top layer then tools. |
| D-02 | [UX-07](design.md) | Keep Status, Priority, Start work, Agent, Share in order. | W7 · Compare desktop, phone and terminal. Off actions lead to setup without effects. |
| D-03 | [F-01](README.md) | Allow one quiet dismissible connection strip. | W5 · Dismiss via keyboard, reopen the list and verify no obstruction or repeated prompt. |
| D-04 | [UX-07](design.md) | Use the normative platform shortcut appendix. | W5 · Compare menus and bindings per scope. Prevent command firing during text composition. |
| D-05 | [UX-07](design.md) | Combine command and issue discovery. | W4 · Start from terminal find and command modes. Verify both retain current scope. |
| D-06 | [UX-07](design.md) | Prefer contextual feedback and Undo, reserve sheets for choices and protect external effects. | W5 · Test menu overlap, keyboard return, expiry and refusal before disclosure. |

## E · Capture and recovery

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| E-01 | [UX-01](design.md) | Inline title capture and optional global chips. | W5 · Press Enter with no account or metadata. Explain where a filtered-out result went. |
| E-02 | [DATA-09](storage.md) | Autosave valid changes at pause, blur, commit or close. | W2 · Inject composition, double blur, Escape and quota failure. Retain the last durable boundary. |
| E-03 | [COPY-01](language.md) | Set status replaces the binary action. | W4 · Choose Done, locate it again and use the status menu to reactivate. |
| E-04 | [DATA-07](storage.md) | Trash the observed tree and Discussion. Undo within retention. | W8 · Verify 30-day minimum, owner-cut eligibility and stale replay without resurrection. |
| E-05 | [COPY-02](language.md) | Distinguish empty workspace from filtered empty. | W5 · Offer capture or Clear filter respectively. Never show a miss mid-scan. |

## F · GitHub

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| F-01 | [EXT-03](extensions.md) | Start work creates a remote ref on the device, assigns and sets In progress conditionally. | W10 · Verify base, scope, branch collision, declined disclosure and lost response. |
| F-02 | [EXT-03](extensions.md) | Observed opens and last merges may change status. Later manual intent wins. | W10 · Replay on two devices and verify one logical transition. Repeat #482 after override. |
| F-03 | [EXT-03](extensions.md) | Show PR chip, card, checks, diff and Discussion entry. | W10 · Change head while paging. Mark stale and avoid reusing previous checks. |
| F-04 | [EXT-03](extensions.md) | Separate repository app authorization from hosted identity. | W10 · Verify actual permissions, repository ID, rate limits and token removal. |
| F-05 | [EXT-03](extensions.md) | Optional bot comment and check need independent authority. Badge is HOST-09 publication. | W10 · Deny without issuer. Check exact outbound fields, deduplication, withdrawal and branch protection caveat. |
| F-06 | [EXT-03](extensions.md) | Offer safe checkout copy and explicit editor launch. | W10 · Test invalid refs and absent editor. No automatic checkout, shell evaluation or push. |

## G · Tools and interfaces

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| G-01 | [EXT-02](extensions.md) | Launch a configured local tool on an issue or selection, using a separate branch. | W10 · Observe log, Stop and 30-minute ceiling. Reconcile effects after interruption. |
| G-02 | [EXT-02](extensions.md) | Disclose command, execution location, ambient rights and unknown onward use. | W10 · Replace executable or arguments and reject the old grant. |
| G-03 | [API-05](contract.md) | One explicit grant lists mediated operations. Further effects need new authority. | W10 · Allow the approved draft once, deny expanded scope and verify actual head and result. |
| G-04 | [EXT-01](extensions.md) | Local assistant bridge replaces the hosted reading URL. | W10 · Reject wider reads. Review proposed edits individually. No public listener. MA-03 is a separate private route. |
| G-05 | [EXT-01](extensions.md) | Plugins start absent and require explicit install and grant. | W10 · Disable and remove plugin. Check that existing issues still open. |
| G-06 | [API-05](contract.md) | Public API uses the local v2 contract under API-01 and API-04 with separate opt-in exposure. | W3 · Compare embedded and pipe consumers. W10 · Verify [MA-01 to MA-04](access.md) without forwarding a privileged client. |
| G-07 | [DATA-04](storage.md) | Define Markdown and AI clipboard projections as explicit exports. | W3 · Compare included fields and verify secrets, private URLs and unchosen records stay out. |

## H · Accounts and sync

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| H-01 | [HOST-07](hosting.md) | GitHub identifies hosted accounts. Discovery grants no workspace key. | W12 · Sign in without pairing. Verify no readable issue or private repository grant. |
| H-02 | [SY-01](replication.md) | Six-step setup includes disclosure, endpoint and confirmed recovery kit. | W8 · Cancel at each screen. Own-server choice bypasses GitHub. No premature success. |
| H-03 | [SY-06](replication.md) | QR and typed invitation pin a device channel. Compare all six words on both screens. | W8 · Fail mismatch, replay, timeout and substituted person or endpoint. |
| H-04 | [SY-06](replication.md) | Recover a retained authenticated checkpoint, with explicit tail and rollback limits. | W8 · Lose all devices. Refuse a stale generation below a trusted receipt. Restore as a fresh group. |
| H-05 | [HOST-02](hosting.md) | Keep the relay portable and independently installable. | W9 · Use one byte corpus on SQLite self-host and provider adapter, including rejected requests. |
| H-06 | [SY-01](replication.md) | Run on events, with bounded coalescing, pause and manual override. | W8 · Reconnect through quota pressure and verify zero periodic idle calls. |
| H-07 | [SY-07](replication.md) | Browser enrollment is specified behind delivery, custody and pairing gates. | W7 · Refuse unsafe upgrades, lost storage or missing proof. Test real phone browsers. |
| H-08 | [SY-03](replication.md) | Ordinary groups have eight devices including the owner. The separate Team16 trial allows sixteen. Removal protects future epochs. | W8 · Reject a ninth or seventeenth as applicable. Remove a member without promising deletion of old copies. |
| H-09 | [SY-01](replication.md) | Device sign-out stops sync and preserves local issues. | W12 · Sign out offline. Show unresolved revocation, retained slot and fresh linking requirements. |

## I · Conflicts and state

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| I-01 | [SY-02](replication.md) | Merge independent fields and display marked provisional alternatives. | W8 · Edit the date through a title conflict. A stale resolution must preserve a third edit. |
| I-02 | [COPY-02](language.md) | Name the actual Mac, machine or browser after commit. | W5 · Abort storage and verify no saved message on any surface. |
| I-03 | [UX-04](design.md) | Location footer opens sync even in local use. | W7 · Distinguish browser persistence from synchronization without saying sync is off. |
| I-04 | [COPY-02](language.md) | Limit Synced to this device and observed head. | W8 · Hold a second device offline. Never report peer delivery. |
| I-05 | [COPY-02](language.md) | Show queue counts, waiting edits and inspection. | W8 · Lose a receipt and reconcile. Keep unconfirmed changes visible. |
| I-06 | [COPY-02](language.md) | Retain ten failure and recovery cases missing from the boards. | W11 · Inject each using the S8-G matrix and verify retained work and next action. |

## J · Sharing

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| J-01 | [HOST-08](hosting.md) | Read-only publication exposes selected plaintext outside sync. | W13 · Inspect all expiry choices, update, unpublish, abuse path, retention and stale restores. |
| J-02 | [UX-04](design.md) | Private link resolves opaque IDs locally without conferring access. | W7 · Open without membership. Verify the navigation request contains neither content nor resource IDs. |
| J-03 | [BR-03](brand.md) | Export images locally. Render public previews only from approved fields. | W13 · Omit a field and inspect the image, metadata and page for leakage. |

## K · Browser

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| K-01 | [UX-04](design.md) | Constant private path with opaque fragment replaces readable route. | W7 · Inspect requests, referrers and redirect handling. Show the readable key in-page. |
| K-02 | [API-06](contract.md) | One continuous list uses bounded internal pages. | W7 · Cross an empty continuation, change the view and resume around focus. |
| K-03 | [UX-04](design.md) | Phone taps open the five tools with a path to the document. | W7 · Verify Back, focus return and touch targets at narrow width. |
| K-04 | [COPY-02](language.md) | Keep four sign-in states distinct from enrollment. | W7 · Cancel and replay an expired callback. Signed in still needs pairing. |

## L · Terminal

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| L-01 | [UX-05](design.md) | Use terminal board keys with optional vim navigation. | W4 · Verify case sensitivity, input focus and no destructive single key. |
| L-02 | [UX-05](design.md) | Space selects and exposes formula and tool hints. | W4 · Compare active row, selected target and hints across resize. |
| L-03 | [UX-05](design.md) | Specify Start work, sync states, commands, Publish, Share, Agent and Settings. | W4 · Drive each through a pseudo-terminal with refusal and recovery paths. |
| L-04 | [UX-05](design.md) | Six status marks and priority alternatives preserve text in plain terminals. | W4 · Force missing or wide glyphs. Verify unambiguous ASCII labels and alignment. |
| L-05 | [UX-05](design.md) | Retain narrow fallbacks and add three themes. | W4 · Test 39 × 11 through 120 × 40, draft retention and NO_COLOR. |

## M · Visual system

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| M-01 | [UX-02](design.md) | Dark reference, black floor and flat raised levels. Apply UX-08 and UX-09 for platform mapping, accessibility and reset. | W5 · Compare surfaces in default and increased contrast with no blur or texture. |
| M-02 | [SUR-04](research/interfaces.md) | Ship Inter, Geist Mono and Instrument Serif subject to font rights. | W11 · Audit actual glyph coverage, fallback, notices and compressed totals. |
| M-03 | [UX-02](design.md) | Separate a selected ring from focus. | W5 · Verify keyboard focus remains visible on a selected row in forced colors. |
| M-04 | [UX-02](design.md) | Adopt rounded panels under UI-05 for grouping. | W5 · Check each radius against the token list and identify duplicate nested containers. |
| M-05 | [BR-01](brand.md) | Use serif display type with a distinct thin mark. | W5 · Verify the missing ƒ fallback offline and preserve accessible text. |
| M-06 | [UX-02](design.md) | Replace inaccessible informational grays. | W11 · Recompute contrast on every fill and verify rendered states, including disabled-looking metadata. |
| M-07 | [UX-02](design.md) | Use one state mapping for filled squares, check, cross and priority. | W4 · Identify all six statuses and urgent without color. |
| M-08 | [UX-01](design.md) | Keep one quiet mono formula line for issue state. | W5 · Compare displayed values with Core and access clipped properties by keyboard. |
| M-09 | [UX-02](design.md) | Label toolbar icons, name icon-only actions and show assigned keys. | W5 · Navigate without pointer or hover and compare accessible names with visible text. |
| M-10 | [BR-01](brand.md) | Limit ordered dither to brand objects. | W11 · Inspect crops, type, backgrounds and reduced-motion stills for contamination. |

## N · Motion

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| N-01 | [UX-02](design.md) | Adopt one-shot transitions and twelve motion entries. Missing timings stay provisional. | W5 · Compare approved tokens before visual sign-off. Verify static equivalents and composition. |
| N-02 | [BR-02](brand.md) | Allow interactive site motion and one controlled 10-second walkthrough. | W11 · Stop input, request reduced motion and test replay without an idle loop. |
| N-03 | [PERF-03](budgets.md) | Two-second agent pulse belongs to active work only. | W10 · Interrupt and measure no continuing redraw after exit or lost evidence. |

## O · Site and distribution

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| O-01 | [BR-01](brand.md) | Distinguish app icon, thin mark, wordmark, avatars, favicon and badges. | W11 · Compare dark and light placements and inspect GitHub assets. |
| O-02 | [CLM-01](claims.md) | Require evidence or fallback for every recorded site sentence. | W11 · Match live copy to inventory before release. Hold new claims by default. |
| O-03 | [PERF-01](budgets.md) | Mac, Homebrew, browser and terminal each need distribution proof. | W11 · Verify signing, notarization, checksums, install, upgrade and removal on clean targets. |
| O-04 | [HOST-03](hosting.md) | Keep local use free, show actual terms and closed admission under decision 39. | W9 · Race the last slot and preserve local work without upsell. |

## P · Privacy and roles

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| P-01 | [OBS-01](extensions.md) | Remove usage counts and diagnostic transmission from the initial product. | W10 · Inspect settings, network and queues during errors and revocation. |
| P-02 | [SY-07](replication.md) | Disclose account, network, timing, size, roles, control data and deliberate exits. | W8 · Compare copy to service records, provider logs and GitHub and publishing previews. |
| P-03 | [COPY-02](language.md) | Scope encryption claims to verified sync. | W11 · No encryption badge in a local-only workspace or on a public copy. |
| P-04 | [DATA-08](storage.md) | Inventory General, Powers, GitHub, Privacy and Account by authority. | W2 · Compare devices. Replicate workspace policy without copying paths, grants or switches. |
| P-05 | [SY-03](replication.md) | Owner and Member are device roles. Owner controls member publication. | W8 · Revoke permission during a publish attempt and verify current service checks. |

## Q · Fixtures and authority

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| Q-01 | [UX-06](design.md) | Use Core with COR-128 and simulated #482. Keep Community hall for regression. | W0 · Recount open, Mine, Urgent, plan and Done after the manual override. |
| Q-02 | [UX-06](design.md) | Offer a labeled, removable sample only by request. | W5 · Rename alone cannot enable sync or publish. Verify removal and no startup injection. |
| Q-03 | [UX-06](design.md) | Retain the wider verification matrix beyond the boards and [gate R](research/comparison.md) on each host. | W11 · Capture all widths, zoom, assistive output, mixed direction and contrast modes. |
| Q-04 | [F-01](README.md) | Record experience authority, edition and decision amendments. | W0 · Verify immutable tag, profile links, pin, coverage and outstanding canvas list. |

## T · Technical implications

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| T-01 | [DATA-06](storage.md) | Replace renewable finite leases with permanent writer serials and disjoint blocks. MD1 to MD3 and allocation probe. | W2 · Test exhaustion without reuse, duplicate serial, fork and restore. Refuse unsafe continuation. |
| T-02 | [EXT-03](extensions.md) | Keep observation on devices, no plaintext relay hook. GH1 to GH9 distinguish user and installation access. | W10 · Verify real scope screens, event IDs, missed pages, app attribution and stale manual baseline. |
| T-03 | [HOST-07](hosting.md) | Use dedicated hosted account and directory service per H8. | W12 · Race link reservations, disconnect during activation and verify idempotent slot repair. |
| T-04 | [SY-07](replication.md) | Delivered code is trusted. WEB1 and RP evidence cannot prove safe browser custody. | W7 · Block enrollment until origin, update, storage eviction, crypto and restore tests pass. |
| T-05 | [SY-06](replication.md) | Use independent checkpoint recipients and pinned signature evidence per RP8 onward. | W8 · Reopen the kit and archive. Check corruption, key rotation and rollback, including missing independent evidence. |
| T-06 | [HOST-08](hosting.md) | Isolate public fields, link ID and policy from ciphertext under PRIV-01. | W13 · Test abuse removal, expiry, cache and provider restore suppression against the declared bounds. |
| T-07 | [EXT-02](extensions.md) | Device broker mediates a scoped grant. Person's tool owns any code push. See Power research. | W10 · Test descendant and credential access separately from broker denial, interrupted draft and verified result. |
| T-08 | [DATA-09](storage.md) | Group related displayed edits without collapsing durable op identity. | W2 · Compare typing, blur and concurrent writer traces. Preserve receipt identity after crash. |
| T-09 | [SY-02](replication.md) | Use observed alternatives and deterministic UUID projection. RX1 challenges deletion. | W8 · Reverse and duplicate deliveries, repair placement cycles and verify consistent counts. |
| T-10 | [HOST-03](hosting.md) | Bound event mix, service calls, rows and storage using H3 to H7. | W9 · Compare provider bills and metering, burst headroom, retry exhaustion and idle traces before rollout. |
| T-11 | [DATA-07](storage.md) | Purge eligible content independently of replay protection at coordinated cuts. | W8 · Check delayed owner, unreliable time, pending restore, permanent marker and retained backup notice. |
| T-12 | [SUR-04](research/interfaces.md) | Count shipped type in every distribution. OFL and font probe inform PERF-01. | W11 · Verify actual licensed files, subsets, missing ƒ handling, notices and route total. |
| T-13 | [ARC-04](architecture.md) | Hold a registered shortcut in the resident app, no idle helper. PL1. | W5 · Test sleep, collision, disable and last-window resource use under PERF-03. |
| T-14 | [UX-04](design.md) | Fixed path plus opaque client fragment under PL2. | W7 · Inspect logs and redirect attempts. Never turn a private reference into a bearer credential. |
| T-15 | [HOST-02](hosting.md) | Same provider-neutral contract across self-host and Cloudflare. See H11. | W9 · Run restore, removal, quota and unsupported-version fixtures without provider bindings. |
| T-16 | [EXT-01](extensions.md) | Local stdio MCP with narrow, revocable proposal access. EXT3 and Power research. | W10 · Test [OpenCode and a second client](research/opencode.md). Change issue scope under an open session. Deny stale writes and verify no hosted token URL. |
| T-17 | [API-06](contract.md) | Transactional status totals plus bounded authorized filtered scans. SDB1. | W3 · Compare a full recomputation on deletion, permission change, stale cursor and restore. |
| T-18 | [DATA-08](storage.md) | Independent person UUID and device leaves. SY-06 governs trusted binding. | W8 · Match two identical display names, revoke one device and preserve attribution. |
| T-19 | [DATA-08](storage.md) | Distinguish owner policy and encrypted workspace records from device-local choices under PRIV-01. | W2 · Reject member policy writes, reconcile owner revisions and scan exports for grants. |
| T-20 | [UX-05](design.md) | Prefer tested cell widths and alternate plain marks per SUR-02. | W4 · Exercise ambiguous width, no color and missing fonts, including Canceled. |

## BIB · Bible release

| Audit | Rule | Decision and evidence | Acceptance owner and check |
| --- | --- | --- | --- |
| BIB-1 | [UI-05](../../governance/snapshot/chapters/interaction.md) | Move categorical exclusions to defaults and document visual decisions. Edition 2 placed them under UI-01. | W5 · Inspect source dispositions and profile tokens. Preserve contrast despite design freedom. |
| BIB-2 | [UI-02](../../governance/snapshot/chapters/interaction.md) | Bind stills, one-shot motion and work indicators to observed evidence under UI-03 too. W3C sources. | W5 · Stop a worker and enable reduced motion mid-transition. Verify still and readable state. |
| BIB-3 | [UI-06](../../governance/snapshot/chapters/interaction.md) | Selection and stable alternate discovery become defaults. CORE-03. | W4 · Test focus, menu parity, visible names, shortcuts and removal on deselection. |
| BIB-4 | [UI-07](../../governance/snapshot/chapters/interaction.md) | One primary action and proportional feedback. CORE-02 overrides prompt reduction. | W5 · Test reversible local change versus one with external notification. Refusal prevents dispatch. |
| BIB-5 | [AI-01](../../governance/snapshot/chapters/interaction.md) | Supplied tool is a destination. PRIV-01 traces independent authority. | W10 · Change the tool, deny stale grants and distinguish broker Stop from process privileges. |
| BIB-6 | [UI-04](../../governance/snapshot/chapters/interaction.md) | Chosen sample is removable user data. Development fixtures stay isolated. | W0 · Compare clean startup with opted-in creation and edited sample removal. |

## Verify the document sequence

Part II section 7 is a dependency order for integration. Research and drafts proceeded independently. Review changes in this order when updating an edition.

| Sequence and document | Applied scope | Evidence and release gate |
| --- | --- | --- |
| 01 · [Data](storage.md) | DATA-01 to DATA-09, identity, placement, Trash, settings and projections | B and T rows. W2 round-trip the extended model. |
| 02 · [Local contract](contract.md) | API-01 to API-06, v2 methods, CLI and alternatives | B and G rows. W3 run independent clients. |
| 03 · [Replication](replication.md) | SY-01 to SY-08, observed fields, control and recovery | H and I rows. W8 verify restore and removal. |
| 04 · [Hosting](hosting.md) | HOST-01 to HOST-09, account, relay, publisher and cost | H and J rows. W9, W12 and W13 verify authority and metering. |
| 05 · [Extensions](extensions.md) | EXT-01 to EXT-03 and OBS-01 | F, G and P rows. W10 verify denied and interrupted effects. |
| 06 · [Design](design.md) | UX-01 to UX-09, surfaces, keys and tokens | C to E and K to N rows. W4, W5 and W7 test input and recovery. |
| 07 · [Words](language.md) | COPY-01 to COPY-04, disclosures and failure states | I and P rows. W11 compare receipts with words. |
| 08 · [Profile](README.md) | F-01 to F-06 and defaults | A rows. W0 verify scope and pin. |
| 09 · [Architecture](architecture.md) | ARC-01 to ARC-06 and trust map | T rows. W5 and W9 inspect processes and service boundaries. |
| 10 · [Budgets](budgets.md) | PERF-01 to PERF-06 | N and O rows. W11 measure each distribution. |
| 11 · [Decisions](decisions.md) | 01 to 27 retained, 28 to 33 added | Q-04. W0 use amended records. |
| 12 · [Briefs](work.md) | W0 to W13, staged dependencies | Q-04. Integration owner checks gate C can run offline. |
| 13 · [Genesis](genesis.md) | Experience authority and original trace | Q-04. W11 compare approved canvas revision. |
| 14 · [Research](research/interfaces.md) | SUR, ENG, PL, MD, RP and Power evidence | T rows. W11 recheck mutable upstream assumptions. |
| 15 · [Brand](brand.md) | BR-01 to BR-03 | M and O rows. W5 and W11 verify placements and audience. |
| 16 · [Claims](claims.md) | CLM-01 and sentence gates | O-02. W11 hold unlisted claims until actual site inventory. |
| 17 · [Study](study.html) | Historical only | C-01 and Q-01. W5 excludes it as current direction. |
| 18 · [Root](../../README.md), [instructions](../../AGENTS.md), [pin](../../governance/README.md) | PIN-02 and Genesis 3.0.0 | BIB rows. W0 rerun offline digest and origin comparison. |

## Finish the canvas

[CAN-01](handoff.md) continues this register in source order. S8-C01 through C18 settle conflicting boards. S8-B01 through B11 retain binding rules and redirect the design, including the joint API and marketing row. S8-G01 through G08 cover absent designs. S8-U01 through U08 record evidence limits. These assignments include the intended copy and tests. Design owners must inspect newer approvals before applying them. No canvas was modified.
