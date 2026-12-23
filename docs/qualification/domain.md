# Local domain and independent readers

The tested local path can create and edit issues, preserve a conflicting title through migration, page a plan, restore a selected tree and reconcile a lost reply. Local qualification alone cannot clear a shell or enrollment. The Rust helpers for draft handling and copy preview have no new wire surface.

## Scope and ownership

The independent review started at `fd4e1fcf1cb9074270fff9e1212dea0a56473bf3` with [Genesis 3.0.0](../genesis/README.md) and [Bible 4.0.0](https://github.com/Formo-la/Bible/blob/2f8ce11cd1853f8b848bcc50eb3c79074b17eb61/BIBLE.md) at `2f8ce11cd1853f8b848bcc50eb3c79074b17eb61`. The initial `python3 tools/check.py` passed. The reviewed local v2 schema SHA-256 was `b78f7d1185d40939477ab387f36b9dfa6401ab7b018a572f4afec41313ef0dee`.

The independent reviewer owned this record, [domain tests](../../crates/formola-core/tests/domain.rs) and [the cross-consumer workflow](../../tests/qualification.py). The integration owner extended that assignment to reducer repairs, pure Rust helpers and [direct store tests](../../crates/formola-store/tests/workflow.rs). The integration owner retained ownership of SQLite, query refactoring, shared contracts and combined verification. Only local synthetic records were used. No credentials, product graphics or external writes were needed.

The [work packages](../genesis/work.md), [storage requirements](../genesis/storage.md), [contract](../genesis/contract.md), [replay rules](../genesis/replication.md) and [fixtures](../genesis/fixtures.md) defined expected outcomes. Applicable review rules include CORE-01 through CORE-05, AG-01 through AG-04, PIN-01 and PIN-02, RS-01 through RS-05, SE-01 through SE-05, SE-08, SE-09, QA-07 and PRIV-01 through PRIV-05. Release costs, supported host evidence, security review and operator rights need their own records.

## Challenge the previous tests

| Original weakness or reproduced failure | Correction and executable evidence |
| --- | --- |
| The allocation test covered the forward formula. Rewinding the ordinal in a shared checkpoint to zero let writer 1 issue COR-203 twice. | The core inverts the triangular block and checks each active and retired key against its serial and ordinal. `checkpoint_cannot_rewind_allocations_or_reissue_retired_keys` crosses a block, revokes a writer and checks a retired key. |
| Checkpoints discard receipts and events. A different edit reusing the creation operation of COR-1 kept the same tag for changed content. | The reducer rejects operation IDs still present on touched records. `checkpoint_must_not_accept_changed_intent_for_a_surviving_tag` exercises local apply and authenticated replay. This check cannot reconstruct discarded historical operations. The host still enforces replay watermarks. |
| A checkpoint could create a reply cycle or substitute an arbitrary deletion group. | Check that replies point backward and that the group is the selected tombstone. Walk legacy chains lacking creation positions without recursion. `invalid_checkpoint_cannot_forge_discussion_or_trash_links` changes exactly those relationships. |
| A child created or moved concurrently with deletion stayed visible but adding its own child returned absent. | Require a live destination and stop at a hidden ancestor. `unseen_child_can_still_be_planned_after_ancestor_deletion` checks both readers before and after restore. Cycle creation remains rejected. |
| A late restore after comment retirement revived a live row with no content. Accepting an old cut could also restore the original plaintext. | Refuse writes to retired placeholders before reduction. Reject a replacement cut unless it retains the placeholder or retires it with the parent. `owner_retirement_scrubs_payloads_and_a_late_restore_cannot_revive_a_placeholder` checks the entire serialized state, surviving receipts, reply placeholder, rejected replay and portable bytes. This is logical retirement. |
| Replay accepted a new comment with a forged issue key. The resulting record violated the empty-key rule in full validation. | `comment_replay_cannot_inject_an_issue_key` requires the malformed event to fail before mutation, then accepts the unmodified event under the same operation ID. |
| Comparing two reducers could miss the same lost update. The old three-writer test compared permutations before resolution. | `a_third_edit_survives_a_simultaneous_choice_and_duplicate_delivery` checks explicit surviving values A and C, due date and priority, stale revision and stale digest, duplicate delivery and rehydration. |
| The original single-issue headless path left ranking, child receipts, exact counts and deletion scope largely to the producer. | The Python workflow checks fixed keys and six status counts, numeric and UUID order, rank rewrite rollback, multibyte selection, stale preview, plan membership, reply and reaction restoration. It recomputes observation and scope digests and the export trailer independently. A separate Rust example writes to the open store. The CLI, private child and a Python parser independently read the result. |
| A proposed incremental workspace edit omitted cycle assignments outside its working set. A newly public backup decoder accepted unvalidated prefix lengths before slicing. | The storage owner preserved the core check against any non-null cycle assignment and guarded prefix validation. Another open handle now learns an external rename on its next local issue write. The workflow tests the only cycle assignment in Trash. `recovery_refuses_unchecked_prefixes` tests malformed direct Rust inputs. |

## Requirement status

Each result applies to the named non-visual boundary. A partial row identifies an outstanding implementation or verification limit. The F identifiers here refer to the profile. The B, C, E, G, I, P and T identifiers refer to the parity register.

| Authority | Result and boundary |
| --- | --- |
| Profile F-01 through F-04, W1, W2, W3 | Local prefix verified with synthetic data. Direct embedding, scripting and private pipes share the writer. Restore and import fork identity. Full interactive journeys, publishing rights, sync and external integrations have separate gates. |
| ARC-01, ARC-02, SE-01, SE-08, RS-01 to RS-03 | Verified on the local Rust path. [Typed commands](../../crates/formola-core/src/embedding.rs) lower to the same reducer. [SQLite pages](../../crates/formola-store/src/pages.rs) choose a dependency set. [Core reads](../../crates/formola-core/src/read.rs) own ordering rules, exact search and continuation semantics. SQL ordering and predicates are physical projections checked against independent expected values and complete core scans. No dependency was added. |
| ARC-03, ARC-04, ARC-06, QA-07 | Private stdio, external Rust writer, direct read and restart exercised on Linux with optional integrations absent. The Mac host and target comparisons require separate evidence. |
| ARC-05, DATA-05 | Outside the native proof. A pure Rust pass says nothing about IndexedDB completion, eviction, browser lifecycle, rollback or offline startup. See [browser host](../../apps/web/README.md). |
| DATA-01, DATA-02, B-01, B-02, B-04, B-06, B-07 | Local capture, status, priorities, checked dates, UTF-8, tied numeric ranks, forest projection, Discussion, reactions and restart exercised. Day labels, visual rails and local-zone presentation remain shell work. |
| DATA-03, SE-03, SE-04 | Local transactions and visibility across separate handles exercised. [Store tests](../../crates/formola-store/src/tests.rs) cover cancellation, corruption, lock and floor handling. A process test cannot certify the underlying disk, OS or power-loss behavior. |
| DATA-04, SE-05 | Partial. The migration fixture preserves conflicting candidates. Portable import creates fresh revisions, retains keys and verifies references and digest. The restored backup had a new local owner, preserved historical authors and issue keys and no copied receipt. Portable JSONL has a 128 MiB total limit. A general previous-major read/export interface remains unverified. |
| G-07 | Verified on a trusted Rust snapshot. The test checks exact Markdown, displayed PR summary, omission of internal fields and unchosen comments, stale child revision, provisional search hits and bounded history. It excludes platform clipboard operations. |
| DATA-06, B-09, T-01 | Local key continuity, fork namespace, checked arithmetic, serial boundaries and stale cut rejection tested. A complete device clone is outside installation-floor protection. Shared issuance still requires the enrollment gates. |
| E-04 | Verified observed scope, stale refusal and restoration of the same issues and attached discussion. Remaining retention limits apply. |
| DATA-07, T-11 | Partial. Preview, stale scope, exact grouped changes, Trash, restore, grace boundary, retired identity and logical content removal exercised. At `a0a8177` the retired map preserved identity and key only. New markers at `7bdf255` retain life tags and a cut sequence. Legacy reservations remain readable without inferring those missing values. Physical erasure and a production continuous-clock source are outside this proof. |
| B-03, B-05, B-08 | Verified local person assignment, checked cycle bounds, schedule protection for hidden assignments and palette tokens. |
| DATA-08, P-04, T-18, T-19 | Partial. Core and transfer tests cover person binding, owner checks, inactive people and disabled imported policy. Complete device settings and repository policy lifecycle are separate from those verified fields. |
| DATA-09, E-02, T-08 | Partial. A trusted Rust session serializes title and description edits. It groups adjacent confirmed typing, keeps later text through an acknowledgement, supports conditional inverse writes and retains a rejected draft. Shell lifecycle wiring and reconstruction of grouped display history after restarting a client are absent. |
| API-01, API-03, API-04, SE-09, G-06 | Local write and retry behavior verified, including child outcomes, stale refusal and absent receipts after refusal. W3 accepts scoped local commands. Version, framing, limits, exit codes and interruption have [headless checks](../../tests/headless.py). A same-user executable retains OS authority. |
| API-02 | Partial. The extensible response schema alone cannot establish per-method semantic validity. Use the operation-specific checks and negotiate supported methods. |
| API-05 | Independent local denials only. The [machine contract](../../contracts/machine/v1/README.md), process containment and recipient grants need distinct tests. |
| API-06, C-05, T-17 | Local views checked for exact counts or explicit unknown totals, non-overlapping results, stable grouping, empty continuation, lowercasing, alternate matches and invalidation. `a_late_provisional_match_survives_empty_and_short_pages` checks six specified hits beyond the first hundred records. Cost qualification is separate. |
| SY-02, I-01, T-09 | Candidate decisions exercised with real reducer events and synthetic authenticated contexts. Convergence here assumes the same cut, checked bindings and valid causal delivery. This does not establish encrypted transport, key custody or authorization of an external peer. |

## Use the verified paths

[The direct SQLite tests](../../crates/formola-store/tests/workflow.rs) are executable examples of both Rust helpers. They take verified in-process inputs. The host owns timing, navigation and consent.

1. Keep one [Draft](../../crates/formola-core/src/draft.rs) for one issue, principal, device and editing session. Open it with the current incarnation and a fresh `issue.get`. Supply composition state, complete title or description and monotonic milliseconds to `input`. The caller must retain input rejected at the 256 KiB draft boundary. Smaller invalid edits remain available for correction.
2. Supply a fresh operation ID to `submit`. Only a returned request should reach `issue.update`. Submit queued edits after each acknowledgement and block controlled close until `settled`. A two-second pause uses the same monotonic clock. Enter submits only a title. Escape drops unsent input. Forced exit can lose edits.
3. Call `acknowledge` with a matching durable receipt. Use `rejected` only for an unchanged outcome. On a lost response keep `pending`, reopen and look up the original operation. An absent receipt while the writer may still be running leaves the outcome uncertain. Reuse the exact request for any retry. On external change or stale revision preserve the draft for comparison and start a fresh session after review. Disputed fields require an explicit observed choice.
4. Present the returned `EditGroup` for adjacent updates of the same field. The last sequence has ordinal zero for a single issue edit. `inverse` produces another conditional request under a new operation ID. Check its outcome independently. Never collapse the writes in `changes.list`.
5. For an explicit local copy, pass a verified person context, issue ID, revision and the reviewed head to [State::copy_preview](../../crates/formola-core/src/preview.rs). Markdown includes the displayed title, description and direct plan. `ForAi` adds branch, PR summaries and the newest 1 to 100 retained changes by field name. Inspect `provisional`, `history_truncated` and the exact text. Output above 256 KiB fails. The example uses a complete snapshot from `Workspace::state`, subject to its size limit. Very large stores can exceed that limit. The helper accesses neither clipboard nor network. Free text can contain sensitive data. A person must review it before transfer.

New local receipts for a multi-issue move, delete or restore include `children` with issue ID, key, revision and changed field names for each additional issue. Keep accepting old receipts without this optional field. No issue title, description or comment body is added to receipts. The local v2 envelope, transport and schema digest are unchanged. The [Python reader](../../tests/qualification.py) checks the extra results and still reconciles the original operation across handles.

## Repeat the review

Use the pinned Rust toolchain and Python from the repository root. Keep the CLI and independent writer in the same build profile. The Python test uses a temporary home and removes its fixtures on exit. It adds no separate CI job or build dependency to the [native lane](../../tools/lane.py).

```sh
python3 tools/check.py
python3 tools/audit.py --graph
cargo fmt -p formola-core -p formola-store -- --check
cargo test --locked -p formola-core -p formola-store --test domain --test workflow
cargo clippy --locked -p formola-core -p formola-store --all-targets --no-deps -- -D warnings
cargo build --locked -p formola-cli -p formola-store --bin formola --example independent
python3 tests/qualification.py
```

The initial release-binary workflow on `fd4e1fc` passed before adding the child receipt and hidden cycle assertions. The allocation, replay, discussion and planning counterexamples failed against the original reducer. The forged comment key and old cut adoption also succeeded unexpectedly at `a0a8177`. On `a0a8177` plus the two recovery tests in this record, 32 domain tests and four SQLite workflow tests passed on Linux. This run used the locked development build with one build worker and debug information disabled. It measures behavior only. It is separate from clean-checkout, benchmark, browser and release qualification.

The independent rerun used `f143d12` plus the comment and recovery changes integrated as `a835587`. All 33 domain and four SQLite workflow tests passed, along with formatting and Clippy with warnings denied. The matched CLI and independent Rust writer build passed the Python workflow with the child receipt and hidden cycle assertions enabled. The pin, fixture and negative controls passed. The audit screened 330 tracked inputs and verified 270 cached crate archives against the lock. The resolved graphs contained 27 core, 15 protocol, 49 store and 55 CLI packages, counting each graph independently.

## Retired targets

An additional two-peer release check used the same synthetic pair and event transport helper as [the domain suite](../../crates/formola-core/tests/domain.rs). Reserve ID 50 on the recipient first with a historical issue key `OLD-1` and separately with an empty historical comment reservation. On the sender move issue 11 under issue 10. Change only the emitted placement parent to ID 50 and submit to the authenticated domain replay entry point. The `dd41374` build accepted both, reproducing the missing type check. The `6ef5494` build accepted the historical issue and rejected the historical comment, left the rejected recipient byte-equivalent under JSON serialization and passed validation. This probes the domain's treatment of a malformed authenticated peer payload. It implies no way to alter transport ciphertext.
