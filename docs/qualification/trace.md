# Requirements and disposition

Use the [qualification record](README.md) for exact runs, commits and qualifications. The [work packages](../genesis/work.md), [parity register](../genesis/parity.md) and [pin](../../governance/README.md) remain normative. The same F identifiers occur in two namespaces. The second table uses parity F for GitHub and the first uses profile F for product commitments.

V means the stated non-visual slice was exercised independently on synthetic data, including a refusal or independent oracle where relevant. U means implemented with insufficient independent evidence. P means partially implemented. I means behavior violates the stated criterion. S means a simulation or placeholder is all that is available. M means missing. E means blocked by an external prerequisite. X reserves human-facing work explicitly excluded here. No grade approves product distribution. A partial grade takes precedence over an external test blocker when engineering is also open. The check column identifies a verification surface, including the specified check for an unimplemented path. It does not assert every condition was executed.

## Systems and acceptance

| Rule | Grade | Source and check | Scope or limiting case |
| --- | --- | --- | --- |
| W0 | V | [contracts](../../contracts/local/v2) · [check](../../tools/check.py) | Offline pin, versioned examples, malformed corpus and independent consumers. Reserved operations stay unadvertised. |
| W1 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Pure decisions, causal edits and grouping. Native draft recovery preserves the pending operation. Browser journal persistence passed. Full editor integration and long shuffled histories need more evidence. |
| W2 | P | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | SQLite snapshots stream checked rows. Durable local writes and normal replica batches commit bounded deltas. Full-state maintenance and checkpoint replacement retain separate materialization limits. |
| W3 | V | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Offline create, edit, conflict, re-open, independent embedded consumer, scoped cursors, cancellation and receipts. |
| W4 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Terminal input, rendering, shortcuts, emulator and access review are separate work. Machine pipes supply no TUI. |
| W5 | P | [mac](../../apps/mac) · [check](../../tests/native.py) | Headless session only. Signed installation, actual residency, hotkeys, gestures and window lifecycle remain open. |
| W6 | P | [web](../../apps/web/src) · [check](../../apps/web/test) | Effect boundaries, layers, strict decoding, scoped resources, diagnostics and builds. Full platform cancellation and leak coverage pending. |
| W7 | P | [web](../../apps/web/src) · [check](../../apps/web/test) | Browser-local Wasm, compact issue views, bounded edits and changes, and offline cache tests. Reference browser limits and delivered enrollment remain open. |
| W8 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Synthetic pairing, removal, adversarial replay, catch-up and recovery. Vault, rollback and full matrix remain gates. |
| W9 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Real local SQLite and hosted simulator. Provider parity, deployment, actual metering and independent operations review open. |
| W10 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Broker, MCP, optional recipients and supervised process probes. Platform confinement, compatibility and real provider tests open. |
| W11 | P | [ci](../../.github/workflows/check.yml) · [check](../../tools/required.py) | Local and hosted validation, falsification controls and distribution holds. Signed release, reference hosts and comparative UI checks unavailable. |
| W12 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Local admission and authentication fixtures. No real identity provider or production trust. |
| W13 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Isolated plaintext flow, policy and withdrawal. Provider deletion, abuse and cache controls require further proof. |
| F-01 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Title-first issue creation and optional integrations. Audience fit and selection interaction await design work. |
| F-02 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Rust, CLI, native helper and browser consumers exist. Terminal and graphical surfaces reserved. |
| F-03 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Independent local work verified. Encrypted exchange and device trust remain gated. |
| F-04 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Self-host source, local backup and portable transfers. No released open-source product or terminal package. |
| F-05 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Rights review, license clearance and final font inventory precede publication. |
| F-06 | V | [graph](../../tools/selection.py) · [check](../../tools/ci_test.py) | Rust authority and Effect dependency in every first-party TypeScript package. Architecture evidence in host and service reviews. |
| ARC-01 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Single Rust reducer and observed alternatives. Compare CLI, SQLite and direct State, including status counts. |
| ARC-02 | V | [graph](../../tools/selection.py) · [check](../../tools/ci_test.py) | Pinned stable workspace, isolated default dependencies and deliberate forbidden edges. |
| ARC-03 | P | [mac](../../apps/mac) · [check](../../tests/native.py) | Separate child and headless Swift peer. Signed helper identity still requires platform qualification. |
| ARC-04 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Per-session process and transactional competitors. Resident shortcuts and installed session lifecycle excluded. |
| ARC-05 | P | [web](../../apps/web/src) · [check](../../apps/web/test) | Rust Wasm over browser transactions. Origin durability and background lifecycle remain browser-specific. |
| ARC-06 | P | [graph](../../tools/selection.py) · [check](../../tools/ci_test.py) | Dependency isolation and synthetic fault injection. Hostile process and optional transport containment need installed review. |
| API-01 | V | [contracts](../../contracts/local/v2) · [check](../../tools/check.py) | Rust validation used across independent local consumers. TypeScript screens untrusted inputs before entering the domain. |
| API-02 | P | [contracts](../../contracts/local/v2) · [check](../../tools/check.py) | Versioned schemas and typed failures. Additive results still need consumer-specific decoding checks for every variant. |
| API-03 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Bound actor, conditional command, cancellation, replay and fresh receipt. OS users with direct file access are trusted. |
| API-04 | P | [local](../../apps/cli/src) · [check](../../tests/headless.py) | Actual stdio discovery, limits, continuation, lost replies and failures against release consumers. Exact edges across all adapters remain open. |
| API-05 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Scoped authorization for recipients and sessions. OS-level enforcement and independent grant review pending. |
| API-06 | P | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Page and count differential, alternatives, null filters, key order, empty continuations and stale snapshot. Text count progress and Trash recovery tested locally. Complete browser stress still pending. |
| DATA-01 | V | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Offline issue lifecycle and changes across processes. No service dependency. |
| DATA-02 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Exact fields, bounds, Unicode, due dates, plans, discussion and stale-write failures. |
| DATA-03 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | WAL, compare-and-apply, backup lease and rollback floor on Linux. No filesystem portability inference. |
| DATA-04 | P | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Verified native recovery and portable fork. File replacement and volume rollback are distinct. Full shared recovery remains gated. |
| DATA-05 | P | [web](../../apps/web/src) · [check](../../apps/web/test) | Browser transactions, checksums and staged legacy reads. Quota, service-worker delivery and platform guarantees are limited. |
| DATA-06 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Key allocation and historical namespace preservation. Shared rewind and duplicate allocation checks included. |
| DATA-07 | P | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Observed group preview, concurrent effects and retention tests. Trusted elapsed-time acquisition and remote storage erasure remain outside these tests. |
| DATA-08 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Person, shared settings and owner policy. Full device preferences and secure local credential custody incomplete. |
| DATA-09 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-store/tests/workflow.rs) | Rust and the native journal preserve the pending operation and base revision. A browser journal survives reload with revision checks. Editor integration and the complete trigger trace remain open. |
| EXT-01 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Direct Rust, optional integrations and narrow peer surface. No assurance for arbitrary third-party native plugins. |
| EXT-02 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Explicit synthetic grants, effects and refusal. No installed sandbox attestation. |
| EXT-03 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Device-held GitHub adapter with process and provider fixtures. Live installation behavior unverified. |
| OBS-01 | V | [graph](../../tools/selection.py) · [check](../../tools/ci_test.py) | Local graph and opt-in protocol review. No default product analytics or telemetry transport found. |
| MA-01 | V | [mcp](../../integrations/powers/src/mcp.rs) · [check](../../contracts/extensions/check_mcp.py) | Typed discovery and narrow operations on the same engine, including malformed requests. |
| MA-02 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Tested recipient, scope, quota, expiry and revocation. Review of platform custody and stale remote authority still open. |
| MA-03 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Participating-device remote paths tested only in isolation. No reachability promise or live listener. |
| MA-04 | I | [mcp](../../integrations/powers/src/mcp.rs) · [check](../../contracts/extensions/check_mcp.py) | Standalone cold discovery can report an empty list before launch, including the independent control. Upstream registration must pass the existing standalone gate. |
| SY-01 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Local work, scheduling and explicit triggers. All-host automatic lifecycle and background behavior still require qualification. |
| SY-02 | V | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Causal alternatives and observed resolution under duplicate, concurrent and reordered changes. |
| SY-03 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Typed envelopes and loopback transport. Full network-shaped end-to-end tails, maximum pages and real provider quotas remain open. |
| SY-04 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Atomic outbox, authenticated receipts, scoped inbound replay and protected-slot substitution checks. Durable platform key custody and the OS crash matrix remain open. |
| SY-05 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Owner cuts and recovery with refusal on stale input. Long failure sequences, retained tails and every purge boundary require qualification. |
| SY-06 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Upstream MLS, independent recipient and pin checks. Production vault and interoperability review outstanding. |
| SY-07 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Discontinuity and policy checks. No attestation for delivered code, hardware vault or restored device snapshots. |
| SY-08 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Independent cryptography and deployment security reviews are unavailable. Enrollment remains closed. |
| HOST-01 | P | [host](../../services/relay/src) · [check](../../services/verify.py) | Optional event-driven exchange. No measured free production operation. |
| HOST-02 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Provider-neutral message path and self-host build. No externally published service or complete cross-provider certification. |
| HOST-03 | P | [host](../../services/relay/src) · [check](../../services/verify.py) | Local quota, capacity and overload tests. Model units differ from metered provider consumption. |
| HOST-04 | V | [host](../../services/relay/src) · [check](../../services/verify.py) | Locked cf and Effect package checks, local execution and dry runs only. |
| HOST-05 | U | [host](../../services/relay/src) · [check](../../services/verify.py) | Local field inventory and synthetic logs. Operational retention and access review outstanding. |
| HOST-06 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Backup, restore and migration tests in isolation. No hosted restoration exercise. |
| HOST-07 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Synthetic provider flows, reservations and pairing. Real OAuth registration and live recovery excluded. |
| HOST-08 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Approved field selection, stale authority, expiry and withdrawal. Full deployment erasure and moderation proofs pending. |
| HOST-09 | P | [priv](../../integrations/publication/src) · [check](../../integrations/publication/tests/workflow.rs) | Separate public count grant and revocation. No guarantee of proxy cache deletion. |
| PERF-01 | P | [ci](../../.github/workflows/check.yml) · [check](../../tools/required.py) | Distribution and runtime size probes. Missing installed artifacts and any byte overruns remain holds. |
| PERF-02 | P | [perf](../../crates/formola-store/examples/store_perf.rs) · [check](../../tests/capacity.py) | Warm CLI, helper, mutation, filtering, get, history and complete distant hit. No reference reboot or UI responsiveness evidence. |
| PERF-03 | P | [perf](../../crates/formola-store/examples/store_perf.rs) · [check](../../tests/capacity.py) | Process high water, headless idle and concurrent helpers. Charged physical footprint, energy and minimized GUI remain open. |
| PERF-04 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Database and sidecars plus authenticated transfer comparisons. Complete network-shaped run remains separate from body measurements. |
| PERF-05 | P | [ci](../../.github/workflows/check.yml) · [check](../../tools/required.py) | Clean, cached, incremental and no-op probes. Shared-host timing is diagnostic only. |
| PERF-06 | P | [ci](../../.github/workflows/check.yml) · [check](../../tools/required.py) | Affected selection, receipts, negative controls and measured run. A required path cannot certify repeated clean schedules. |
| COPY-01 | U | [contracts](../../contracts/local/v2) · [check](../../tools/check.py) | Terms and protocol errors audited on local examples. Full installed wording absent. |
| COPY-02 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Receipts, operation status and observed heads. No generalized remote availability inference. |
| COPY-03 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Machine-readable refusal and recovery. Human messaging reserved. |
| COPY-04 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Effect disclosures modeled for synthetic recipients. Human review of confirmation wording pending. |
| BR-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Mark and surface treatments reserved. |
| BR-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Site, social treatments and marketing assets reserved. |
| BR-03 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Public metadata uses publication authority. Private visual export and actual target rendering reserved. |
| CLM-01 | V | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | CL01 through CL28 retain their original evidence requirements and fallback copy. No marketing, release, pricing or compatibility claim authorized. |

## Parity decisions

The [register](../genesis/parity.md) supplies the full text, owner and acceptance condition of each row. UX-01 through UX-09 and Bible UI-01 through UI-10 remain human-interface controls. Only the underlying system behaviors below are graded for this revision.

| Parity ID | Grade | Source and check | Boundary |
| --- | --- | --- | --- |
| A-01 | V | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Title-only creation, repository optional. |
| A-02 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Network actions are separate and opt-in. Full first-use shell settings reserved. |
| A-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Product map and positioning review. |
| A-04 | X | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | No artwork or site proof in a headless test. |
| B-01 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Six values, default and migration. |
| B-02 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Priority defaults and filtering. Visibility treatment reserved. |
| B-03 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Person UUID, assignment and active bindings. |
| B-04 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Calendar validation. Near and late presentation reserved. |
| B-05 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Anchor, bounds, disabled transitions and surviving assignments. |
| B-06 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Parent, rank, competing cycles and projection. |
| B-07 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Replies, authorship, reaction and mention validation. |
| B-08 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Palette token and owner checks. |
| B-09 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Key uniqueness, recovery namespaces and retirement. |
| C-01 | X | [mac](../../apps/mac) · [check](../../tests/native.py) | Windows and tabs. |
| C-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Title chrome. |
| C-03 | X | [mac](../../apps/mac) · [check](../../tests/native.py) | Resident control and local visual preferences. |
| C-04 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Find interaction. |
| C-05 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Bounded continuation, counts and natural key order. |
| C-06 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Conditional updates and group receipts. General multi-change Undo orchestration incomplete. |
| D-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Selection toolbar. |
| D-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Tool order. |
| D-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Connection strip. |
| D-04 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Platform shortcuts. |
| D-05 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Discovery interaction. |
| D-06 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Feedback treatment. |
| E-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Capture interactions. |
| E-02 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-store/tests/workflow.rs) | Pending command and reconciliation primitives. Per-host pause, close and cancellation traces open. Forced exit may lose unsubmitted input. |
| E-03 | V | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Explicit status replaces binary toggle. |
| E-04 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Observed plan and comment preview, digest-bound delete and restore. Time-source limits in DATA-07. |
| E-05 | V | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Unfiltered count and filtered result distinguish emptiness. UI choice reserved. |
| F-01 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Device branch and assignment orchestration under synthetic responses. |
| F-02 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Observed heads, last merge and manual override. Real installations unverified. |
| F-03 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Observation fields and PR data. Rich UI and real checks excluded. |
| F-04 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Separate authority, platform credential store remains a gate. |
| F-05 | P | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Explicit synthetic post and check authority, live effects disabled. |
| F-06 | U | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | Review command copy and destination allowlists on each platform. |
| G-01 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Explicitly supervised command fixture, no installed confinement assurance. |
| G-02 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Ambient authority disclosed in contract. Human review outstanding. |
| G-03 | V | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Synthetic grant scope, receipts, expiry and effect budgets. |
| G-04 | V | [mcp](../../integrations/powers/src/mcp.rs) · [check](../../contracts/extensions/check_mcp.py) | Narrow bridge with independent JSON-RPC peer. MA-04 separately tracks startup. |
| G-05 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Optional extension boundaries. No arbitrary installed plugin trust claim. |
| G-06 | V | [contracts](../../contracts/local/v2) · [check](../../tools/check.py) | Local v2, executable caller and capability checks. |
| G-07 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-store/tests/workflow.rs) | Trusted Rust Markdown projection and tests. A client bridge remains open. Clipboard itself excluded. |
| H-01 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Isolated directory and OAuth scenarios only. |
| H-02 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Synthetic recovery and endpoint checks. Enrollment interaction excluded. |
| H-03 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Pinned channel and mismatch checks. Physical QR and human comparison pending. |
| H-04 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Authenticated checkpoint and rollback scenarios. Production key recovery unverified. |
| H-05 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Linux build and loopback. Clean operator installation and upgrade review pending. |
| H-06 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Trigger coalescing and pause. Full target lifecycle outstanding. |
| H-07 | E | [web](../../apps/web/src) · [check](../../apps/web/test) | Delivered browser enrollment explicitly blocked by trust and custody review. |
| H-08 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Roster and removal probes. Full eight-device attack and failure matrix open. |
| H-09 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Local preservation and sign-out tests. OS credential disposal unverified. |
| I-01 | V | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Observed competing values, visible alternatives and resolution. |
| I-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Platform-specific durability language. |
| I-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Footer interaction. |
| I-04 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Observed state only. No global freshness assertion. |
| I-05 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Queue, resend and acknowledgment paths. Complete interaction inspection pending. |
| I-06 | P | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Failure cases span multiple adapters. No integrated visual acceptance. |
| J-01 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Explicit plaintext preview and withdrawal. Public delivery prohibited. |
| J-02 | U | [web](../../apps/web/src) · [check](../../apps/web/test) | Opaque routing contract. Verify installed deep-link routing and no disclosure on every host. |
| J-03 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Sanitized public payload boundary. Local creative exports reserved. |
| K-01 | U | [web](../../apps/web/src) · [check](../../apps/web/test) | Private origin and routing policy. No complete delivered route proof. |
| K-02 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Cursor, empty continuation and snapshot reset. Continuous visual list reserved. |
| K-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Phone controls. |
| K-04 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Auth state and admission separate. Delivered browser enrollment off. |
| L-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Emulator navigation. |
| L-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Selection and hints. |
| L-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Terminal journeys. |
| L-04 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Status glyphs. |
| L-05 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Theme and width checks. |
| M-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Contrast and reference. |
| M-02 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Font rights review and inventory. |
| M-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Selection and focus. |
| M-04 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Panel grouping. |
| M-05 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Typography. |
| M-06 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Informational contrast. |
| M-07 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Shared visual states. |
| M-08 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Formula line. |
| M-09 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Visible controls. |
| M-10 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Brand treatment. |
| N-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Motion entries. |
| N-02 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Site motion. |
| N-03 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Agent activity indication. |
| O-01 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Asset inventory. |
| O-02 | X | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Public wording and evidence conditions retained. |
| O-03 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Signing, actual distributions and managed release access unavailable. |
| O-04 | P | [host](../../services/relay/src) · [check](../../services/verify.py) | Admission checks and modeled capacities. No live availability promise. |
| P-01 | V | [graph](../../tools/selection.py) · [check](../../tools/ci_test.py) | No analytics transport on local graph. Optional recipients are separate. |
| P-02 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Field inventory in protocol. Provider operational review open. |
| P-03 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | External review required for encrypted-sync promotion. |
| P-04 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Settings and policy boundaries. Device preference persistence incomplete. |
| P-05 | P | [priv](../../integrations/publication/src) · [check](../../integrations/publication/tests/workflow.rs) | Owner policy and member checks. Independent authority review pending. |
| Q-01 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Synthetic Core fixture, simulated pull request and legacy transformation. |
| Q-02 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Explicit sample creation and export. Full removal lifecycle needs qualification. |
| Q-03 | P | [ci](../../.github/workflows/check.yml) · [check](../../tools/required.py) | Cross-host probes and absent target checks tracked separately. |
| Q-04 | V | [profile](../../docs/genesis/README.md) · [check](../../tools/check.py) | Pinned adoption, design authority and amendment trail. |
| T-01 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Writer ordinals and checkpoint reservation verification. |
| T-02 | V | [git](../../integrations/github/src) · [check](../../integrations/github/tests/adapter.rs) | No relay hook for plaintext GitHub observations. |
| T-03 | P | [account](../../services/accounts/src) · [check](../../crates/formola-sync/src/accounts/tests.rs) | Dedicated service boundary under simulation. |
| T-04 | E | [web](../../apps/web/src) · [check](../../apps/web/test) | Delivered code, key custody and origin update review. |
| T-05 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Separate recipients, signed checkpoints and owner-loss tests. Review pending. |
| T-06 | P | [pub](../../services/publication/src) · [check](../../services/verify.py) | Field allowlist and independent publication links. Real caches unverified. |
| T-07 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | Mediated grant tested. Ambient program authority still belongs to the host account. |
| T-08 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-store/tests/workflow.rs) | Display grouping and receipts tested. Host persistence and close behavior open. |
| T-09 | V | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Observed sets, competing alternatives and deterministic projection. |
| T-10 | P | [host](../../services/relay/src) · [check](../../services/verify.py) | Model and local quota tests. Actual provider meter unverified. |
| T-11 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Eligibility and cut regressions. Long-term erasure evidence pending. |
| T-12 | E | [claims](../../docs/genesis/claims.md) · [check](../../docs/systems/evidence.md) | Shipping type inventory and licenses pending. |
| T-13 | X | [mac](../../apps/mac) · [check](../../tests/native.py) | Resident shortcut and no-child state. |
| T-14 | U | [web](../../apps/web/src) · [check](../../apps/web/test) | Fragment policy requires installed client and log inspection. |
| T-15 | P | [relay](../../services/self-host/src) · [check](../../services/self-host/tests/transactions.rs) | Both local adapters. Cross-provider exhaustive parity unproven. |
| T-16 | V | [mcp](../../integrations/powers/src/mcp.rs) · [check](../../contracts/extensions/check_mcp.py) | Scoped bridge. Specific OpenCode startup remains I. |
| T-17 | V | [store](../../crates/formola-store/src) · [check](../../crates/formola-store/src/tests.rs) | Status totals, scoped filters and differential tests. |
| T-18 | P | [sync](../../crates/formola-sync/src) · [check](../../crates/formola-sync/src/e2e.rs) | Separate person and device binding. Production identity proof pending. |
| T-19 | P | [core](../../crates/formola-core/src) · [check](../../crates/formola-core/tests/domain.rs) | Policy and encrypted records separated. Local preference inventory incomplete. |
| T-20 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Terminal cell widths. |
| BIB-1 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Design discretion. |
| BIB-2 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Motion and indicators. |
| BIB-3 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Discoverability. |
| BIB-4 | X | [design](../../docs/genesis/design.md) · [check](../../docs/genesis/handoff.md) | Action grouping. |
| BIB-5 | P | [powers](../../integrations/powers/src) · [check](../../integrations/powers/src/scenarios.rs) | External destination treated as independent authority. Installed review outstanding. |
| BIB-6 | P | [local](../../apps/cli/src) · [check](../../tests/qualification.py) | Explicit sample only. Full removal lifecycle not proven. |

## Cross-cutting governance

| Pinned chapter | Grade | Applicable evidence and reservation |
| --- | --- | --- |
| CORE-01 through CORE-05, AG-01 through AG-04 and PIN-01 through PIN-02 | U | [Adoption](../../governance/README.md), original source authority, isolated writers and revision-specific holds. Independent human judgment remains a separate step. |
| SE-01 through SE-09 and RS-01 through RS-05 | P | [Engineering](../../governance/snapshot/chapters/engineering.md), [Rust](../../governance/snapshot/chapters/rust.md), graph, transaction and failure tests. See W1–W3, W8 and W11. Host and resource qualifications remain incomplete. |
| TS-01 through TS-10 | P | [TypeScript](../../governance/snapshot/chapters/typescript.md), W6, W7 and W9. Check each package's Effect composition, interruption, schemas, diagnostics, tooling and cost. No reliance on a single package to authorize another. |
| PRIV-01 through PRIV-05, AI-01 through AI-03 | P | [Privacy](../../governance/snapshot/chapters/privacy.md), W8–W10 and W12–W13. Separate mediated authority from file and process privileges. No live provider, penetration certification or key custody sign-off. |
| QA-01 through QA-07 | P | [Validation](../../governance/snapshot/chapters/validation.md), W11. Preserve contrary results, incomplete hosts and absolute targets. Promotion requires the original human checks. |
| WR-01 through WR-06 | U | [Language](../../governance/snapshot/chapters/language.md) and COPY rules. Machine vocabulary and documents only, public text reserved. |

Gate A has executable fixtures. B has independent offline consumers. R and C remain renderer and terminal gates. D has headless integrations only. M has isolated grant evidence only. E lacks approved delivery, enrolled devices and provider qualification. F remains closed. This table gives no permission to open those gates.

## Claim controls

The [release register](../genesis/claims.md) supplies exact replacement wording and required evidence. Keep every public claim on hold. These dispositions grade the underlying non-visual evidence, independently of the release decision.

| Claim | Grade | Evidence or missing check |
| --- | --- | --- |
| CL01 | X | Selection and visible progressive disclosure belong to the renderer. |
| CL02 | X | Destination navigation and keyboard review require the delivered surfaces. |
| CL03 | P | Real disconnected [local workflows](../../tests/headless.py). Browser initial delivery and live account onboarding remain separate. |
| CL04 | P | [Encrypted delta and checkpoint](../../crates/formola-sync/src) tested with synthetic members. No admitted public service. |
| CL05 | P | [Capacity enforcement](services.md) in local tests. No production capacity or cost evidence. |
| CL06 | I | An assertion that only sealed data exists contradicts account, timing, quota and publication records. Retired. |
| CL07 | M | No source release or distribution authorized. Private source and build tests do not establish public availability. |
| CL08 | M | No verified package-channel installation. |
| CL09 | E | Signed, notarized Mac distribution and tested Apple hardware unavailable. |
| CL10 | P | [Local browser package](hosts.md), no delivered application or installed-origin claims. |
| CL11 | P | Isolated browser-local storage. Pairing, supported mobile browsers and cross-device discovery remain open. |
| CL12 | X | No human-facing terminal implementation within this assignment. |
| CL13 | P | [Explicit commands and branch actions](machines.md). No general extension guarantee. |
| CL14 | P | Local packets and narrow machine methods exercised. No delivered all-actions API. |
| CL15 | P | GitHub adapter tests use synthetic provider records. Live provider permissions and device flow unavailable. |
| CL16 | I | An independent command can use its OS and Git privileges. Retire absolute no-push language. |
| CL17 | P | Grant, interruption, duplicate and terminal-state controls exercised. They cannot revoke independently retained access. |
| CL18 | P | Local Linux self-host and encrypted clients exercised. No cross-platform release or independent security review. |
| CL19 | P | Synthetic recovery operates only on a retained authenticated cut with the required kit and authority. |
| CL20 | I | Local plaintext, portable files and authorized publication disprove a universal encryption assertion. Retired. |
| CL21 | P | [Client](machines.md) and [service](services.md) publication and withdrawal tested. Origin, edge propagation and public side effects unqualified. |
| CL22 | P | Owner approval, observed open count and withdrawal controls exercised locally. No live badge. |
| CL23 | X | Fictional timing supplies no performance evidence. No desktop claim. |
| CL24 | X | Walkthrough assets and actual surface comparison reserved. |
| CL25 | X | Accessibility review needs real surfaces and assistive input. |
| CL26 | P | Pipe clients and supervised peer tests work. General remote reachability remains disabled. |
| CL27 | I | The pinned OpenCode discovery probe fails from cold. [Independent control](machines.md) reproduces the failure. |
| CL28 | P | [Measurements](performance.md) include resource overruns. Reference hardware and installed client trials remain outstanding. |
