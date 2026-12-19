# Native interface continuation

This is the continuation record for the native macOS interface. The [project tracker](resume.md) links here. Keep it current at verified milestones and before any pause.

## Mandate

On 19 December 2026 the owner, who also owns the approved design, assigned the production native macOS interface. The assignment, in summary:

- Implement Formola's native macOS experience in `apps/mac` with the approved design system from the canvas. The canvas governs the visual and interaction experience. Bible 5.0.0 governs engineering, writing, accessibility and interaction quality. The Rust engine governs product behavior.
- Qualify the renderer against the design and platform requirements before committing to the shell. Preserve typography, density, interaction patterns, motion and customization. Feel native.
- Build complete working journeys on real engine-backed workspaces through the native helper and [the single integration contract](handoff.md). Never implement database access, domain rules, permissions, history, filtering semantics, conflict resolution, persistence or synchronization in the interface. No mock data or simulated success. Keep unsupported capabilities disabled and record missing systems support here for the systems owner.
- Keep the interface responsive, keyboard-friendly and accessible. Follow the writing and AI/UX rules. Optional functions stay discoverable without crowding the default view. No god files, arbitrary size limits, speculative layers, unneeded dependencies or reinvented libraries. First-party TypeScript uses Effect.
- Run it, inspect it visually, exercise interactions, verify persistence by reopening, test failure states, keyboard navigation, recovery and design parity. Keep CI fast. Commit and push verified work to the private repository without rewriting history.
- Excluded: deployment, public release, signed distribution, live integrations, real user data and any change to the underlying architecture to compensate for missing systems work. The remaining qualification gates stay open.

## Governance and base

- Bible 5.0.0 at `564905ad50e8e2f30082acab28e4683526551183`, [lock](../../governance/bible.lock). Genesis 3 profile with [decision 36](../genesis/decisions.md).
- Base `6583183fe66a1cadaff2516ae2ecc32b5628ea25`. Applicable IDs: CORE-01 to CORE-05, UI-01 to UI-10, AI-01 to AI-03, AG-01 to AG-05, SE-08 to SE-10, PRIV-01, QA-01 to QA-07, ARC-01, ARC-03, ARC-06, UX-01 to UX-09.
- Contract: [local v2](../../contracts/local/v2) through [FormolaProcess](../../apps/mac/README.md), one serial session per workspace off the main thread.

## Ownership

- Interface owner and integration owner for this assignment: the implementing session. One writer. No other leases.
- Owned paths: `apps/mac/` except `Sources/FormolaProcess` behavior, `tests/native.py` for the new Swift environment, `.github/workflows/` for the Mac evidence job, this file, the tracker entry, decision 36 and the Keys appendix in `docs/genesis/design.md`.
- Not owned: Rust crates, contracts, CLI behavior, web, services. Report gaps below.

## Verified

Nothing verified yet in this assignment.

## Decisions

- Gate R for Mac: start with SwiftUI and AppKit, the provisional baseline in [the comparison](../genesis/research/comparison.md). Switching to Rune requires a demonstrated task failure of the baseline. Evidence and limits go in the next section once measured.
- The canvas keys and the More slot replace the old appendix (decision 36).
- The engine's synthetic sample still uses the earlier Core titles. The canvas shows a neutral shop project. The interface shows whatever the engine returns.

## Interrupted or uncertain

None.

## Missing systems support

Record each capability the interface keeps unavailable because the engine or helper does not supply it. Owner: systems.

## Remaining

Implement the shell, verify it on macOS hardware or a macOS runner, record gate R evidence and keep this record current.
