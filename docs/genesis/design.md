# Review an issue

Open the [layout study](study.html) locally. Only the study navigation works. Both variants show the same seven sample issues in Community hall, six open and one done. The separate terminal illustration adapts that task. These are isolated static drawings, with no scripts, service calls or product imports.

## Compare two layouts

Use the same starting selection, "Confirm wheelchair access at the east entrance", in both variants. Start with all seven issues visible in the wide layout. Treat the following as a walkthrough of proposed interactions. Reset the fixture before each task.

| Task and expected result | Split view | Inline view |
| --- | --- | --- |
| Find "wheelchair", inspect Description and mark done. Five open remain. | Search narrows the list. Selection fills the adjoining pane. Other rows stay anchored. | Open the matching row. Its description and action appear below the title. Fewer changes in reading direction. |
| Compare the two Access issues, then add a second label to the first. | Switch selection without shifting titles. Edit labels in the detail pane. | Closing one detail and opening the other moves the second title. Allowing both to stay open duplicates controls. |
| Add "Measure the lobby doorway", then return to the former selection. | New issue opens the editor in the pane. Cancel restores the selection. Creating an issue selects it where visible. | A draft row consumes space above the results. Restoring the old scroll position depends on row height. |
| Read the long Setup title and return from a narrow detail view. | Show one pane at a time. Back restores the exact query, selection, scroll anchor and focus. | Keep surrounding rows in reach. On a small display the expanded editor can push almost all of them outside the viewport. |

The design hypothesis (I) is that the split view favors repeated comparison, especially during keyboard review. Inline expansion favors reading one item in context and gives full width to long titles. The extra navigation step on a small screen is the main cost of the split view. Select the split view with a single-pane fallback. Do not maintain both product layouts. Revisit if repeated backtracking or focus loss dominates narrow-window trials.

## Apply the decision

These rules specialize UI-01 through UI-04 in the [interaction chapter](../../governance/snapshot/chapters/interaction.md). M and H are future acceptance evidence. See the [toolkit decisions and research](research/interfaces.md) for source IDs and support priorities.

| ID, scope and status | Requirement and reason | Acceptance |
| --- | --- | --- |
| UX-01 D, issue surfaces | Start with issue work, a visible search and New issue. Preserve focus and drafts when content changes. Discover optional features in context. | M replay the tasks above including cancellation, stale revisions and a filtered-out result. H check discoverability without a tutorial or technical vocabulary. |
| UX-02 P, visual system | Use the split view and responsive values below as a starting point. Keep content readable when space competes with controls. | M capture all breakpoints and check focus and contrast. H inspect long text, zoom, theme and order, then confirm or replace the breakpoint. |
| UX-03 D, native | Use system editing, window state, accessibility and menus. Keep I/O outside the input path. OS behavior matters more than matching browser pixels. | M exercise a real process exit during editing and restore the window. H run keyboard, VoiceOver and input method checks on target hardware. |
| UX-04 D, web | Prefer semantic controls and bounded pages. Preserve browser conventions and identify local retention limits so a reload cannot imply a cloud copy. | M run keyboard and storage failure flows, inspect the accessibility tree. H verify screen reader order, Back and recovery. |
| UX-05 D, terminal | Give the interactive terminal a discoverable command set, bounded redraw and explicit modes. A resize or interruption must preserve drafts and avoid accidental writes. | M assert rendered cells and terminal restoration with replayed events. H use a real terminal, including monochrome and narrow layouts. |
| UX-06 B, validation | Keep sample work isolated. Exercise real actions before claiming usability or accessibility. | M assert fixtures are absent from live startup, verify persisted outcomes and run the matrix below. H review task recordings with synthetic data and record observed limits. |

### Work with issues

Use the [shared wording and state matrix](language.md) for every surface. Use one title field for initial capture. New issue focuses Title. Enter saves from the single-line field after composition ends. Provide a visible Create action and optional Description and Labels without a setup step. Keep multiline Enter literal. Return a changed result to the user even when outside a filter, with "Show issue" and a way back. Never silently reset the filter.

Search as text changes. Cancel superseded reads and discard late results by request identity. Track the selection by issue ID. An explicit refresh must preserve edit buffers. If focus would disappear after completion in Open, move to the next row, then the previous one, then New issue. Announce the change and expose Reopen. In All, keep the issue selected.

In detail, Edit opens actual text controls with Save and Cancel. Mark done and Reopen change status. Show the current labels and permit adding or removing them within the edit. History shows recorded changes. Put Delete in the issue menu, disclose what remains recoverable and require a deliberate confirmation. Offer Restore in the deleted view only when the issue can be recovered. Show permanent loss separately if ever supported. Keep integrations under workspace settings and issue-specific commands in the issue menu. Never show an inactive invitation to set them up in each row.

| Condition | Placement and action |
| --- | --- |
| No issues or no matches | Give the empty workspace its first creation action. A filtered empty list retains the query and offers Clear filters only after scan exhaustion. A continuation means the search is still open. |
| Loading and populated | Keep the last confirmed rows readable during refresh, marking them as previous results. Avoid stale writes by checking the revision. Show counts only when the query supplied trustworthy totals. |
| Offline or pending | Keep local editing available. Put the actual save state in the issue and sync state in workspace status. A local-only workspace has no offline alert. |
| Failed write | Keep the edit and cursor in place, explain which field or operation failed, offer recovery beside Save. Reconcile an unknown outcome before a fresh submission. |
| Conflict | Put Review conflict beside the affected issue and field. Follow [the conflict policy](replication.md). Show all alternatives with known provenance and block ordinary edits. Keep the review action available even after transfer completes. Require an explicit choice for each conflict and recheck the revision. |

### Fit the window

Use system sans text, regular for content and semibold for titles and selection. Start with 15 CSS px for rows, 14 for metadata and 20 for detail titles, expressed in relative units. Space in 4 px increments. Use one fine divider between rows. A 36 to 48 px row can grow for wrapping. Keep at least 24 by 24 CSS px per pointer target and prefer 44 on touch. Follow system text sizing and high-contrast colors. Avoid decorative motion and translucent surfaces. A selected row has a visible leading edge and weight change. Focus has its own offset outline.

The light study uses white, ink `#15262c`, secondary text `#48616b`, action `#006354`, pale selection `#e1f3ed` and a blue focus outline `#125abe`. Use semantic equivalents for dark mode after testing. Keep the list near 59% at wide widths. At 56 rem and below, present one pane at a time. At 40 rem and below place search on its own line and move status and labels below the title. Allow a narrower effective layout whenever increased text size demands it.

Do not squeeze titles to preserve secondary fields. Show one useful label and the remaining count where space permits. Wrap the title and keep its full value in detail and the accessible name. Isolate user-supplied bidirectional strings, use logical leading and trailing edges, preserve combining marks and avoid splitting graphemes. Mirror the presentation for RTL locales. Keep IDs in stable reading order. Use engine-provided sort and search semantics in every locale.

### Fit the platform

#### Open a native window

Use a standard window with a restorable split position per workspace. Reconcile selection with current data on reopen. Route File, Edit, View and Help commands to the focused window. Use Command+N and Command+F for new and find. Keep standard copy, cut, paste as text, undo and redo in the focused editor. Field undo has no authority to undo a committed external change. Preserve marked text during input composition and background refresh. Tab follows actual controls, list arrows change selection, Return opens detail, and Escape closes the innermost transient surface. Explain unsaved work before discard. Restore focus to the opener. Leave title bar, close, minimize and zoom behavior to the window manager. Do not request glass materials in the content. Audit OS defaults on every target.

First draw should permit local input without waiting for sync. Distinguish a starting engine from a ready write path. Keep pending edits visible across a helper failure while the UI remains open. Reconnect and reconcile before retry. Never log drafts or include them in window restoration metadata.

#### Navigate the web

Start with a semantic results list, one labeled detail link or button per issue, and a way to skip results. Use a bounded page and explicit next and previous controls. Do not add grid roles without the full managed keyboard contract (S10). Preserve browser find, zoom and history. Do not put issue text or searches into URLs. Back should restore list context without replaying a write. Limit printable shortcuts to the focused component or let people disable or remap them (S11). Prefer visible commands and standard keyboard controls.

Use a named detail heading and move focus to it on explicit navigation. Announce completed saves and errors through an appropriate live region without reading issue content unsolicited. During offline use show what is available on this browser. Distinguish a completed browser transaction from a protected backup. If storage is unavailable or full, keep a copyable draft and disclose the risk before closing. Keep write authority and validation at the shared boundary. Effect owns browser orchestration under TS-01.

#### Use the terminal

In command mode, Up and Down move one list row. Page Up and Page Down move one page. Enter opens detail. `/` finds issues, `n` creates, `e` edits and `d` marks done or reopens according to the focused row. Keep Delete out of quick keys. `?` lists contextually available commands with key labels and a filter. Keep a compact help strip visible. Every action, including label filtering, history and deletion, has a discoverable command. Text entry owns printable keys and pasted content. Tab visits fields and actions. Escape backs out one level with a discard choice for unsaved work. Ctrl+C interrupts the current foreground operation and reports any committed changes. Offer explicit Quit and preserve terminal conventions for suspension and resumption.

Aim for a side-by-side preview at 120 columns, a stacked summary at 80 and a single view below 80. Below 40 by 12 preserve the draft and offer resize or exit without an implicit save. Render status and a selection marker with plain text in monochrome. Respect `NO_COLOR`, avoid requiring mouse capture, alternate key encodings or true color and treat unsupported terminals as a reason to offer the scriptable CLI. Provide a sequential text path when the full-screen display cannot be read by assistive software. Test cell widths against real emulators. Keep the complete text accessible even if bidi reordering is limited.

Use one input owner for Crossterm events (S9). Block awaiting input when idle, deliver engine replies separately and coalesce resize events. Redraw changed state rather than spinning at a fixed frame rate. Ignore key releases and suppress repeating mutation keys. Use bracketed paste where supported, validate the whole input before applying, and escape control sequences in rendered user content. Restore cursor, raw mode, paste settings and the previous screen on normal exit, recoverable errors and handled interruptions. Test failed setup partway through and terminal resume. A forced process kill cannot guarantee cleanup.

## Verify the research artifact

X, 2026-12-13. Does the illustrated selection retain its action without horizontal clipping at the proposed breakpoints? Measured the HTML in headless Chromium 156.0.8078.79 on Linux, 900 CSS px tall. Browser policy blocked direct file navigation. The following reproduces the width and link checks with Python Playwright installed, from the profile directory.

```python
from pathlib import Path
from playwright.sync_api import sync_playwright

with sync_playwright() as api:
    browser = api.chromium.launch(executable_path="/usr/bin/chromium")
    for width in (320, 390, 640, 641, 768, 896, 897, 1280, 1600):
        page = browser.new_page(viewport={"width": width, "height": 900})
        page.set_content(Path("study.html").read_text(encoding="utf-8"))
        assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
        for section in ("split", "inline", "terminal", "top"):
            page.locator(f'a[href="#{section}"]').click()
            assert page.url.endswith("#" + section)
        page.close()
    browser.close()
```

All nine document widths matched the viewport and all four navigation links reached their sections. The split study showed seven rows at 897 and above and detail only at 896 and below. Both variants retained Mark done. Full captures at 390 and 1280 revealed a label wrapping inside a word on desktop. Keeping the label from shrinking fixed that case. Relative luminance checks of the light palette gave white on action 7.21 to 1 and secondary on selection 5.71 to 1. Darkening the search border from `#8fa2a8` to `#70848b` raised its contrast on white from 2.66 to 3.92 to 1. These checks cover static samples only.

## Verify the product later

F. Capture each state with synthetic data, then run actions independently of screenshots. Record OS, font scale, input path, screen reader, dataset, timing samples and final engine state. Include fresh launch, resumed local work, no network, interrupted saves, a concurrent update, read-only access and an overlong paste.

| Target | Captures and actual checks |
| --- | --- |
| Web | 320, 390, 640, 641, 768, 896, 897, 1280 and 1600 CSS px. Include 200% zoom, forced colors, reduced motion, light and dark, keyboard only, focus restoration, browser Back, storage eviction and real screen reader navigation. |
| Native | 640 by 480, 900 by 600 and 1440 by 900 points, plus the minimum supported size. Exercise native menus, multiple windows, clipboard, Japanese composition, Arabic and mixed-script selection, VoiceOver, cold launch, minimized idle and helper failure. |
| TUI | 39 by 11, 40 by 12, 80 by 24 and 120 by 40. Assert buffer cells with TestBackend. Run through a pseudo-terminal and a real emulator. Resize during a paste, recover from errors, check shell restoration, keyboard repeat, wide text, and idle wakeups. |

Run the same tasks over seven issues and the [performance profile](budgets.md)'s large dataset. Record missed actions, time to first correct result, focus losses, accidental changes and recovery. Counterbalance the two layouts in formative trials. Reconsider the chosen layout if users repeatedly lose context. Block a release for data loss, unreachable actions or false state reporting regardless of timing.
