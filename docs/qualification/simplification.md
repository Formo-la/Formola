# Integration decision after simplification

**HOLD for unrestricted creative implementation and product release.** The [client handoff](handoff.md) is the sole integration entry point. Isolated synthetic evaluation of the verified local contract is appropriate. The systems team retains unresolved delivery, protection and performance work. No deployment, onboarding or creative work is authorized by this decision.

The [activated assignment](simplification-mandate.md) starts at [af33b6b](https://github.com/Formo-la/Formola/commit/af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e). [Bible 5.0.0](../../governance/README.md#adopt-bible-5) applies under [Genesis 3](../genesis/README.md). The adoption and interruption drills also apply to this assignment. This record updates [the existing trace](trace.md), [reassessment](reassessment.md) and [previous closure](closure.md) only where direct evidence follows. It does not count a partial requirement as a new pass.

## Where work was removed, by priority

| Priority and owners | Evidence and decision | Cost or remaining responsibility |
| --- | --- | --- |
| 1 · W1–W3, DATA-04/06/09 | [Direct and staged import](runs/simplify-rust.md) now share framing, canonical checks and rebinding. The store owns physical row selection and lifetime of file locks. The shared [protocol](../../crates/formola-protocol/src/lib.rs) moves whole results. | A negative test exposed identity aliasing. Another exposed retention of a lock by an inherited descriptor. Preserve the provisional import and final graph audit. Full in-memory state remains proportional to retained data. Use the bounded storage API for large workspaces. |
| 1 · W7, DATA-05 | [Decision 35](../genesis/research/browser-database.md) retains one IndexedDB path. The [key set itself is the manifest](runs/simplify-browser.md). Ownership of the storage choice remains here. | Keep old input validation and bounded compaction. Browser origin, lifetime and cross-tab controls cannot be delegated to a Rust domain object. |
| 1 · W5, DATA-08/09, API-03 | The [trusted helper](runs/simplify-hosts.md) handles input, selection review and pending intent in its existing bound workspace session. This removes five launches per measured flow and a read-then-resend race. | The device envelope is a separate local trust boundary. Recovery preserves an unknown operation ID and distinguishes definitive intent rejection. Verify signed installation and recovery on actual supported hosts. |
| 1 · W8, SY-01–08 | [Replication](runs/simplify-replica.md) reuses checked state on enrollment and consumes authenticated projections. A direct recovery review avoids encoding and hydrating a second archive. | A reviewed restore still needs a full checkpoint. Keep durable cuts, independent post-install checks, anti-rollback floors and custody separation. Interrupted credentials must remain quarantined. |
| 2 · W9–10, W12–13, EXT, MA | [Powers and publication](runs/simplify-machines.md) share transport accounting and use one scoped read for a published projection. Enforce cumulative plugin traffic. | Preserve permit-time rechecks, Stop and separate authority for each recipient. No live provider, production broker or signed discovery claim. |
| 2 · W0/11, PERF-01/05/06 | [One browser build](../../tools/lane.py) now supplies the type checks, Effect, negative controls and offline tests. The web lane also verifies both native package receipts through the aggregate. The [selection controls](../../tools/ci_test.py) check all 512 combinations and the required web sequence. | Keep independent standalone commands, isolated jobs, separately hashed artifacts, dependency graph and fail-closed aggregate. No shared target cache, new runtime dependency or omitted gate. |

### Authority and navigation

[Core](../../crates/formola-core) owns validation and reduction across embedded Rust, SQLite and Wasm. The public v2 schema, manifest, vectors and typed commands remain compatible. [Store](../../crates/formola-store) owns trusted admission, continuity and same-transaction persistence. CLI, the terminal controller and private Swift host select and negotiate. [Browser](../../apps/web/README.md) supplies Effect scheduling, IDB lifetimes and service-worker assets. [Sync](../../crates/formola-sync) owns checkpoint and transfer state. [Service boundaries](services.md) remain separate from the domain. [Powers](../../integrations/powers) owns supervised grants. Publication owns only a separately authorized projection.

Considered the large planner, ledger, transport and test files by change responsibility. The portable decoder was split by caller with divergent validation. It now lives with the stream codec. The indexed planner has distinct durable evidence and query selection responsibilities, with shared membership, witness and continuation invariants. Its regression corpus directly compares complete and projected views of one command. Splitting that corpus or forwarding planner calls through new packages would add coordination without removing work. The IDB transaction and request callbacks share an abort boundary. The archive driver remains separate because staging and recovery span multiple transactions. No new global scheduler, storage trait, application cache or platform abstraction was needed.

### Requirement dispositions

* **Verified within scope.** Retain only the previously checked slices plus the negative cases above. The executable probe and schema comparison settle the browser technology decision. The tested contract covers local workspace creation and reopening, selection, paged queries, edits, history, exact operation readback, drafts, export, recovery and authorized machine fixtures. Conformance is conditional on each negotiated method.
* **Partial and inadequately verified.** The original [budget table](../genesis/budgets.md) still governs. [Serial browser trials](runs/serial-browser.md) showed warm M edit p95 of 33.2 ms and get p95 of 14.6 ms, above 30 and 5 ms. The L search median of 65.9 s is a capacity result with unacceptable latency. Native variability and replica catch-up remain gates. Keep real installed supervision, provider credential lifecycle, signed sync worker packaging, device enrollment and browser custody off. A successful local fixture supplies no missing production integration.
* **Incorrect and missing.** The retired claims CL06, CL16 and CL20 remain invalid. Metadata exposure, local plaintext and external processes with independent OS authority remain material. CL07 and CL08 still lack distribution and clean channel installation. The [named-client cold discovery failure](machines.md) still prevents claiming that integration.
* **External.** Supported LNX and MAC profiles, physical Safari, energy and accessibility hardware, signed helper identity and entitlements, real device-only Keychain and filesystem behavior, controlled provider identities, independent security assessment and authorized hosting trials are separate prerequisites. Neither a physical device nor a provider account would by itself close incomplete systems code.
* **Creative.** Interaction, rendering, native controls, accessibility, fonts and visual fidelity stay with the separately authorized creative phase. Those decisions cannot repair an engine, capability or latency failure. No scope expansion follows from this handoff.

## Integrated verification

The [nine-lane adoption run](https://github.com/Formo-la/Formola/actions/runs/50437325973) predates the component changes. [Replay evidence](runs/6adf419e11d5f6d5ba7bffaee24e32fb1ca0fe6d639655dec86c1e5fc8affb8c.json) covers five downloaded archives, their content digests, 75 commands, the exact selection and four download cache hits. Contracts completed in 28 s and the run spanned 420 s with 971 allocated job seconds. A [later run](https://github.com/Formo-la/Formola/actions/runs/50438231592) exposed a partial Linux Rust installation and an Apple XCTest callback mismatch. An [isolated Rust home](https://github.com/Formo-la/Formola/actions/runs/50438453985) addresses the former. The portable assertion now propagates unexpected errors, checks the generated operation and still requires disconnection. Keep both failures in the record.

### Verified integration

[Run 50438801366](https://github.com/Formo-la/Formola/actions/runs/50438801366) passed on private main at `e45c95abdd188f196e0a7063077f98c6adb7a16a`, tree `c7418d8e0b43cbaa3847799600ab4a311de6838e`, against `ff5d922b4a8d1dbd5c08c837d84622a70b580c31`. A new clone rechecked ancestry, the mandate blob, the unchanged v2 contract tree, upstream Bible tag and snapshot, 270 archive hashes, minimal dependency graphs, formatting, all 512 lane combinations, negative controls, privacy and workflow syntax.

* All nine lanes ran. Contracts took 30 s, Mac 82 s, Rust 230 s, web 261 s, services 339 s and the aggregate 7 s. Four exact download cache hits, 382 s elapsed, 949 s allocated, 2,888,245,248 B peak sampled process tree. [PERF-06 comparison](../../tools/cost.py) returned no findings. This is one full hit run. Keep the previous failures and the absence of a matched miss distribution.
* The Mac job passed all 30 tests, including the unknown-operation case. The web job passed 20 browser tests, regenerated bindings once and measured 286,303 compressed Wasm bytes against 286,720. The two packaging passes use different documents. The new build / check / test steps took 27.36 / 2.79 / 24.94 s against 30.13 / 25.26 s for the old combined check / test. Splitting the commands eliminates regeneration but shows no material wall-time improvement here.
* The [replica replay](runs/simplify-replica.md#integrated-replay) includes six shaped trials after the last retry change. The worst 100-edit comparison was 1.304 s and encrypted bytes peaked at 96,208 per direction. The slower series and installed-client gate remain.
* Independent replay checked the GitHub digest and length of each ZIP, every JSON filename against its contents, input hashes against committed blobs and [the aggregate](../../tools/required.py) against all 76 recorded commands. It verified 110 CLI and 116 self-host file hashes and both unsigned package and executable hashes against producer receipts. Download the five archives before expiry through the run above. The receipt below preserves their identities after expiry. Only private source was published.

| Archive | GitHub ID | SHA-256 |
| --- | ---: | --- |
| evidence-services-1 | 17290325163 | `764132f4a9c554feb450efc4a83e8f344450ad7ceb296574285be1a6fc4b9eca` |
| unsigned-linux-web-1 | 17289477309 | `d8130fb2901a6759530565d8f3bff61aa931bb5998f4ebec2f3a764bfa426b13` |
| evidence-mac-1 | 17289407951 | `892f15c069fb87bc68a3891edae26f7f9f0cf042db2b2497cdd6ceab75a89aa8` |
| evidence-web-1 | 17289388054 | `d90ca744c62c825311cfa9845615d90d11f00075345af6d41ad4ddb07b0c4955` |
| evidence-rust-1 | 17289074145 | `809873f9cb906f82caf1e2e730dd045dd13a54753015cd415368687e90147e4a` |

### CLI checks after integration

Use the [earlier four-job method](runs/integration.md#fresh-cli-check) with [the instrumented runner](../../tools/feedback.py). This series used private tmpfs on shared Linux, Rust 1.100.1, default profiles, an empty target in each new archive and verified offline downloads. The archive of `ff5d922b4a8d1dbd5c08c837d84622a70b580c31` hashed to `d8a008e7fbc318757a79a5db8b60f22419bc073e56b628f637d292f9ff597379`. The next revision changed only a Swift test and evidence. The CLI inputs match.

| Trial | Fresh wall s | Child CPU s | Sampled peak RSS B | Repeat wall s | Repeat child CPU s | Repeat RSS B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 44.561 | 125.17 | 897609728 | 0.660 | 0.64 | 45703168 |
| 2 | 36.642 | 108.08 | 932954112 | 0.181 | 0.14 | 26275840 |
| 3 | 34.392 | 96.61 | 905887744 | 0.202 | 0.19 | 21618688 |

Fresh median / maximum / population SD were 36.642 / 44.561 / 4.361 s. Repeat values were 0.202 / 0.660 / 0.221 s. Each pair compiled 76 artifacts and rebuilt zero. The median exceeds 35 s. The [previous 19.477 s and 53.745 s medians](runs/integration.md#fresh-cli-check) remain relevant. The variation precludes attributing the change to a product regression from these runs alone.

Cargo timings for trials 2 and 3 put bundled SQLite at 16.27 and 17.15 s. The C build overlapped core metadata at 3.97 and 4.22 s. Store checks could begin only at 35.02 and 32.48 s. The final CLI units took 0.40 and 0.41 s. The [prior compiler controls](build-closure.md) still apply, including the host and target hash variants, the bundled library and its verified configuration. Preserve the 35 s check on the designated host. No change to the build profile or local cache policy follows from this sample.
