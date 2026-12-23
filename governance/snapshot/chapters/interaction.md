# Make state inspectable

| ID | Requirement and reason | Acceptance |
| --- | --- | --- |
| UI-01 B | Give every pixel a task. Define a type scale, spacing, hierarchy, focus and state tokens. Spend density on comparable information. Decoration competes with the next action. | H identifies primary task and removes each nonfunctional element. M checks tokens and responsive overflow. |
| UI-02 B | Preserve semantics, keyboard access, contrast, visible focus, readable text, reduced motion and equivalent controls. Color and pointer access alone exclude people. | M runs accessibility and focus checks per state. H uses keyboard, zoom, assistive output, translation and platform controls. |
| UI-03 B | Bind indicators to observed conditions. Keep input through failure. Give every interruption a clear exit, safe next action and focus return. | M injects each state and checks reachable recovery. H compares visible promises with durability and permissions. |
| UI-04 B | Apply Journey Before Implementation. Compare directions with the same fixtures and tasks. Keep development fixtures visibly separate and out of live operations. A sample someone deliberately creates is their data. Label it as a sample and keep it removable. Static pictures cannot prove behavior. | M checks fixture isolation, opt-in, removal, screenshots and real actions separately. H challenges the steps before construction and verifies density and completion across contexts in the integrated product. |
| UI-05 D | Keep decoration out of the way. Use the profile to choose palette, type, corner radii and state colors with a reason. State cues serve a task. | H checks the hierarchy without color. M checks token roles in each theme. |
| UI-06 D | At rest show the content and the way to add more. Reveal object actions on selection in a stable place and order. Remove them on deselection. A hidden command still needs a discoverable route. | M compares the selected object, menu, command list and key bindings. H finds each action with keyboard and touch where supported. |
| UI-07 D | Give each surface one primary action. Prefer feedback in context and offer Undo for reversible changes. Extra prompts dilute important decisions. | H reviews consequence and authority at each decision. M checks focus, replay, expiry and stale Undo. |
| UI-08 B | Preserve the product contract while following the host's interaction and accessibility conventions. Familiar editing, input and recovery matter from the first usable build. Matching pixels can break a task. | M compare the same actions and outcomes across hosts. H test native behavior and document each necessary divergence. |
| UI-09 B | Deliver a usable default. Separate meaning from presentation. Overrides must preserve authority, state, focus, accessible operation and truthful consequences. | M exercise preference changes and, where available, invalid overrides and reset. H recognize a warning, the active target and the available recovery in every supported mode. |
| UI-10 D | Prefer host preferences and a small set of bounded personal settings over a second configuration workflow. Keep styling out of business rules. | H complete initial use without setup. M check precedence and compatibility on reload. |
| UI-11 D | Share visual meaning through a small set of named roles independent of rendering. Repeated copies drift, while sharing a widget can take away a host's native behavior. | M compare consumed defaults and detect a stale mapping. H compare the same task, preferences, focus and recovery on each supported host. |
| AI-01 B | Separate a proposal from permission, execution, result and verification. Explain scope, destination and irreversible effects before delegation. | M rejects expired or expanded grants and checks item-level history. H can identify the actor, fields and destination. |
| AI-02 B | Make correction, stop, retry, partial results and recovery predictable. Interruption can leave durable changes. | M interrupts before and after commit and verifies retries. H identifies exactly what remains changed. |
| AI-03 B | Keep optional assistance contextual. Describe missing facts, assumptions and conflicting evidence. Avoid invented confidence and memory. | H completes the primary flow without a model, checks disclosure and traces a correction to its actual scope. |

## Journey Before Implementation

Under CORE-01 and UI-04, before substantial implementation of a user-facing feature or consequential workflow, establish and validate the complete human journey. Start with the person's intention and the promised outcome. Identify who initiates the task, what each participant starts with and how they recognize success. Include decisions that must stay with them and steps they must be free to avoid. Keep these conditions fixed when comparing alternatives. A working fallback can reach the same result while leaving the original task unsolved.

Walk from a discoverable entry point through the words, decisions and actions to an observable result. Include interruption, failure, recovery and returning later. Try a representative scenario, walkthrough or inexpensive prototype before committing to costly work.

Challenge each step against familiar conventions, existing decisions and the simplest viable alternative. Remove unnecessary decisions, deadlines and simultaneous attendance. Show information and controls according to relevance, frequency and consequence. Justify departures with a concrete benefit. Design protection and usability together. Preserve informed authorization and truthful limits. If routine use requires people or clients to understand internal coordination, change the underlying responsibility or contract under SE-08 and SE-10. Hiding it behind fewer controls is insufficient.

After implementation repeat that journey in the integrated product from the original entry point. Compare the actual work of every participant with the approved conditions. Verify effects, recovery and what the returning person sees. Tests, screenshots and CI support this judgment. None establishes that the journey works well for people. Before acceptance report each unmet outcome, missing evidence and any conflict with a safeguard. Preserve the safeguard while investigating alternatives.

Scale the evidence to the change. An agent can challenge and check a routine correction directly. For consequential changes require independent review of both the architecture and the necessity of the interaction. Use the existing review and handoff. No separate form, meeting or routine human approval is required.

## Compose the surface

Use compact spacing and readable type. Respect platform conventions for selection, composition, menus, clipboard, navigation and windows. Under UI-06 keep the same actions reachable through a menu or searchable command list. Give each a visible label included in its accessible name or an accessible name with a tooltip available on focus and hover. Show assigned keys wherever actions are listed. Provide equivalent discovery without hover. Preserve necessary navigation, permission and recovery cues at rest. Avoid repeated prompts, duplicate instructions, decorative eyebrows, empty taglines and stack slogans.

UI-05 excludes glass blur, glowing blobs, notched tabs, grids of indistinguishable cards, decorative gradients and decorative emoji by default. Show grouping through hierarchy before adding containers. UI-01 and UI-02 always apply, including when a profile varies the default.

Under UI-02 and UI-03, use interface motion only to explain an interaction, state or activity. Play a short transition once per change. A repeating indicator requires observed work in progress. Stop on completion, cancellation, failure or lost evidence. Keep the interface still in response to typing apart from text and necessary editing feedback. Design a still equivalent for every motion and use it with reduced motion. Keep direct manipulation tied to input. Give user-controlled media a still, an explicit replay action and accessible playback controls. Preserve pause, stop and hide controls where required. Test a stalled worker, rapid input, a preference change during work and a missed completion signal.

Under UI-07 report success where it happened. Keep recovery reachable after transient feedback disappears. Open a choice surface only for multiple options. Reserve extra confirmation for effects that cannot be undone and explain what remains. Check [authority and disclosure](privacy.md) first. Even a reversible edit can notify someone or cross a trust boundary. Obtain any required grant before acting. A specific, informed action can supply that grant. Removing a copy cannot recall what someone saw.

Use native controls and landmarks where available. Give controls accessible names and state. Preserve logical focus order and announce meaningful changes once. Keep focus visible and unobscured. A modal constrains focus while open, explains pending work, offers dismissal or a safe background route and restores focus on exit. Never strand someone behind an overlay.

Target WCAG 2.2 AA on the web. Review normal text at 4.5:1, large text at 3:1, necessary control boundaries and states at 3:1, pointer targets at least 24 by 24 CSS pixels or documented valid exceptions. Prefer larger touch targets. Test reflow at 320 CSS pixels. Use host equivalents outside the browser. See [evidence](sources.md).

## Adapt to a host

Under UI-08 keep outcomes, vocabulary, authorization, error meanings and command intent stable. Map gestures, shortcuts, windows, menus, presentation, focus order, text composition, selection and clipboard to the host. Prefer integrated controls where they satisfy the task. A custom control must demonstrate equivalent editing, keyboard, scaling, assistive output, composition and recovery. Compare against a conventional control before committing to a foundation. For a collision preserve the platform action, keep the product action discoverable and test the replacement. Record the affected host, reason, narrow substitution, owner and retest trigger. Never vary the underlying permission to make a screen easier to implement.

Under UI-09 the profile owns named semantic roles and defaults. The host maps them to available resources. Define version, valid ranges, fallback and reset for any exposed overrides. Keep preferences local unless a separately reviewed requirement justifies sharing. Respect mandatory accessibility and safety constraints after resolving preferences. A destructive action must remain recognizable by wording and semantics when color disappears. Repeat the same task under the default and a live host preference change. Where overrides are available, exercise a representative override and reset too. Compare meaning and operation at each transition. See [evidence](sources.md).

Under UI-11 start with the roles already in use. For example, describe quiet text on each surface, type roles, spacing steps, density and the still alternative to motion. Define units and precedence. Keep separate names when equal values serve different purposes. A single host can use its existing typed values. When sharing across tools, prefer an existing portable source with checked mappings. Generate only if it replaces maintenance. Keep font resolution, input, layout and accessibility adaptation local. Compare a representative state before and after a refactor, including a changed preference. Explain intended differences. Matching images alone cannot establish keyboard or assistive operation.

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
| A person supplies a tool | Under AI-01 name the configured tool, execution location, input, operations and duration. Bind the grant to this configuration and invalidate it on change. Explain which onward processing the host cannot observe or control. Never infer further recipients or retention terms. | Can the person tell when control passes to the tool, what it can access independently and what Stop reaches? |
| Two sources disagree | Name both observations and the missing fact that would settle them. Limit claims to verified fields. | Can the person correct the task without starting over? |

## Inspect the result

Capture empty, dense, focused, loading, offline, narrow, error and conflict states at 1280 and 390 CSS pixels plus breakpoint neighbors. Add project window and terminal sizes. Check zoom, direction, long strings, composing input, reduced motion and high contrast. Record build, environment and synthetic fixture. Separately operate the controls, test interruptions, return focus and verify persisted state on reopen. Retain failures and retests.

A reviewer answers four questions with evidence. Can someone locate the action without instruction? Can they complete it without a pointer? Can they tell where the result went? Can they recover with their work intact? Block a misleading state, inaccessible critical action or undisclosed transfer regardless of visual quality.
