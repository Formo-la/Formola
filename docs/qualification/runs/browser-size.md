# Cycle windows inside the browser budget

22 December 2026, from main `0422c3f`. Owner direction: return `cycleWindows` from every host, keep the 280 KiB PERF-01 Wasm limit, and prefer simpler code to size tricks. Applies PERF-01, CORE-01, SE-08, SE-10 and API-06. No contract parameter, schema, digest, dependency, build flag or limit changed.

## Result

| Browser module | Raw | Gzip | Under 286,720 |
| --- | --- | --- | --- |
| Main, windows omitted | 892,212 | 286,461 | 259 |
| Windows restored in plain form, nothing else changed | 894,083 | 287,092 | over by 372 |
| One JSON reader, cascades without sorts | 877,780 | 284,137 | 2,583 |
| Temporary trees and sorts removed | 844,145 | 278,551 | 8,169 |
| Flat maps decoded directly | 832,396 | 275,750 | 10,970 |
| Final | 826,761 | 274,631 | 12,089 |

Measured with `npm run build` in `apps/web`. The same command on main reproduces the CI figure exactly.

## What was unnecessary

`twiggy top` on the module before stripping showed generic copies, not domain rules: about 62 KB of sort code and 95 KB of tree code, one copy per element type and caller.

* Two draft arguments used the text JSON reader. Everything else reads bytes, so the module carried two parsers. Both now read bytes.
* A cascade was collected in traversal order and then sorted for its digest. The issue and comment maps already run in that order. A second sort only moved the reviewed issue to the front.
* Undo built a tree to tick off an event's changes. The reducer admits at most 64.
* The plan walk kept a tree of path positions beside its visited set. The path itself answers the one lookup.
* Status and priority totals were two different collections with the same shape. One loop writes both.
* A flat map decoded into a tree and copied out of it. It now inserts in wire order, with the same replacement of a repeated name.
* Sets keyed by `&String` and `&str` held the same thing. They now share one type.

`cycle_windows` returned to ordinary calendar arithmetic; the day-number constant and hand-built map written to save bytes are gone.

## Clock on native reads

The store passed a clock of zero to every query. Nothing read it before `cycleWindows`, so dev.46 always counted from cycle 1. `settings_offer_the_cycle_of_the_trusted_clock` failed before the fix and passes after it. The browser already passed its clock.

## Verification

* 600 random scenarios ran against the engine from `0422c3f` and this one: two replicas with out-of-step delivery, cascades, detached plans, comments, resolution, undo, settings, lists, counts, checkpoints, exports and imports. All 387,993 replies, errors and files were identical, including 2,434 undo commands prepared for a delete or restore.
* The browser suite ran in Chromium against the shipped module, 21 tests. It now asks the real adapter for windows from a 2020 schedule and finds today's.
* Native import and adoption of 10,000 issues stayed within run-to-run noise on this shared machine. No speed claim is made.

Remaining copies are maps of stored record types and the list ordering paths. They do real work. Look for a repeated collection or a second parser before considering anything else.
