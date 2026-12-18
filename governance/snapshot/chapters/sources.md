# How the rules were derived

| Supplied guidance | Disposition | Reason and home |
| --- | --- | --- |
| Quality, restraint, high agency | Generalized | CORE-01 to CORE-05 express outcomes that can be challenged. Slogans alone cannot guide a review. |
| Editing voice, short messages, precise claims and delivery | Adopted | WR-01 to WR-06 preserve the exclusions with scope for technical literals and clear documents. |
| Visual exclusions, real states and keyboard use | Scoped | UI-01 to UI-04 bind hierarchy, accessible motion, state and fixture isolation. Chosen samples are removable user data. UI-05 makes visual exclusions defaults. UI-06 and UI-07 set defaults for discovery and interruption. |
| Delegation and corrections | Generalized | AI-01 to AI-03 distinguish grants, effects and verification independent of any model. AI-01 and PRIV-01 require an honest boundary around a supplied tool. |
| Data minimization and local operation | Generalized | PRIV-01 to PRIV-05 cover data flows. Specific offline and hosting promises belong to a profile. |
| Reuse, efficiency and measured validation | Adopted | SE, QA and language rules require proof proportionate to risk. Numeric targets depend on workloads. |
| Language mandates | Scoped | Effect applies to every first-party TypeScript package. Rust practice applies to Rust. Neither creates a universal stack. |
| Many parallel contributors and a brief acknowledgment | Generalized | AG and PIN use isolated ownership and review. A word of assent has no enforcement value. |
| Names, private history, prior aesthetics and launch rhetoric | Excluded | They do not determine reusable behavior. Keep only relevant product hypotheses in a profile. |
| Quick experiments, universal stack, unlimited logging or skipping CI | Excluded as doctrine | Bound a research exception to a question. Never convert it into production permission. |
| Project-specific architecture, infrastructure and distribution constraints | Scoped | The adopting repository's profile records these choices and their costs. |

## Host and contract evidence

Reviewed 2026-12-18. P records describe specific mechanisms. D records explain the independent policy choices. No implementation or license grant is implied.

| Evidence | Observation and limit | Decision |
| --- | --- | --- |
| P · W3C [Media Queries](https://raw.githubusercontent.com/w3c/csswg-drafts/f6280105e7683b824b89303dc03b44469fead301/mediaqueries-5/Overview.bs), user preferences, and [Color Adjustment](https://raw.githubusercontent.com/w3c/csswg-drafts/f6280105e7683b824b89303dc03b44469fead301/css-color-adjust-1/Overview.bs), forced colors | These drafts distinguish requested scheme, contrast, movement and forced rendering. Neither a query nor an author palette establishes the rendered result. | D · UI-08 through UI-10 keep host adaptation separate from semantic invariants. Verify actual input, accessible output and state under change. |
| P · [RPC status definitions](https://raw.githubusercontent.com/grpc/grpc/master/doc/statuscodes.md), SHA-256 prefix `98d827f87849`, deadline and abort rows. [Cancellation timing](https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/22b2c1a040990fbc07743a758002a72a278d3c33/docs/specification/2025-11-25/basic/utilities/cancellation.mdx) | A deadline can expire after a change succeeds. A cancellation message may cross a result in flight. | D · SE-09 and QA-07 require scoped receipts, reconciliation and independent failure examples. No particular transport is required. |
| P · [Build metadata](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-metadata.md), versioned output and resolved nodes | A manifest, resolved features and selected platform are different evidence. An import graph says little about the decisions inside an adapter. | D · SE-08 and QA-07 require both negative graph controls and human inspection. |

## Interaction decisions

Reviewed 2026-12-18 against edition 2 and the evidence below. D · Selection reduces competing actions but can hide them. Test discoverability with the same task and an alternate route. A style preference cannot establish contrast or focus visibility. A reversible local action can have an irreversible audience. Keep authority checks independent of prompt frequency. Sample removal must handle real edits and any prior sharing under the normal retention policy.

P · W3C working sources, SHA-256 prefixes of the observed files. [Pause, Stop, Hide](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/20/pause-stop-hide.html) `fc401c6ba406` addresses moving and updating information under stated conditions. [Animation from Interactions](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/21/animation-from-interactions.html) `ebf2dad0e24d` addresses disabling nonessential interaction animation at AAA. [Label in Name](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/21/label-in-name.html) `8a0408330163` connects visible text to accessible naming. The one-shot, still and selection rules are editorial decisions. They do not follow from an AA threshold alone.

## Primary evidence

Observed 2026-12-13. Each link below was fetched successfully. The adjacent token is the first 12 hex digits of SHA-256 of the received bytes for mutable branch snapshots. These identify observations, not immutable download promises. Fetch with `curl -fsSL URL | sha256sum`. Inspect the named behavior before carrying it into a newer revision. No upstream check suite ran for these references.

| P | Source and digest | What it supports |
| --- | --- | --- |
| A1 | [AGENTS.md](https://raw.githubusercontent.com/agentsmd/agents.md/main/README.md) `60ec51c22656`, [Ruff](https://raw.githubusercontent.com/astral-sh/ruff/main/AGENTS.md) `645cc4cb68cf`, [Zed](https://raw.githubusercontent.com/zed-industries/zed/main/AGENTS.md) `9adb3e121f31` | Instruction-file examples, duplicate work checks and rules scoped to a crate. Reference patterns only. Reuse a short entry point and ownership queue. |
| A2 | [git-worktree](https://raw.githubusercontent.com/git/git/master/Documentation/git-worktree.adoc) `d3d1197049cd`, [gitsubmodules](https://raw.githubusercontent.com/git/git/master/Documentation/gitsubmodules.adoc) `4c95b6156f4d` | Linked trees have separate checkout state and shared resources. Submodule initialization and movement add coordination cost. Prefer worktrees plus reviewed snapshot. |
| A3 | [git-ls-tree](https://raw.githubusercontent.com/git/git/master/Documentation/git-ls-tree.adoc) `8bf8360d4566`, [git-cat-file](https://raw.githubusercontent.com/git/git/master/Documentation/git-cat-file.adoc) `3a8971e70ef5` | Recursive tree metadata and exact blob reads support the pin format. Do not assume an archive always preserves source bytes. |
| EDIT1 | [Vale](https://raw.githubusercontent.com/vale-cli/vale/master/README.md) `1c591ccca3ab`, [MIT](https://raw.githubusercontent.com/vale-cli/vale/master/LICENSE) `29a16197c8d0` | Vale README describes markup-aware YAML styles. MIT license. Trial for English prose in CI, exclude code and quotation blocks. Pin tool and local rules after testing false positives. |
| EDIT2 | [axe-core](https://raw.githubusercontent.com/dequelabs/axe-core/develop/README.md) `ac624f3b92a5`, [MPL-2.0](https://raw.githubusercontent.com/dequelabs/axe-core/develop/LICENSE) `af175b9d96ee` | axe-core README identifies incomplete manual cases. MPL-2.0. Trial in browser tests only. Keep upstream notices and meet source duties if distributing covered files. |
| EDIT3 | [WCAG](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/index.html) `26fd85fad76a`, [Target size](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/22/target-size-minimum.html) `b5cd439141c3`, [Contrast](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/20/contrast-minimum.html) `f1d819b44cc5` | WCAG 2.2 source, target minimum including spacing exceptions and text contrast. Design to the thresholds and examine exceptions individually. |
| EDIT4 | [Non-text contrast](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/21/non-text-contrast.html) `f2926663703c`, [Reflow](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/21/reflow.html) `8d42fb8675bb`, [Focus](https://raw.githubusercontent.com/w3c/wcag/main/guidelines/sc/22/focus-not-obscured-minimum.html) `aa21bdd5cd9e` | Non-text contrast, reflow and focus obstruction criteria motivate the interaction checks. Platform-specific validation still needed. |

I · Tool choice trades language-dependent lint and test-only dependencies for earlier feedback. Compare scoped warnings with an editorial sample containing valid technical terms and intentional quotations. Require a keyboard and screen-reader walkthrough even with zero automated findings. Do not redistribute upstream styles or modified code without release review.
