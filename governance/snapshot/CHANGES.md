# Revision history

## 6.1.0 · 2026-12-23

Minor under PIN-02. [UI-04](chapters/interaction.md#journey-before-implementation) and [QA-02](chapters/validation.md#design-checks-that-fail-usefully) add a compatible check for workarounds that reach the expected result while bypassing part of the promised journey. CORE-01, all 71 identifiers, 13 snapshot paths and lock format 2 remain in force. See [journey evidence](chapters/sources.md#journey-evidence).

Use the existing [adoption procedure](chapters/agents.md#pin-a-snapshot). Compare each active journey with its approved starting conditions, required decisions and exclusions. Revisit any claim that depends on an extra participant, an alternate route or work supplied by a test. Reuse the existing review and checks. No new gate or form is required.

Independent review challenged the scheduled delivery example and the acceptance conditions. Compared with `c2b306c`, checks preserved the 71 rule definitions and 13 files. All 77 relative links resolved. Controls rejected a missing destination, a bad anchor, a duplicate ID and an unknown ID. Adopters verify the actual journey.

## 6.0.0 · 2026-12-23

Major under PIN-02. [Journey Before Implementation](chapters/interaction.md#journey-before-implementation) changes acceptance under CORE-01, UI-04 and QA-02. Previously a reviewer could start from a finished implementation. Consequential changes now require a prior challenge to the proposed experience and independent review of its necessity as well as its architecture. WR-01 and AG-03 clarify audience and continuity. All 71 identifiers, the 13 snapshot paths and lock format 2 are preserved, including the typed failure and ownership rules from 5.2.0.

Adopt with the existing [pin procedure](chapters/agents.md#pin-a-snapshot). For active work walk the affected journey now, before further consequential construction. Compare a simpler alternative and revisit the same task on the integrated product. Record any evidence still missing. Do not backdate a walkthrough or create an approval gate for ordinary work. See [the evidence](chapters/sources.md#journey-evidence).

Independent review checked the preceding release, evidence and examples. Review narrowed the scope and retained comparable fixtures and density. Verification covered 71 identifiers, 13 files, 73 relative links and four negative controls. Adopters still own integrated evidence.

## 5.2.0 · 2026-12-23

Minor under PIN-02. [SE-07](chapters/engineering.md) adds a compatible naming default. SE-01, SE-03, SE-08 and SE-10 make existing typed failure, ownership and information hiding obligations explicit across consumer boundaries. QA-07 and AG-03 illustrate independent regression review and recovery. See [failure identity](chapters/sources.md#failure-identity). The 71 rule identities, binding outcomes, snapshot paths and format 2 remain in force.

For adoption, trace an ordinary operation and an ambiguous failure through real callers. Check what survives a change of language, a late result and an interrupted handoff. Remove duplicated decisions where found, document necessary host adaptations and compare costs under QA-06. Review and update the existing [profile and pin](chapters/agents.md#pin-a-snapshot). No additional service, layer or CI lane is required.

Independent review against `1ae939b` verified the source snapshot, all 71 definitions, 13 snapshot files and 68 relative links. Four negative controls detected a missing destination, bad anchor, duplicate and unknown ID. Review narrowed the verification example to consequential changes and caught inconsistent punctuation. Adopters verify their own consumer paths.

## 5.1.0 · 2026-12-21

Minor under PIN-02. [UI-11](chapters/interaction.md#adapt-to-a-host) adds a compatible default for sharing visual roles. [SE-08 and SE-10](chapters/engineering.md) illustrate accumulated complexity and application decisions. AG-03, AG-05, QA-06 and WR-05 clarify integration, recovery, resource evidence and communication. See the [rationale](chapters/sources.md#shared-roles-and-repeated-work). Existing invariants, identifiers, snapshot paths and lock format 2 remain in force.

For adoption compare a real consumer to its authority. Identify defaults, host adaptations and any departures. Exercise a stale mapping where applicable, check affected jobs and verify the delivered revision separately. Update the [pin and profile](chapters/agents.md#pin-a-snapshot) together. No new service, generator, renderer or tracker is required.

Independent review of `6a76353` against `564905a` confirmed all 70 earlier definitions and the one new default, 13 snapshot paths and 63 local links. Missing destinations, bad anchors, undefined references and duplicate IDs failed controls. The review caught a stale version label and ambiguous binding language. The examples now preserve withheld totals, compatibility and proportional checks. Routine work retains its tracker exemption. The [prior interruption exercise](#500--2026-12-19) still applies. Adopters own local evidence.

## 5.0.0 · 2026-12-19

Major under PIN-02. Two binding outcomes change acceptance. A change could previously satisfy individual boundary rules while shifting complexity to callers. A final handoff could leave an interrupted assignment unrecoverable. [SE-10](chapters/engineering.md#review-the-cost-of-change) requires proportionate evidence of simplicity. [AG-05](chapters/agents.md#size-the-handoff) requires durable continuity for substantial, multi-session or multi-contributor work.

AG-03 retains one integration owner and serial integration. The former short-task instruction to open an issue is superseded. Routine changes can use their own review record. A tracker may live in the repository. The [writing guidance](chapters/language.md) now uses unclear purpose in place of the approximate line cue for a scope note. SE-02 and SE-06 remain defaults. The new review questions and templates give examples. They prescribe no fixed structure, library or service.

For adoption, compare the [evidence](chapters/sources.md#simplicity-and-continuity) to the affected design and workflow. Identify the authoritative mandate, coordinator and checkpoints for ongoing work. Test [interrupted recovery](chapters/agents.md#check-recovery) with a fresh reader and the repository alone. Review the cost of changed boundaries. Preserve stricter controls. Update snapshot, lock, instructions and profile together under [PIN-02](chapters/agents.md). Existing IDs, core invariants, language mandates, 13 snapshot paths and format 2 remain in force. Earlier pins stay valid for their recorded scope. This release changes no runtime or application data.

Independent review on 19 December 2026 verified preservation of the 68 existing IDs, both new definitions, links, scope and migration. Missing destinations, invalid fragments, duplicate definitions and unresolved references failed the checks. Two independent readers resumed an interrupted synthetic assignment from a tracker and a repository entry point respectively. Both verified the mandate, prior baseline and local checks, kept an unreviewed candidate separate and reconciled a recorded write without repeating it. Adopters still need to exercise their own recovery routes and assess the cost of their changes.

## 4.0.0 · 2026-12-18

Major under PIN-02. UI-08 and UI-09 make host behavior and safe preference handling explicit release conditions. UI-10 is a default. SE-08 and SE-09 bind semantic ownership and supported machine interfaces. QA-07 requires independent consumers and negative controls. Earlier adopters could maintain parallel implementations or omit independent consumer and negative-control evidence. Existing IDs, core obligations, the TypeScript mandate and pin format 2 are preserved.

Before adoption map the [affected boundaries](chapters/engineering.md), compare host conventions and defaults under [interaction](chapters/interaction.md), specify grant and receipt behavior, and assign [conformance evidence](chapters/validation.md). Preserve stricter controls and record outstanding gates before switching the snapshot. Review the [evidence](chapters/sources.md) and migrate lock, copy, profile and instructions together under [PIN-02](chapters/agents.md). Product tests remain the adopter's responsibility.

Independent interface review on 2026-12-18 checked rule scope and migration. It preserved the existing prohibition on using static pictures as behavioral proof and limited override checks to supported controls. The integration editor reviewed rule ownership, profile isolation and source links. No product conformance is certified by this release.

## 3.0.0 · 2026-12-18

Major under PIN-02. Edition 2 placed categorical visual exclusions in the binding composition guidance for UI-01 with no separate default status. Treating them as optional changes what a conforming profile can allow. UI-05 now sets defaults. UI-06 and UI-07 add defaults for action discovery, choices and feedback. UI-02 and UI-03 strengthen motion and interruption checks. UI-04 distinguishes deliberately created samples from fixtures. AI-01 and PRIV-01 clarify grants and independent tool access. Existing IDs, core invariants, language mandates and lock format 2 remain in force.

Adopters should review the [interaction rules](chapters/interaction.md) against their profiles, record visual choices and departures, then test selection, keyboard alternatives, stills, disclosure before external effects, stale Undo, tool replacement and sample removal. Retain stricter profile rules where needed. Review the [privacy boundary](chapters/privacy.md), regenerate the snapshot from the tagged commit and update lock and instructions together under [PIN-02](chapters/agents.md). Product verification remains with adopters.

Review on 2026-12-18 covered rule continuity, motion scope and delegation. Separate interface review distinguished a single controlled walkthrough from repeating work indicators. The integration check resolved local links, retrieved linked evidence, compared rule rows and screened for product references and unintended files. No product or conformance suite ran.

## 2.0.0 · 2026-12-14

Project repositories now own their adoption profiles and project research. PIN-01 and PIN-02 separate the immutable shared snapshot from the locally maintained profile. This changes the snapshot layout and digest inputs, so adoption requires an explicit major revision. Shared engineering and experience requirements remain in force.

To migrate, preserve the previous pin, move project material to its own repository, adjust chapter links, regenerate the snapshot and digest from the selected commit, then review the pin and profile together. See [the adoption procedure](chapters/agents.md).

## 1.0.0 · 2026-12-13

First baseline. Introduced common engineering and experience rules, language conditions, evidence policy and adoption workflow. The original edition included a project profile.
