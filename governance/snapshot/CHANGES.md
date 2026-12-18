# Revision history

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
