# Genesis record

The original research was completed on 13 December 2026 under the Bible 1.0.0. The historical baseline is preserved at the original tag `bible-v1.0.0`. On 14 December, publication of the documentation and the repository split were authorized separately. Formola now owns this profile. The [adoption record](../../governance/README.md) pins the shared Bible 2.0.0. This supersedes the original profile location in section 21.

The initial requirement map separated doctrine, product constraints, evidence questions and later implementation. Both repositories were empty when research started. The first edition was a local documentation commit in the Bible repository. The source brief remains outside both repositories.

Research covered source and license inspection, isolated feasibility checks, design comparisons, decisions and work specifications. The publication step covers documentation only. Product implementation, production dependency installation, account or domain acquisition, paid provisioning and deployment remain outside this scope. A snippet labeled as research or a future command supplies no implementation evidence.

## Responsibility and evidence

The integration editor owns the final decisions, cross-file corrections, version and coverage. Specialists received separate output paths and a common evidence convention. The assignments below identify one canonical owner per topic. Reviews used a contributor different from the document's original author.

| Responsibility | Canonical output and evidence entry | Review |
| --- | --- | --- |
| Research lead and integration editor | Entry points, engineering, privacy, agent workflow, project brief, architecture, contracts, local model, [platform register](research/platform.md), extension decisions, decision map, work and this record | Contract reviewer and experience reviewer |
| Reuse researcher | [Engines and positioning](research/engines.md), L1 to L3, G1 to G5, M1 to M3 and X1 | Editor reconciled with storage and SY-02 |
| Systems and privacy architect | [Replication design](replication.md) and [research](research/replication.md), RP1 to RP7 and RX1. Editor owns local storage and analytics. | Workflow reviewer examined protocol and provider source |
| Experience designer | [Interface matrix](research/interfaces.md), S1 to S11, [design and width study](design.md), [static preview](study.html) | Editor and wording reviewer |
| Writing and AI/UX editor | Integration editor owns shared language and interaction. Reuse researcher owns [applied copy](language.md). | Generic reviewer and experience designer |
| Development workflow engineer | [Rust](../../governance/snapshot/chapters/rust.md), [CI](../../governance/snapshot/chapters/validation.md), [budgets](budgets.md), R, V and B evidence series | Generic reviewer, editor |
| TypeScript specialist | [Effect](../../governance/snapshot/chapters/typescript.md), EP-1 to EP-6, EX-1 and EX-2 | Workflow and hosted reviewers |
| Hosted-platform researcher | [Hosting and cost model](hosting.md), H1 to H7 and HX1 | Workflow reviewer recomputed bill and capacity |
| Independent review | Generic and link review by TypeScript specialist, contracts by reuse researcher, hosting and crypto by workflow engineer, full delivery path by experience designer | Integration editor resolves findings below |

[Source disposition](../../governance/snapshot/chapters/sources.md) covers what survived generalization, editorial evidence and coordination references. Each evidence entry records a date, URL, identifiable revision or snapshot, scope and consequence near the decision. P is primary material, including an upstream claim when labeled. X is isolated observation. I is inference. D is a choice. U is unknown. F is future implementation. Rule status is separate per [GOV-01](../../governance/snapshot/BIBLE.md). A license finding applies to the examined artifact only.

Use the linked matrices as the complete reuse register. They cover issue engines, UI, terminal, storage, public formats, extension mechanisms, sync, providers, languages and verification. No full dependency tree, performance claim, upstream test suite or API compatibility is inferred from a manifest. Check the release graph at adoption. The source review used public repository and package material. Some hosted pages rejected access. Fallbacks and exact gaps are recorded in the relevant registers, including the Lait repository, Apple platform documentation and final RFC texts.

## Trace the brief

B denotes a binding input. D is a decision made here. P marks a preference, trial or assumption. U identifies a research question still affecting release. F names future work. Rows map every numbered section to its authority and boundary.

| Brief | Input or decision | Canonical location and check |
| --- | --- | --- |
| 1 | B · impersonal research and documentation only | [Core](../../governance/snapshot/BIBLE.md), scope above, final tree audit |
| 2 | B · roles, independent investigations and integration | Responsibility table and finding log on this page |
| 3 | B · identity, open product and free use. P · quieter positioning, domain | [F-01 to F-06](README.md), ENG-02 market evidence. F task studies |
| 4 | B · local, all clients, separate native processes, direct library, Effect and agent neutrality. P · Rust and Cloudflare | [Authority and boundaries](architecture.md), [decision records](decisions.md) and F gates W0 to W11 |
| 5 | B · native behavior, restraint, comparison and states | [UX-01 to UX-06](design.md), SUR-01 to SUR-04, same-data study. F real input and accessibility |
| 6a | B · editing, exclusions, translation, short communication, docs and change reports | [WR-01 to WR-06](../../governance/snapshot/chapters/language.md), [COPY-01 to COPY-04](language.md), source dispositions |
| 6b | B · human controls, visual constraints, agent proposals, recovery, truthful delivery | [UI-01 to UI-04 and AI-01 to AI-03](../../governance/snapshot/chapters/interaction.md). F scenario, lint and assistive checks |
| 7 | B · distinct library, CLI, TUI, native, web, third-party and hosted roles | [Process map and priorities](architecture.md), local contract and surface matrix |
| 8 | B · inspect mandatory and competing foundations before custom work | Matrices in responsibility table, [SE-06](../../governance/snapshot/chapters/engineering.md). F license verification on locked graph |
| 9 | B · primary evidence, dates, experiments and uncertainty | Distributed register above, limits below and [release gates](decisions.md) |
| 10 | D · conventional workspace and feature boundaries | [Proposed tree](architecture.md), RS-01 to RS-05. F dependency checks |
| 11 | B · standalone durability, access, recovery and export | [DATA-01 to DATA-05](storage.md). X SQLite interruption. F real platform proof |
| 12 | B · optional E2EE. P · MLS profile and explicit conflicts | [SY-01 to SY-08](replication.md), trust diagram and RX1. U identity, interoperability and key retirement |
| 13 | B · free service, cf. D · Worker and SQLite Durable Objects | [HOST-01 to HOST-06](hosting.md), HX1 and three scenarios. U actual capacity and bill |
| 14 | B · every first-party TS package uses Effect | [TS-01 to TS-10](../../governance/snapshot/chapters/typescript.md), W6. X compiler, bundle and lint probes |
| 15 | B · agent access through human-equivalent permissions and machine contracts | [API-01 to API-04](contract.md), COPY-04, EXT-02. F external transcript test |
| 16 | B · optional extensions, Git distinct from GitHub | [EXT-01 to EXT-03](extensions.md). D · process grants, local commit link and inbound copy |
| 17 | B · separate, minimized and consented collection | [OBS-01](extensions.md), [PRIV-01 to PRIV-05](../../governance/snapshot/chapters/privacy.md), HOST-05. F capture and denial tests |
| 18 | B · small total cost. P · numerical targets | [PERF-01 to PERF-06](budgets.md), RS-04 and RS-05. F baselines |
| 19 | B · short trustworthy CI with meaningful tests | [QA-01 to QA-06](../../governance/snapshot/chapters/validation.md), budget lanes and enforcement below |
| 20 | B · collaborative control and recovery | [AG-01 to AG-04](../../governance/snapshot/chapters/agents.md), ownership above, future W0 |
| 21 | B · independent reusable repository, authority, adoption and rule identity | [Entry](../../governance/snapshot/README.md), [Bible agent path](../../governance/snapshot/AGENTS.md), GOV-01 and GOV-02, PIN-01 and PIN-02, [Formola onboarding](../../AGENTS.md) |
| 22 | D · tensions, alternatives, costs, reversibility and risks | [Twelve decisions and ranked gates](decisions.md) |
| 23 | F · independently owned deliverables and prompts | [W0 to W11](work.md), gates A to F |
| 24 | B · extraction, inspection, parallel research, synthesis, challenge, correction and handoff | Scope, ownership and reviews here. Original research commit and subsequent documentation split |
| 25 | B · complete versionable package, no product | Reading map, coverage, package audit and handoff. F product acceptance remains open |

## Route enforcement

All product gates below are specifications. Detailed criteria live at the cited rules. W0 introduces the first mechanical checks. Require a recorded machine result and accountable human review where both are assigned. Use a merge-blocking aggregate that fails on missing applicable evidence. An uncertain dependency impact triggers the broader set. Time budgets graduate as described in PERF-06.

| Change | Mechanical evidence | Judgment and owner |
| --- | --- | --- |
| Governance or common contract | PIN snapshot, link and ID checks, schema and consumer closure, old/new fixtures | Integration owner reviews authority, compatibility, migration, source disposition and current consumers |
| Domain, storage, Rust | Minimal graph and feature builds, lint, sequence and property tests, crash and restore trials | Engine owner traces invariant to one authority. Independent reviewer inspects loss risks |
| UI, writing or AI | Scoped prose warnings, accessible semantics, keyboard, denial, partial completion and screenshot matrix | Experience owner verifies actual task, wording, recovery, native feel and disclosure |
| TypeScript | Strict compiler, Effect diagnostics, import restrictions, decode, cancellation, failure tests and bundle inventory | Package owner traces runner, typed errors, lifetimes, telemetry and meaningful use |
| Replication or hosting | Vectors, transition interruptions, duplicate and stale delivery, capacity refusal, cf types, local runtime and dry run | Systems and operations reviewers require independent security findings, funding and recovery evidence |
| Integrations or collection | Closed field checks, mock provider replay, absent-dependency build and destination captures | Privacy reviewer verifies consent, retention, removal and actual trust boundary |
| Distribution or toolchain | Locked reproducible build, notices, clean and warm samples, aggregate selection and resource reports | Release owner checks target support, advisory disposition, limits and rollback plan |

## Resolve independent findings

| Evidence and risk | Resolution in this edition | Remaining proof |
| --- | --- | --- |
| A local save example asserted peer nonreceipt. Preview guarantees were defaults. | WR-01 examples retain uncertainty. UI-01 and UI-04 bind interpretation and preview isolation. | Check actual receipt-driven language. |
| Shell discovery omitted incarnation. A script could not create safely. | API-04 exposes full hello via capabilities, explicit setup and job routes. W0 and W3 include creation from public calls. | Verify the scripted path. |
| A page could end mid-batch, show a false miss or hide a same-value revision change. | API-02 and DATA-02 specify sequence plus ordinal, scan continuation and revision changes on new tags. PERF-02 includes the whole scan to results. | Page size one, late hit and stale equal-value tests. |
| RX1 showed lost edits at deletion and stale replay. Authoring restrictions could block concurrent replay. | SY-02 records life observations, separates authoring from replay and requires deduplication. | Generalized permutations and corrupted stream trials. |
| Partial append verification, checkpoint encryption and interrupted Commit handling were underspecified. | SY-03 to SY-05 bind manifests and chunks, commit whole verified batches and persist pending transition state before send. | Crash schedules and independent protocol review. |
| RP5 stores prior epochs and skipped keys under a broad feature set. | SY-06 limits the trial, separates ratchets and requires key retirement proof. | Interoperability and old-copy exposure remain blocking. |
| A single device could spend most free writes on counters. Deleting the object erased a permanent uniqueness record. | HOST-03 reserves daily pools, bounds operator state and uses fresh random handles with explicit collision limits. | Rehearse peak loads, delayed counters and retirement on actual platform. |
| The helper appeared twice as separate builds. A process plugin lacked an atomic import mapping route. | PERF-05 distinguishes staging from rebuilding. EXT-03 gives the trusted host and store ownership of one commit. | Verify packaging and interrupt the import transaction. |

## Audit the original research package

Documentation checks on 2026-12-13 covered the following observations. The counts describe the original combined edition before the split.

- Parsed 30 Markdown documents as GitHub-flavored Markdown using Pandoc 3.1.11.1. Confirmed one main heading per file, 68 rendered tables, 21 rendered code blocks and 172 resolving local Markdown links. The only additional tracked artifact is the self-contained design study. Its four in-page links were exercised at nine widths.
- Collected inline and reference links. An independent HTTP HEAD check returned 200 for each of 212 distinct external Markdown URLs. The additional Git tag query resolved the recorded Effect commit. Link availability does not establish a claim. Source reads and archive checks are recorded separately.
- Scanned rule references for an owning definition, checked table shapes, parsed five example JSON lines and checked UUID versions. Repeated the SQLite and causal-order probes directly from their recorded bodies. Inspected the results against the reported limitations.
- Inspected the core separately for product and stack leakage. Reviewed public source identities, email and handle patterns, local paths, names and history. Technical package scopes and upstream organizations identify evidence. The supplied brief and raw research downloads are excluded. At the original research cutoff the product checkout was empty.

## Stop at research

The meaningful checks run here are the archive and source comparisons, the SQLite probe, RX1, EX-1 and EX-2, HX1, static layout inspection, independent cost arithmetic and documentation audit. Reproduction details and limits live with each. The development environment lacked a Rust compiler. There was no application test run, native interaction test, production dependency resolution, cryptographic assessment, authenticated deployment or observed bill.

The next assignment is [W0](work.md). Hold all release claims until the corresponding evidence exists.
