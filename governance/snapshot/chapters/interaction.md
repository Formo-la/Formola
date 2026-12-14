# Make state inspectable

| ID | Requirement and reason | Acceptance |
| --- | --- | --- |
| UI-01 B | Give every pixel a task. Define a type scale, spacing, hierarchy, focus and state tokens. Spend density on comparable information. Decoration competes with the next action. | H identifies primary task and removes each nonfunctional element. M checks tokens and responsive overflow. |
| UI-02 B | Preserve semantics, keyboard access, contrast, visible focus, readable text, reduced motion and equivalent controls. Color and pointer access alone exclude people. | M runs accessibility and focus checks per state. H uses keyboard, zoom, assistive output, translation and platform controls. |
| UI-03 B | Bind indicators to observed conditions. Keep input through failure. Give every interruption a clear exit, safe next action and focus return. | M injects each state and checks reachable recovery. H compares visible promises with durability and permissions. |
| UI-04 B | Compare directions with the same fixtures and tasks. Keep preview data visibly separate and out of live operations. Static pictures cannot prove behavior. | M checks fixture isolation, screenshots and real actions separately. H reviews density and completion across contexts. |
| AI-01 B | Separate a proposal from permission, execution, result and verification. Explain scope, destination and irreversible effects before delegation. | M rejects expired or expanded grants and checks item-level history. H can identify the actor, fields and destination. |
| AI-02 B | Make correction, stop, retry, partial results and recovery predictable. Interruption can leave durable changes. | M interrupts before and after commit and verifies retries. H identifies exactly what remains changed. |
| AI-03 B | Keep optional assistance contextual. Describe missing facts, assumptions and conflicting evidence. Avoid invented confidence and memory. | H completes the primary flow without a model, checks disclosure and traces a correction to its actual scope. |

## Compose the surface

Use compact spacing and readable type. Respect platform conventions for selection, composition, menus, clipboard, navigation and windows. Reveal less frequent actions in a predictable menu or searchable command list. Avoid repeated prompts, duplicate instructions, decorative eyebrows, empty taglines and stack slogans.

Exclude purple, gradients, glowing blobs, glass blur, rounded or nested cards, notched tabs and grids of indistinguishable cards. Avoid defaulting to cream paper, editorial serif or terracotta. Choose the palette and type for this task. Omit decorative emoji in controls, headings and bullets. Use motion only to explain activity, a state or an interaction. Provide a reduced-motion equivalent.

Use native controls and landmarks where available. Give controls accessible names and state. Preserve logical focus order and announce meaningful changes once. Keep focus visible and unobscured. A modal constrains focus while open, explains pending work, offers dismissal or a safe background route and restores focus on exit. Never strand someone behind an overlay.

Target WCAG 2.2 AA on the web. Review normal text at 4.5:1, large text at 3:1, necessary control boundaries and states at 3:1, pointer targets at least 24 by 24 CSS pixels or documented valid exceptions. Prefer larger touch targets. Test reflow at 320 CSS pixels. Use host equivalents outside the browser. See [evidence](sources.md).

## Match state to actions

| Actual state | Example language | Available action and recovery |
| --- | --- | --- |
| Empty or filtered | "No entries yet" or "No matches" | Add or clear the filter respectively |
| Reading | "Opening entries" | Cancel if supported. Retain earlier results labeled as earlier. |
| Durable locally | "Saved here" | Continue. Name the device or storage context if ambiguous. |
| Unsent | "Waiting to send" | Inspect pending items or send when authorized |
| Disconnected | "Connection lost. Edits stay here." | Reconnect. Use only if local edits are durable. |
| Read-only | "Opened for reading" | Copy or open a writable location |
| Permission-limited | "You can edit titles. Sharing needs approval." | Continue editing or request access |
| Conflict | "Two titles need review" | Compare versions and confirm the chosen value |
| Partial | "Saved 4 of 6. Two need review." | Inspect remaining items. Retry only safe ones. |
| Failed | "Could not save. Your draft is open." | Keep the draft, copy or retry after fixing the cause |

Do not infer connectivity from idle time. Show determinate progress only with a trustworthy denominator. Avoid fabricated percentages, decorative live badges and idle spinners. Errors name the affected action and known consequence without guessing cause or assigning blame.

## Delegate a change

Use a lifecycle with transitions grounded in facts. Suggested means a diff exists. Authorized binds the principal, target set, operations, fields, destination and duration. Queued means accepted for execution. Running means a worker began. Changed means an effect committed. Verified means a named check observed the result. Failed, stopped and uncertain outcomes preserve prior receipts. Repeat the grant check at execution. A wider scope needs a new decision.

| Scenario | Required behavior | Review prompt |
| --- | --- | --- |
| A person narrows a proposed batch | Replace the active selection, show the smaller diff and invalidate an incompatible grant. Do not infer a saved preference. | Can a stale confirmation touch excluded items? |
| Stop arrives after two commits | Stop scheduling, reconcile the in-flight item and show committed, pending and uncertain outcomes separately. | Can the person inspect each changed value? |
| A response is lost | Check receipt or current state before a safe retry. Offer compensation only for reversible, still-current fields. | Does a sent message remain sent? |
| A local helper requests remote processing | Identify the recipient and exact content leaving the device. Offer local continuation and honor refusal. | Is the transfer absent after denial? |
| Two sources disagree | Name both observations and the missing fact that would settle them. Limit claims to verified fields. | Can the person correct the task without starting over? |

## Inspect the result

Capture empty, dense, focused, loading, offline, narrow, error and conflict states at 1280 and 390 CSS pixels plus breakpoint neighbors. Add project window and terminal sizes. Check zoom, direction, long strings, composing input, reduced motion and high contrast. Record build, environment and synthetic fixture. Separately operate the controls, test interruptions, return focus and verify persisted state on reopen. Retain failures and retests.

A reviewer answers four questions with evidence. Can someone locate the action without instruction? Can they complete it without a pointer? Can they tell where the result went? Can they recover with their work intact? Block a misleading state, inaccessible critical action or undisclosed transfer regardless of visual quality.
