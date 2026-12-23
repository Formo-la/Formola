# Replay one workspace

These are input and observation specifications for W0. Freeze machine-readable vectors in the next phase. No live accounts, credentials, people, repository writes or notifications belong in a fixture.

## Core at the checkpoint

Use a fixed display date of 18 December 2026. Names are synthetic labels for five distinct people, ME (current person), QA, DX, UI and OP. Only ME is bound to the local device. QA, DX, UI and OP are historical people without current devices. Their existing assignments and contributions remain visible. Use a verified test rebind before a new assignment. New assignments to inactive people require a verified device binding. The eight rows are an existing workspace with numbers through 128 allocated. Lower unused numbers are retired. Preserve immutable UUIDs as the primary references. A new empty Core creates COR-1 first.

| Key | Title | Status | Priority | Assignee | Due |
| --- | --- | --- | --- | --- | --- |
| COR-128 | Sync conflicts when editing offline on two devices | In progress | Urgent | ME | 2026-12-18 |
| COR-127 | Show who last changed the title | In review | High | UI | 2026-12-19 |
| COR-126 | Record two disconnected edits | Done | Medium | QA | none |
| COR-125 | Keep both versions after reconnect | Todo | High | ME | 2026-12-16 |
| COR-124 | Add a keyboard route to compare edits | Todo | Low | DX | none |
| COR-123 | Restore focus after capture | In progress | Medium | UI | none |
| COR-122 | Check the relay quota warning | Backlog | None | OP | none |
| COR-121 | Review terminal color fallback | Backlog | None | none | none |

COR-128 has body "Edit the title on both devices. Reconnect in reverse order." Label it Sync. Its Plan is 126, 125, 124 in that order. Show "1 of 3 planned done". QA comments "Both edits are ready." ME replies "Check the recovered title." QA adds one +1 to that reply. In simulated `formola/desktop`, opening pull request #482 moved 128 to In review. ME then set In progress. A repeated observation leaves that override intact. Never contact a real repository to populate a sample.

| View | Expected projection before further edits |
| --- | --- |
| All open | 7, grouped 2 In progress, 1 In review, 2 Todo, 2 Backlog |
| Mine / Urgent | 2 (128, 125) / 1 (128) |
| Show done | 8 visible, including 126. Canceled separately has 0. |
| New independent variant | Set 121 to Canceled. Expect 6 open, 1 Done, 1 Canceled. Restore the base before the next case. |

Keep Cycles off. A separate variant starts Cycle 1 on 7 December, ending 20 December inclusive. Assign only 128 and 125. Crossing midnight must neither complete nor silently move work.

## Compare the transitions

Use independent copies and stub effects. Numbers below abbreviate keys. Record full IDs, versions, device, event, causal parents, authorization and receipt in executable vectors. Keep statuses, filters and count changes observable across [local v2](contract.md).

| Vector and owner | Operation and interruption | Expected evidence |
| --- | --- | --- |
| Local, W0 to W4 | New workspace. Submit a title, interrupt after commit, retry the identical envelope. Save a priority change. Apply Done from a second client using the earlier revision. | One Todo with one immutable key. Reject the stale request and keep its draft. Reread and explicitly reapply. Done survives restart and leaves open results. |
| Edit, W2 and W5 | Compose text, pause mid-composition, cancel. Commit once after composition ends, then blur and close. Inject disk full on the next save. | No partial input, duplicate commit or success after failure. Copy the retained draft. |
| Plan, W2 and W8 | Delete 128 with the observed subtree, retry, Undo. Race a new child and a title edit. Rejoin before and after the purge boundary. | Four affected issues including Done, three open removed, four open left before the race. Restore once. No silent loss of unseen work or resurrection from retired IDs. |
| Conflict, W8 | Concurrent titles A and B plus independent priority Low. Deliver in both orders and twice. Edit the due date. Choose a title while C arrives. | Same alternatives, provisional display and Low. Date edit succeeds. Never drop C through a stale choice. |
| GitHub, W10 | On a fresh issue grant a branch, observe a matching open, race a second pull request, merge the first then the last. Lose one receipt. | In review once per qualifying transition, Done only on final eligible merge. Check #482 replay separately. No blind duplicate post. |
| Trust, W8 to W13 | Authenticate an unpaired device. Refuse a word comparison, revoke an active device, interrupt recovery. Publish title only, then delete locally and unpublish separately. | No plaintext from sign-in or failed pairing. Check future epoch exclusion and recovery floor. No body in page, image or logs. Delete leaves the public copy until explicitly withdrawn or expired. |

## Separate the samples

The first-run sample is a user-requested, visibly labeled, removable workspace with fresh IDs. Never preload it into a live workspace. Simulated history is inert and labeled. No external effects. Rename before offering sync or publication and then require the normal grants. Never replay simulated events into a live integration.

Keep Community hall solely for layout, right-to-left, translation and plain-language regression. Its six Todo titles are "Reserve the rehearsal room", "Confirm wheelchair access at the east entrance", "Print the bilingual welcome signs", "Replace the folding table near the main stage before the neighborhood supper", "تأكيد موعد التسليم" and "Send the volunteer schedule". "Collect the spare keys" is Done. In the [historical comparison](study.html) Open meant Todo. Test isolated bidirectional rendering, text selection, exact copy, truncation recovery and full spoken names.

## Own one outcome corpus

W0 owns the language-neutral local v2 examples. Freeze a manifest of schema and vector digests, initial record facts, injected facts including time, generated IDs and actor rights, ordered requests, interleavings, reached commit points, result or typed error, final canonical projection and permitted disclosures. Use the [contract examples](contract.md) and Core above as named inputs. Version changed expectations. Never regenerate expected results from a candidate under test.

| Vector | Paired acceptance and rejection |
| --- | --- |
| V1 · Compatibility | Accept v2.0 with an unknown optional result hint. Reject incompatible majors, unsupported required methods, digest substitution and a v1 writer before any effect. Check a legacy export remains readable under its explicit rules. |
| V2 · Authority | Carry the documented Done patch against 128 into a matching fixture. Expect six open. Repeat the op after losing the receipt and get exactly one transition. Reuse with a different patch and expect `op_reused`. In fresh copies deny a revoked principal and a stale base separately. No unauthorized fields or count leaks. |
| V3 · Conflict | Branch from the Conflict vector. With A and B visible resolve to A supplying the observed digest for both tags. Keep C if it arrives concurrently after resolution. If C has already advanced the local revision, reject the stale request, show the new alternatives and require fresh review. Rebuild counts from the same state. |
| V4 · Interruption | Cancel before admission, between validation and commit, during commit and after durable write before response. Require unchanged on confirmed cancellation, otherwise a known receipt or explicit uncertainty followed by reconciliation. An abort after browser request success must leave no receipt. |
| V5 · Containment | Remove credentials, stall an optional helper, refuse the account, block network and corrupt a projection independently. For a damaged derivative require a verified rebuild first. Reopen and complete Local. On authoritative corruption stop writes and recover under DATA-04. Compare a minimal build with the fully linked build with Powers off. Deny a missing required format rather than discarding records. |
| V6 · Delegation | W10 extends the corpus with machine v1 and MCP transcripts. Preview title only. Attempt description read, review, progress, extra field, changed issue, same-CA substitute, expired peer and confused session. Check non-disclosure and unchanged state. On a fresh grant disclose current In progress status and separately approve review and three progress comments. Lose a progress reply, retrieve the post-comment issue revision and request review against it. Expect the same receipt and no second debit on an exact retry. Expect `op_reused` for changed intent under the same reference. After two more approved comments, refuse a fourth. Reuse peer IDs in a second grant and confirm unrelated receipts remain inaccessible and causal IDs distinct. Verify the downstream send is held even on a second device. Interrupt an approved write and reconcile via the trusted controller. |

Replay the pure subset in an independent Rust caller and Wasm binding. Compare the durable subset in an external store consumer, stdio client and browser adapter, substituting only host-specific durability labels and injected facts. For each optional method check unsupported and authorized paths separately. Preserve every comparable ID, tag, error, cursor and count. Have a second author mutate a client to classify Canceled as open, silently accept stale writes or assert success on abort. The comparison must reject it and identify the first differing fact. Inspect actual records after restart with an independent reader. Cached screen state cannot prove persistence.

## Repeat the host task

[R](research/comparison.md) uses a disposable list with no product logic. On the joined shell repeat with Core and the same [Local vector](work.md), including keyboard capture and focused edit. Select 128, expose the five tools in order, change priority and inspect the status. For the priority case choose High. Recheck Mine (two) and Urgent (zero) on the otherwise unmodified checkpoint, then race an edit and recover. Test default, compact or plain terminal marks, OS changes and reset in turn. Retain target, draft, focus and authority on reflow. Confirm the same readable status and recovery action through real assistive technology. Verify disabling Powers prevents disclosure on every path.
