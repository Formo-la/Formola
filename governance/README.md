# Verify the Bible pin

The source for shared guidance is [the Bible at the adopted commit](https://github.com/Formo-la/Bible/blob/335584330517f275df1e85d7f8cee3266f02ddcd/BIBLE.md). The [lock](bible.lock) records tag `bible-v6.0.0`, the full commit and the SHA-256 digest of the snapshot. Formola owns the [adoption profile](../docs/genesis/README.md) separately. Its revision is the project commit under review.

Use [the offline entry point](snapshot/BIBLE.md) for routine work. The [snapshot](snapshot/README.md) is a read-only copy of upstream guidance. Its files have the same paths and bytes as the selected source. It is excluded from the product runtime.

## Verify offline

From the project root run `python3 tools/check.py --pin-only`. The [same check](../tools/check.py) runs in preflight and CI. It verifies the reviewed source, tag, commit, format, profile, complete path set and content digest. An altered lock cannot approve itself.

During adoption run `python3 tools/check.py --upstream ../Bible` against an independently fetched checkout of the named origin with the release tag. This compares the peeled tag, all selected tree paths, file modes and Git blob bytes. Verify private remote ownership separately. Installed users need neither the source repository nor Python.

## Adopt a revision

Follow [PIN-01 and PIN-02](snapshot/chapters/agents.md). Resolve the tag in a trusted source checkout, compare its full commit to the lock and independently compare the selected Git blobs with the snapshot. Record differences in rules and profile assumptions. Update the lock, exact snapshot, onboarding and affected links in one reviewed project change. Retain the previous revision until review completes. An upstream release never switches a task's pin automatically.

## Adoption for Genesis 2

On 18 December 2026 the integration review moved from `bible-v2.0.0` to `bible-v3.0.0`. Lock format 2 and all 13 paths remain stable. The [upstream change](snapshot/CHANGES.md) separates visual defaults from binding outcomes. The [profile](../docs/genesis/README.md) applies UI-05 to UI-07 and records limited exceptions. Recheck UI-02 to UI-04, AI-01 and PRIV-01 with the new fixtures before shipping. No installed workflow or existing executable product needs migration at this documentation base. W0 owns automation. The prior adoption remains reproducible at `genesis-v1.0.0`.

## Adoption for Genesis 3

On 18 December 2026 the project adopted `bible-v4.0.0` from `bible-v3.0.0`. The prior tag, profile and digest remain reproducible at `genesis-v2.0.0`. All 13 paths and format 2 remain unchanged. The [change record](snapshot/CHANGES.md) adds five binding rules and one default. The [foundation trace](../docs/genesis/foundation.md) assigns host fit, safe preferences, one semantic authority, machine access and independent failure tests. The Effect mandate, privacy rules and existing IDs remain in force. W0 checks the new pin and boundaries. No existing application state requires conversion. Revert adoption only as a reviewed unit including instructions, profile, lock and snapshot.

## Adopt Bible 5

On 19 December 2026 [the release](https://github.com/Formo-la/Bible/releases/tag/bible-v5.0.0) superseded edition 4 for current systems work. Genesis 3 and earlier [evidence](../docs/qualification/runs/integration.md) retain their original governing revisions in history. No runtime, data, protocol, schema or budget changes follow from this adoption.

[SE-10 and AG-05](snapshot/CHANGES.md) add review and continuity obligations. AG-03 preserves serial ownership. The [project tracker](../docs/qualification/resume.md) replaces mandatory issue creation for this work. Two independent replacements used a fresh checkout of `5d4fa9434248ad82ef7e1d8cd466a0cd69c22546`. One started at the tracker. The other used the root README with no hosted tracker. Both recovered the exact mandate, verified baseline, coordinator, exclusions and next steps. Both ran pin and contract checks. A disposable process was terminated after leaving an unreviewed candidate. A synthetic ledger recorded an accepted operation with a lost reply. Both readers preserved the candidate and found the existing receipt without retry. The offline reader lacked Cargo on its default path. The second ran the graph check with the pinned toolchain.

Revert a pin only by restoring the entire previously reviewed adoption, including its executable policy. Preserve the tracker and recheck all open work under the restored rules.

## Adopt Bible 5.1

On 21 December 2026 [5.1.0](https://github.com/Formo-la/Bible/releases/tag/bible-v5.1.0) carries forward all 70 rules and adds [UI-11](snapshot/chapters/interaction.md#adapt-to-a-host). The [integration owner](../docs/qualification/resume.md) applies it to the current consolidation. Preserve the approved canvas and native behavior. Verify a changed shared default against its Mac mapping, including a stale output. Keep layout, window, keyboard, font fallback and accessibility with the host. Apply SE-08 and SE-10 to preset execution, page totals and nested plan reads. Keep the existing AG-05 tracker, interruption test route and QA-06 budgets. The original Genesis release and its evidence remain historical.

## Adopt Bible 5.2

On 23 December 2026 [5.2.0](https://github.com/Formo-la/Bible/releases/tag/bible-v5.2.0) keeps all 71 rule identities. Apply SE-01/03/07/08/10 and QA-06/07 to active changes, including account and sync consumers. The [interface contract](../docs/qualification/interface.md#recovery-after-pr-29) assigns state and the [installed draft operation](../docs/qualification/drafts.md) hides receipt coordination. Preserve decision 60's host clock exception and the stricter release gates. Reproduce the checks from the [tracker](../docs/qualification/resume.md). This pin changes no workspace format or runtime dependency.

On 23 December 2026 [6.0.0](https://github.com/Formo-la/Bible/releases/tag/bible-v6.0.0) adds binding Journey Before Implementation to the profile. Independent review challenges necessity and experience as well as technical design on consequential changes. Use the existing [journey record](../docs/qualification/account-journeys.md) for the active redesign. Keep missing evidence explicit. The same 71 identities and format 2 remain in force.

On 23 December 2026 [6.1.0](https://github.com/Formo-la/Bible/releases/tag/bible-v6.1.0) clarifies UI-04 and QA-02. Reviewed the five changed files against 6.0.0, preserving all 71 identifiers. The [account scenarios](../docs/qualification/account-journeys.md#required-outcomes-after-dev91) supersede earlier acceptance of a manually ferried device request. Keep that fallback separate. Verify the intended participants, start state, ordinary path and exclusions without test assistance replacing a product step.
