# Build on the systems revision

> Historical systems record. Use the [current qualification](../qualification/README.md) and [client handoff](../qualification/handoff.md) for the revised implementation.

Use the [verified source revisions, measurements and integration builds](results.md) with this guide. The [approved design](../genesis/design.md), [parity register](../genesis/parity.md), [work assignments](../genesis/work.md), [release claims](../genesis/claims.md) and [governance lock](../../governance/bible.lock) still govern. The [evidence record](evidence.md) separates implemented local behavior from the remaining product gates. These systems are for integration with synthetic workspaces. No distribution or enrollment decision follows from merging the code.

## Start a surface

1. Read [the contribution rules](../../AGENTS.md). Use Genesis 3.0.0 at `ccc1cdff0b18b646c34067ac0b4d8fe0bdc16a40` and Bible 4.0.0 at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61`. The first implementation commit `ca66f3e8bdb874ec591b4b29ece48845162bf13a` freezes the local command corpus. Always work on the same integration revision as the generated bindings and helper.
2. Install the [pinned toolchain](../../rust-toolchain.toml) using rustup, plus a C toolchain and Python 3.12. On Linux use a private local directory. Keep deployment, provider and Git credentials out of client and service checks.
3. Build the surface's own dependency path. Use the native commands below first. The [CLI guide](../../apps/cli/README.md) has a complete offline example and setup, backup and recovery instructions. The [independent process test](../../tests/headless.py) shows the actual LF framing and independent writer, with a disposable workspace.
4. Use [the Core scenario](../genesis/fixtures.md) under `workspace sample --synthetic`. The [portable copy](../../crates/formola-store/fixtures/core-v2.jsonl) exercises native and browser import. Each real import forks identity and invalidates old handles. Never copy simulated GitHub evidence into a live connection.
5. Run the surface's [renderer and accessibility comparison](../genesis/research/comparison.md) before implementing a product shell. Preserve the [design reconciliation](../genesis/parity.md), [wording](../genesis/language.md) and [remaining canvas work](../genesis/handoff.md). This revision contains no production design system, terminal experience, native window, marketing page or brand asset.

```sh
python3 -m venv .local/validation
. .local/validation/bin/activate
python3 -m pip install jsonschema==4.26.0 psutil==7.2.2
python3 tools/check.py
rustup show active-toolchain
cargo build --locked -p formola-cli -p formola-store --bin formola --example independent
python3 tests/headless.py
cargo run --locked -p formola-core --example embedded
cargo test --locked
python3 tools/audit.py --graph
python3 tools/package.py cli
```

The last command builds an unsigned Linux archive in `.local/artifacts`. It records hashes and measured sizes in `.local/evidence`. Check `SHA256SUMS` after unpacking into a private directory. On macOS build the helper for the target Mac, verify and sign that native binary, then sign the enclosing bundle. The Linux archive cannot supply a Mac executable. A separate `python3 tools/package.py self-host` builds the relay distribution. The CLI contains no service runtime. Package commands require the compiler's standard library copyright file and GNU binutils.

## Choose the integration boundary

| Path | Consumer contract | Behavior to preserve |
| --- | --- | --- |
| Embedded Rust, W1 and W2 | [Core types](../../crates/formola-core/README.md), [durable writer](../../crates/formola-store/README.md), [consumer](../../crates/formola-store/examples/independent.rs) | Keep one connection per owning thread. Return local success only after the transaction and continuity update. Do not serialize a trusted context into a peer message. |
| Local CLI, private helper and future terminal, W3 to W5 | [Local v2](../../contracts/local/v2/README.md), [protocol](../../crates/formola-protocol/src/lib.rs), [Swift package](../../apps/mac/README.md) | Use piped child IPC or trusted embedding. Negotiate features before opening for edits. Follow change cursors and cancel controls. Do not treat a local same-user process as a sandbox. |
| Browser, W6 and W7 | [Wasm and Effect](../../apps/web/README.md), [bindings](../../crates/formola-web/src/lib.rs) | Call the public Effect client. Never open the store directly for a quick UI update. Handle pending, interrupted, persistence refusal, origin loss, version mismatch and export. Keep enrollment off. |
| Encrypted replicas, W8 | [Pairing, checkpoints and recovery](../../crates/formola-sync/README.md), [wire examples](../../contracts/sync/README.md), [process proof](../../crates/formola-sync/src/e2e.rs) | Drive triggers and the trusted session outside UI executors. Only loopback transports and synthetic secrets are qualified. Require verified external key custody before real enrollment. |
| Relay and account, W9 and W12 | [Service builds and tests](../../services/README.md), [hosted messages](../../contracts/hosted/README.md), [self-host operator](../../services/self-host/README.md) | Keep directory authentication, membership and issue access separate. A slot, account or relay credential alone cannot decrypt the workspace. Production admission is closed. |
| Powers and machine access, W10 | [GitHub](../../integrations/github/README.md), [broker](../../integrations/powers/README.md), [machine v1](../../contracts/machine/v1/README.md), [test clients](../../integrations/powers/CHECKS.md) | Start off. Distinguish exact proposal, disclosure and effect grants. Preserve Stop, independent review and receipt reconciliation. Do not expose the registry or the unrestricted CLI to a delegated client. |
| Chosen public copies, W13 | [Local client](../../integrations/publication/src/lib.rs), [server allowlist](../../services/publication/src/contract.ts) and [synthetic consumer](../../integrations/publication/tests/workflow.rs) | Present the exact projection, recipient, sharing implications and expiry separately from encrypted sync. Publishing, count badges, withdrawal and editing the local issue are distinct actions. The interface owner must render private images locally from reviewed fields with no upload. The PNG probe is synthetic. No production renderer ships here. |

## Maintain one state model

Use the operations actually negotiated, including when a schema catalogs a reserved capability. Unknown meanings must stop the affected action. All issue changes enter the same Rust state machine. The [SQLite adapter](../../crates/formola-store/src/database.rs) and [IndexedDB host](../../apps/web/src/database.ts) own durability. Neither is a second reducer. The wire layer consumes a generated method and field table. Cargo verifies schema and table hashes at compile time. The contract gate reproduces the table from the frozen schema. Any command change must update its schema, fixtures, digests, typed readers, negative tests and applicable protocol version together. Use the exact schema SHA-256 in the Swift handshake. The machine schema has its own digest. Never follow code or schema URLs from peers.

Keep selection by UUID, filters, focus and unsaved text in the shell. Treat a revision as opaque. Persist the operation ID and submitted intent together across transport loss. Distinguish refusal from unknown outcome before retrying. For each disputed field show the alternatives and pass its current observed digest after explicit selection. Accept a new revision only with a new deliberate intent. Requery on invalidation. Continue after empty scan pages and use `issue.count` when necessary. Browser storage can be evicted. Never promise recovery without a verified backup or independent synchronized copy. Surface purge limits and local retention review to the person.

Use `changes.list` as a resumable pull stream. Bridge notifications to a refetch. A file event, change cursor, successful subprocess exit, relay receipt and durable local receipt carry different information. Do not synthesize completion from a signal. W8 to W13 Rust APIs and Worker entry points are deliberately separated from the default helper. Keep user access to live signing, enrollment, GitHub, external publication and managed peers unavailable until their credential, operator and independent-review gates are satisfied.

## Verify an affected change

- `python3 tools/check.py --graph` checks the pin, links, schemas, fixtures, selection closure, negative controls and first-party Rust layer rules. Use `git diff --name-only --no-renames BASE HEAD | python3 tools/check.py --paths` to inspect affected lanes. An unknown path includes every lane.
- `python3 tools/lane.py rust` runs local, sync, publication-client and optional adapter checks, and the Mac model's account journeys. Those need Swift 6 on the path and the tools of the service lanes. First install [the Python SDK test lock](../../contracts/extensions/probes/python-3.12.txt) with pip. Install Git and Node 24.22.3 for supervised and independent clients. The run includes credential-free loopback tests. `python3 tools/lane.py rust --lanes '["native"]'` is the local closure for quick work on that check alone.
- For browser and service lanes use `rustup target add wasm32-unknown-unknown`, wasm-bindgen 0.2.130 and Node 24.22.3. Set `CHROMIUM_PATH` to a local Chromium binary. Use `python3 tools/lane.py web` and `python3 tools/lane.py services`. Both install exact locked dependencies. The service lane uses test-only bindings and explicit staging dry runs. Never supply production credentials.
- `python3 tools/lane.py mac` builds the helper separately and runs the Swift process tests. macOS qualification additionally requires a real supported Mac, signed application, selected SDK and human review.
- `bash tools/dependencies.sh` verifies cargo-deny 0.22.3 on Linux and enforces [the dependency policy](../../deny.toml). `python3 tools/audit.py` checks all tracked inputs for accidental credentials, local paths, unreviewed registries and generated products. Review results manually. A pattern check cannot prove that no secret exists.

The [workflow](../../.github/workflows/check.yml) selects affected groups, runs a scheduled comprehensive check and requires successful selected results. When relay and sync are selected together, CI runs sync on the service runner to reuse the native relay and provider build. Standalone local groups retain the commands above. A missing result is a failure. Avoid disabling a check to resolve a slow or unsupported platform. Additional measurement and release review are in [the evidence record](evidence.md).
