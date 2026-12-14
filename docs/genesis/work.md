# Build the first local flow

These assignments begin after Genesis, under separate implementation authority. All use the [pinned Bible 2.0.0](../../governance/README.md) and this profile at the approved Formola revision. Read [the entry point](../../governance/snapshot/BIBLE.md), this profile's [purpose](README.md) and only the task-specific sections below. The integration owner assigns one writer per package and a different reviewer for consequential boundaries. Apply CORE-01 to CORE-05, AG-01 to AG-04 and PIN-01 to PIN-02 throughout. Apply TS-01 to TS-10 to every first-party TypeScript path, including tools. Keep pure schema fixtures language-neutral.

## Use the existing pin

Start with the repository's [agent instructions](../../AGENTS.md). The approved source, commit and digest are recorded in the [lock](../../governance/bible.lock). Use the [offline check](../../governance/README.md) before editing. W0 will automate that check and document the commands actually available. A proposed check is never a passing run. The installed product has no runtime dependency on this documentation.

## Integrate in order

| Gate | Inputs and concurrency | Exit |
| --- | --- | --- |
| A | W0 contracts and validation. Design owner prepares W4 tasks with the same data. | One reviewed fixture set and one source for command meanings. |
| B | W1 first. Then W2 and W3 can meet via a typed fake. W4 and W5 use fixtures independently. | One real write through CLI, direct read and stale external update test before expanding the shells. |
| C | Join W2, W3 and W4. Run W11 against this local slice. | **First proof.** A durable offline issue, independent client and interactive terminal. Stop for review before broadening. |
| D | Finish W5. W6 enables W7 and later W9. Expand W11 for each target. | Native app with separate helper and browser with local storage, tested independently. |
| E | W8 uses the verified local model. W9 may trial cf tooling after W6. Review their byte fixtures together before either implements transport. W10 is independent after C. | Paired synthetic clients against a local relay, security review, optional adapters behind separate grants. |
| F | W11 release review repeats for each proposed distribution. | Explicit go or hold for each surface and hosted enrollment. Deployment remains a separate action. |

Each brief inherits the required [evidence format and checks](../../governance/snapshot/chapters/validation.md) and [measurement plan](budgets.md). Deliver a scoped diff, revision, affected contracts, exact commands and outcomes, unresolved failures, sanitized evidence and rollback route. Keep ownership in the issue. The integration owner stages edits to shared manifests and locks, assigns migration numbers and merges against current fixtures. A changed contract reopens every dependent gate. Do not implement a planned dependency twice for parallel convenience.

## W0 · Freeze a local example

- Owner and inputs. Contract owner owns `contracts/local/v1`, onboarding and the pin. Validation owner independently owns local checks, CI selection and a fixture consumer. Use [API-01 to API-04](contract.md), [ARC-01 to ARC-05](architecture.md), QA-01 to QA-06 and PERF-05 to PERF-06.
- Outcome. A new contributor can identify the governing revision offline and two clients can agree on an issue update before internal APIs settle. Reuse Git, JSON Schema 2020-12, published validators with dialect tests, stock build tooling and the [design sample](design.md).
- Acceptance. Capture setup, hello, CLI capabilities, creation, open list, continuations after empty scan pages, update, stale revision, concurrent alternatives, cancellation, denial and receipt fixtures. Add capped frames and compatibility cases. Demonstrate pin mismatch rejection, changed-schema fan-out and a deliberately failing contract check. Record baseline check time. Resolve draft schema ambiguity with the integration owner.
- Stop at contract and executable checks for the first slice. Avoid empty packages for later interfaces.

## W1 · Author one issue

- Engine owner. After W0 own `formola-core`, excluding all I/O. Apply RS-01 to RS-05, DATA-01 and DATA-02, API-01 and API-03, SY-02. Reuse standard Rust value types and the approved command corpus. Recheck [ENG-01](research/engines.md) if considering an engine dependency.
- Outcome. A caller can validate, create, organize, find, finish, reopen and restore the same issue. Publish typed errors, revision and grant checks, ordering and deterministic field transitions.
- Acceptance. External Rust consumer with no shell or DB. Test mixed scripts and exact bounds, blank title, unauthorized field, two simultaneous revisions, edit vs delete, repeated tags, equal values and independent fields. Replay in different causal orders. Show minimal graph and incremental check timing.
- Stop at domain decisions and conformance. Causal tags are needed early to avoid a later data rewrite. No network or encryption provider here.

## W2 · Keep the result

- Store owner. After W1 own `formola-store`, migrations and the export format with the contract owner. Use DATA-03 and DATA-04, SE-03 to SE-05 and PERF-02 to PERF-04. Reuse SQLite and rusqlite transaction and backup APIs, [SDB1 to SDB3](research/platform.md).
- Outcome. Reopening after a lost reply shows one change. A user can recover into a fresh workspace without service access.
- Acceptance. Commit delta, derived rows and receipt atomically. Crash before and after commit, race separate processes, change incarnation, fill disk, stage a failed migration, validate a backup, reject corrupt imports and round-trip conflicts. Prove repeated op identity, cursor restart and history cut semantics. Record database, sidecar and search costs on S and M.
- Stop at installed local persistence and recovery. Reserve compatible pending-change hooks. No enrollment. Reopen the storage decision if the shared writer or migration lock fails on a target.

## W3 · Connect without a GUI

- Protocol owner. After W0 and W1 own `formola-protocol` and `apps/cli`. Integrate with W2 after typed fixtures. Apply API-01 to API-04, ARC-03 and ARC-04, COPY-01 to COPY-03 and PERF-01 to PERF-03. Reuse serde_json, process pipes and the store API.
- Outcome. A script creates a workspace and issue, a separate client marks it done and a stale writer gets a useful recovery route.
- Acceptance. Ship task docs and a runnable external stdio example using the verified names. Create via the public capabilities and request commands alone, verify through get, parse JSON on success and error, keep stderr separate, test upgrade rejection, page boundaries, cancel, lost replies, EOF, child death, oversized input and slow readers. Compare with direct reads after restart. Measure CLI cold and warm.
- Stop before serving network endpoints or embedding a model. Untrusted local code is outside the pipe's protection. Document the trust boundary.

## W4 · Review from a terminal

- Experience owner reserves design fixtures and reviews the [study](study.html) using UX-01, UX-02, UX-06 and WR-01 to WR-05. Terminal owner works in `apps/tui` only. Apply SUR-02, UX-05, COPY-01 to COPY-04 and UI-01 to UI-04. Use Ratatui TestBackend, Crossterm, W1 decisions and W2 workspace.
- Outcome. Find, change and complete an issue by keyboard. Preserve draft and selection when another client updates it. Use the same seven issues and long texts as other surfaces.
- Acceptance. Deliver task observations, terminal captures, pseudo-terminal transcript, actual emulator checks, input-to-paint timings and idle measurements. Test resize during paste, input composition where available, repeated keys, narrow width, monochrome, terminal restoration, no match with continuation and stale reply. Verify final status externally through W3.
- Stop at the local proof. Report emulator limitations and accessible fallback. No AI or integration setup.

## W5 · Test native behavior

- Desktop owner. Start against W0 child fixtures, integrate W3 early. Own `apps/mac` and packaging inputs. Apply SUR-01, SUR-04, ARC-03, ARC-04, UX-03, UX-06, COPY-02 and PERF-01 to PERF-03. Reuse system windows, menus, editing and accessibility APIs.
- Outcome. A person opens the compact split view, works across windows and keeps an unsaved draft through helper failure.
- Acceptance. Demonstrate separate builds and independent fake peers. Exercise the same actions on the real pair. Verify signed helper selection, wrong version, focus and composition, keyboard menus, VoiceOver, clipboard, restored selection, minimized CPU and aggregate memory. Save captures at [specified sizes](design.md) and compare observed receipts.
- Stop at validated macOS scope. SDK availability and actual behavior decide support. Avoid widening OS commitments based on mockups.

## W6 · Establish Effect boundaries

- TypeScript owner. Before first TS work use W0 fixtures and [TS-01 to TS-10](../../governance/snapshot/chapters/typescript.md). Own the selected package's composition root, reviewed compiler configuration and diagnostics. Serialize lock updates. Reuse Effect 4.2.1, the compatible EP tools, Schema, Layer and scoped test services.
- Outcome. A failed request or interrupted view yields one intelligible result without hidden writes or leaked fibers.
- Acceptance. Trace a real adapter from unknown input through decoding, dependency injection, typed error and cleanup to one runner. Test excess fields, timeout with a lost reply, interruption, exception vs expected error, redaction and a forbidden import. Show version, graph, compressed bytes and type-check timing on the target.
- Stop at the first actual consumer. Repeat for each package. No internal Effect clone. An unstable platform adapter must pass host lifecycle tests.

## W7 · Work in a browser

- Browser owner. After W1, W6 and the export contract, own `formola-web` and `apps/web`. Use ARC-05, DATA-05, SUR-03, UX-04, UX-06, PERF-01 to PERF-03 and PRIV-01. Reuse wasm-bindgen, IndexedDB and semantic controls.
- Outcome. Return offline after first load and edit locally. See browser storage limits and export without enrollment.
- Acceptance. Compare identical domain fixtures with Rust. Verify cold cache failure, cached reload, version changes with active tabs, conflicting saves, transaction abort, quota, cleared origin, blocked persistence and import. Inspect keyboard and assistive tech at small and wide layouts. Measure full initial and lazy route costs.
- Stop at a local-only browser. Do not enable sync in a delivered script until SY-07 and SY-08 pass separately.

## W8 · Prove convergence and keys

- Systems owner. After C own `formola-sync`. Negotiate store changes with W2 and shared relay fixtures with W9. Apply SY-01 to SY-08, DATA-04, PRIV-04, API-03 and PERF-04. Trial the [reviewed MLS candidates](research/replication.md) and platform vault with synthetic workspaces first.
- Outcome. Two disconnected edits survive reconnection. A competing value stays visible. Removed devices lose future access under the stated trust model.
- Acceptance. Freeze encoded examples before adapters. Run deterministic replay, duplicate, head conflict, cut, stale device, tag collision, roster, pairing and removal cases. Interrupt every durable step. Test pending batches across cuts, backup rollback, key retirement and full quota. Provide interoperability evidence, disclosure review and independent findings with the exact provider configuration.
- Stop at an offline simulation and paired local integration with W9. Missing review or unsafe state restoration blocks real enrollment. No live secrets.

## W9 · Bound the relay

- Hosted owner. After W6 and agreed W8 byte fixtures own `services/relay`. Coordinate schema and activation fixtures with W8. Apply HOST-01 to HOST-06, TS-01 to TS-10, SY-03 to SY-05, PRIV-03 and PERF-06. Reuse the [cf path](hosting.md) and official SQLite object bindings.
- Outcome. A bounded free service can store opaque data and reject excess requests without compromising local use.
- Acceptance. Produce a locked local build and dry-run evidence. Exercise concurrent appends, atomic roster cuts, quota reserves, eviction, unavailable storage, cleanup, stale versions, operator closure and no-plaintext traffic with synthetic payloads. Measure rows, bytes, CPU and duration per operation. Recalculate all scenarios and account headroom.
- Stop before live deployment, credentials or spend. Separately authorized staging must verify remote limits, actual billing, retention and shutdown before accepting users.

## W10 · Add one optional connection

- Integration owner for adapters. After C own `integrations/`. Reserve mapping migrations with W2. Apply EXT-01 to EXT-03, OBS-01, AI-01 to AI-03, PRIV-01 to PRIV-05 and COPY-04. Reuse local Git and GitHub REST through [documented seams](extensions.md).
- Outcome. Associate one local commit or preview an inbound issue copy. Base use remains unchanged with the adapter removed.
- Acceptance. Separate these into independent reviews. Test absent Git, offline review of a captured synthetic issue, crash on each side of mapping commit, duplicate response, field mismatch, credential removal, rate limit, switched destination, expired grant, interrupted helper, rejection without disclosure and partial batches. Audit graph and traffic with every option off. Optional local counts need their own later consent review.
- Stop before bidirectional publication, untrusted code, automatic collection or a persistent agent bridge. A local mock is sufficient until real external access is authorized.

## W11 · Decide readiness

- Independent release reviewer and integration owner. At each joined milestone own `tests/` cross-client evidence and release notes. Use QA-01 to QA-06, PERF-01 to PERF-06, SUR-04 and WR-05. Reuse W0 gates and the reference datasets.
- Outcome. A release statement describes exactly which paths and targets work. Run the same issue from an empty offline workspace through restart, export and independent verification. Check planned failure cases against current contracts.
- Acceptance. Record selector closure, clean and warm CI, artifact sizes, tool versions, notices, behavior and accessibility review, resource deltas, open risks and rollback. Exercise a failed gate to ensure the aggregate cannot skip it. Hold claims that lack evidence.
- Stop with a scoped go or hold record. No publication by implication.

## Reuse these assignments

1. "Apply the pinned Bible and profile. Take W2 for the assigned paths. State the governing revision, IDs and contract digest. Reproduce the lost-reply case before changing the store. Deliver restart evidence and any unresolved data-loss risk."
2. "Apply the pinned Bible and profile. Use W5 with the reviewed W0 fixtures. Prove focus and draft recovery first against the fake child, then against W3. Route contract changes to the owner. Return the interaction trace and target measurements."
3. "Independently review the assigned gate under W11. Check the pin, changed contract and affected consumers. Exercise a failure the author may have missed. Report the observed behavior, severity, evidence and smallest correction. Preserve the original acceptance criteria."
