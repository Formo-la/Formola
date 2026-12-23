# Choose interface foundations

The native client earns its place through system editing, input and accessibility. The terminal needs its own interaction model. Neither owns a second issue model. Use the [experience specification](../design.md) to decide whether the selected tools meet these goals.

**Current disposition.** [December 18 comparison and criteria](comparison.md) supersede the implementation recommendations for SUR-01 to SUR-03 below. All three are provisional until R. Keep SUR-04 binding. Retain S1 through S13 and the earlier choices to identify exactly what changed. RN1 supersedes the five-patch assumption, RN2 updates the application status, and OpenTUI now has a public Rust binding. The earlier statements about unmeasured costs and unavailable trials describe their own review dates.

## Source register

Entries S1 through S11 are P, accessed 2026-12-13. Each linked revision resolved. For each UI candidate the review covered license material, manifests or samples and selected source at the linked revision. Release observations come from the corresponding GitHub repository API (`releases/latest`, separately from `commits/HEAD`). A release label does not identify the inspected development source. Dates indicate maintenance activity, never support commitments. Test citations record test content only.

| ID and upstream | Revision and release signal | Inspection and limits |
| --- | --- | --- |
| S1 [Rune](https://github.com/anomalyco/rune/tree/413bddc4e26ff675b41af3f9c602f826976c23fa) | Head Dec 13, 2026. Latest release lookup 404 and tags empty. README describes prerelease Git pins and development snapshots as `rune-ui`. MIT | `examples/hello/src/main.rs` builds a switch with roles, labels, focus and explicit state. Its test exercises pointer input. `crates/rune/src/a11y/actions_tests.rs` drives AccessKit actions. `crates/rune-headless/src/lib.rs` exports list navigation, among other primitives. README targets macOS, Windows, Linux, mobile and web. Headless scenes cannot certify OS behavior. |
| S2 [OpenCode Rune](https://github.com/anomalyco/opencode-rune/tree/2f3114d433a17e55a5221431f8d2b3cc1d746713) | Head Dec 13. Release v0.0.0-dev-610, Dec 13, 2026. MIT | `crates/{session-view,rune-parts,opencode-storage}` manifests and `src/lib.rs`. Session view embeds a transcript with search, UI, runtime and Rune dependencies. The parts crate parses generated outlines with optional rendering. Native SQLite and browser storage are app-specific, including delayed writes for some records. README explicitly rejects conventional automated tests. `apps/desktop/scripts/jump-latest.json` scripts scroll and tap. Desktop and WebGPU claims and speed multipliers are upstream claims only. |
| S3 [Xilem](https://github.com/linebender/xilem/tree/07621435189ae95f8cb0513066d745ef700b1774) | Head Dec 2. Release v0.5.0, Dec 3, 2026. Apache-2.0 | README identifies an experimental reactive framework with Masonry and web backends. `xilem/Cargo.toml` brings Masonry, winit, imaging and Tokio. `masonry/src/tests/accessibility.rs` checks a requested child update. This tests framework behavior, leaving desktop editor and assistive technology integration to verify. |
| S4 [SwiftUI sample](https://github.com/apple/sample-food-truck/tree/3954a769e99f3cc53297d94f2b960ceb2665b3d6) | Apple sample, Feb 10, 2023. No latest release returned. MIT text in LICENSE.txt | `App/Navigation/ContentView.swift`, `App/Orders/OrdersTable.swift` show a navigation split view, bound table selection, sorting, menu actions, Mac-specific layout and a preview. The sample filters in memory. It supplies neither our large-list strategy nor evidence of current SDK terms, tests or minimum OS. |
| S5 [AppKit use in CotEditor](https://github.com/coteditor/CotEditor/tree/2e25e660033b86fa69a4624a8eee6b2d8a36db6d) | Head Dec 13. Release 7.2.1, Dec 9, 2026. Apache-2.0 source, separate CC BY-NC-ND 4.0 image terms | `CotEditor/Sources/Document Window/Text View/EditorTextView.swift` subclasses NSTextView and handles accessibility hit tests, paste and undo behavior. `Tests/Sources/TextView/BidiSelectionTests.swift` checks word selection across script changes. This is independent application evidence of AppKit usage. Copy neither code nor assets. |
| S6 [OpenCode](https://github.com/anomalyco/opencode/tree/f80ae16fc16dafd3983b7856b032ff6894b4b6f2) | Head Dec 13. Release v2.5.1, Dec 9, 2026. MIT | [Official TUI guide source](https://raw.githubusercontent.com/anomalyco/opencode/f80ae16fc16dafd3983b7856b032ff6894b4b6f2/services/site/src/docs/content/cli/tui.mdx) describes slash filtering, Ctrl+P actions and Ctrl+O recent items. `packages/tui/package.json` exposes a private workspace package using OpenTUI, Solid, Effect and application packages. `src/component/command-palette.tsx` filters contextually. `test/app-lifecycle.test.tsx` tests dismissal during delayed requests. |
| S7 [OpenTUI](https://github.com/anomalyco/opentui/tree/5cbcc0598cc6159b6491369536ea52b202b0ffe1) | Head Dec 8. Release v0.9.17, Dec 7, 2026. MIT | `packages/core/package.json` and `src/renderer.ts` expose a TypeScript library with `createCliRenderer`, Bun and Node branches and a Zig native build. `src/edit-buffer.test.ts` covers Unicode, tabs and cursor state. Packaging needs JS and matching native artifacts. |
| S8 [Ratatui](https://github.com/ratatui/ratatui/tree/f71117211185dc0116bbf69f1ae1fb3b2a6b0c0a) | Head Dec 11. [0.30.2](https://static.crates.io/crates/ratatui/ratatui-0.30.2.crate) and [Crossterm adapter 0.1.2](https://static.crates.io/crates/ratatui-crossterm/ratatui-crossterm-0.1.2.crate), June 19, 2026. MIT | Published `Cargo.toml` files require Rust 1.88+. Main crate `src/lib.rs` exposes Terminal and TestBackend. `tests/terminal.rs` resizes the backend and checks the next frame, `tests/widgets_list.rs` covers wide selection markers and removed items. Adapter exposes CrosstermBackend. |
| S9 [Crossterm](https://github.com/crossterm-rs/crossterm/tree/cbffe2e24f67fef57c2a2ac4f876a9527a30a0bd) | Head Dec 11. GitHub latest returns 0.28. Use the [published 0.29.0](https://static.crates.io/crates/crossterm/crossterm-0.29.0.crate), Apr 5, 2025. MIT | Published `src/event.rs` documents one thread for read and poll, exclusive of EventStream. Defaults include bracketed paste, events and Windows support. Head `tests/no_color.rs` checks suppression of ANSI color. Do not assume that test's behavior in the older release. |
| S10 [W3C authoring practices](https://github.com/w3c/aria-practices/tree/58ad8278dcda846ba4c47781a0886cab6392ddad) | Source revision Dec 10, 2026 | `content/patterns/grid/grid-pattern.html` and `table/table-pattern.html` distinguish managed focus in grids from ordinary table links in the tab sequence. Guidance for the web shell, without implied conformance. |
| S11 [W3C accessibility guidelines](https://github.com/w3c/wcag/tree/1c963c2e30c429e04071ce0d4d564f2382642d29) | Source revision Dec 7, 2026 | `guidelines/sc` entries for contrast minimum, non-text contrast, character key shortcuts and target size minimum establish thresholds and exceptions. Use for test design. Recheck the published standard for release claims. |

Source check examples run in research, with download paths shortened here. The three published archives matched SHA-256 fields in the [Ratatui](https://index.crates.io/ra/ta/ratatui), [adapter](https://index.crates.io/ra/ta/ratatui-crossterm) and [Crossterm](https://index.crates.io/cr/os/crossterm) sparse registry entries at their specified versions. This establishes artifact correspondence only.

```sh
curl -fsSL https://static.crates.io/crates/ratatui/ratatui-0.30.2.crate -o ratatui-0.30.2.crate
sha256sum ratatui-0.30.2.crate
tar xf ratatui-0.30.2.crate
```

The published OpenCode TUI site and Apple developer framework pages were inaccessible from this network (403). S6 uses the official documentation source. S4 and S5 establish application patterns. The support matrix remains provisional (U). Verify current SwiftUI and AppKit APIs, SDK conditions, signing, helper launch permissions and accessibility with an actual Mac toolchain. No upstream suite, GUI binary, terminal session or size benchmark was run.

## Earlier reuse decisions

These are shell choices. None provides issue permissions, conflict policy, key handling, migrations or a hosted runtime. Keep access through the same bounded contract even when a library offers its own storage. Avoid routing content into upstream telemetry, plugins, model clients or previews. CPU, memory, distribution and compile costs below are I from the relevant graphs, unmeasured. M indicates a future machine check, H a review.

| Rule and scope | Candidate and cost | Consequences, proof and reversal | Recommendation |
| --- | --- | --- | --- |
| SUR-01 P, native | Separate compact list and issue windows. AppKit manages native windows, custom title content, bottom tab coordination and text editing where needed. SwiftUI hosts controls and rows (S4, S5, S12). OS frameworks avoid a bundled renderer. Swift and Xcode cost a second toolchain and a Mac runner. | Start on macOS 14+ arm64 as a bounded test target. Keep IPC asynchronous and use fake responses during shell development. M build separately, measure both processes and installed bytes including any redistributed runtimes. H require VoiceOver, input methods and keyboard evidence. Replace the table with its AppKit equivalent first if large-list behavior fails. | Adopt provisionally |
| SUR-01 alternative | Rune is the closest reusable Rust option (S1). README requires five workspace patches at one revision, including winit and GPU dependencies. The manifest defaults include fonts, media and PDF. Disabling them still leaves rendering, text, windowing and platform testing. | Revisit for a demonstrated second desktop need. Isolate dependency resolution, keep accessibility enabled, inspect THIRD_PARTY_NOTICES including fonts, cursors and vendored forks. Require same workloads, packaging, startup and editing gates. Propose missing controls upstream before maintaining any fork. | Reference |
| SUR-01 alternatives | OpenCode Rune's headless script pattern is useful. Its transcript, part grammar and app cache solve other tasks (S2). Xilem offers shared Rust views but brings a custom widget and rendering stack (S3). | Draw on scripted interaction and semantic tree checks. Keeping a fork aligned with UI or transcript changes adds maintenance without replacing our issue view. Reconsider Xilem if OS parity is shown on next targets. | Reference S2, reject S3 for first shell |
| SUR-02 P, TUI · formerly D | Use Ratatui 0.30.2 with defaults off and `crossterm_0_29`. Lock adapter 0.1.2 and Crossterm 0.29.0 (S8, S9). Skip calendar and macro extras. Buffer rendering and input are reusable. The shell still owns editing, view state and recovery. | M inspect resolved features and a single backend version, terminal fixtures and real pseudo-terminal runs. H check input, resize and restoration. Keep state apart from rendering to swap backend on terminal compatibility failures. Linux x86_64 and macOS arm64 first. Windows x64 follows redirected I/O and console validation. | Adopt |
| SUR-02 alternatives | OpenCode's TUI is an application (S6). Its actual reusable renderer OpenTUI (S7) would introduce JS orchestration and native bindings to the terminal build. | Borrow the command discovery and delayed-result dismissal tests. Revisit the renderer only if measured editing gaps outweigh the extra runtime, distribution and first-party Effect costs. | Reference S6, reject S7 |
| SUR-03 P, browser · formerly D | Semantic HTML controls, CSS and Effect, with Rust domain validation in Wasm. A second GPU UI (S1, S2) duplicates platform editing and semantics work. | M test keyboard paths, offline saves and bundle size. H screen reader and zoom review. Revisit rendering libraries only if measured update costs justify them. Keep view state separate from IndexedDB authority. | Adopt platform controls |
| SUR-04 B, distribution | MIT source licensing for S8 and S9 permits inclusion with preserved copyright and permission notices. Preserve OFL 1.1 notices for all three bundled families under S13. SDK terms are separate. | M generate complete notices from the actual locked graph for each target and diff on upgrades. H review transitive licenses, fonts, SDK and redistribution terms before shipping. Block unverified assets. Pin releases, rerun fixture and OS checks on each bump, report narrow bugs upstream. | Integrate notices |

## Revised shell evidence · December 18, 2026

**S12 P.** Apple's [sample app scene](https://raw.githubusercontent.com/apple/sample-food-truck/3954a769e99f3cc53297d94f2b960ceb2665b3d6/App/App.swift) combines WindowGroup and MenuBarExtra. CotEditor's [window controller](https://raw.githubusercontent.com/coteditor/CotEditor/2e25e660033b86fa69a4624a8eee6b2d8a36db6d/CotEditor/Sources/Document%20Window/DocumentWindowController.swift) customizes a document title. Its [window subclass](https://raw.githubusercontent.com/coteditor/CotEditor/2e25e660033b86fa69a4624a8eee6b2d8a36db6d/CotEditor/Sources/Document%20Window/DocumentWindow.swift) handles restoration, floating level and tab preferences. [Magnet's registration code](https://raw.githubusercontent.com/Clipy/Magnet/b032d40687253bdaabfb7422d2525bd937f2538c/Sources/Magnet/HotKeyCenter.swift) calls RegisterEventHotKey and UnregisterEventHotKey. Reference only. No sample dependency is selected.

**I.** Use an AppKit coordinator for window lifetime, system controls, restoration, focus and a custom accessible title area. Put the document tabs in the content area along the bottom to control placement. Do not assume native window tabbing puts them there. Use a menu extra to reach a resident shell when quick capture is enabled. Keep standard close and Quit distinct. **U** verify the supported registration API, sandbox, signing and shortcut contention on the chosen SDK. Reject a global keyboard tap as disproportionate. If safe registration fails, keep ordinary in-app capture and report the unavailable shortcut. Verify the custom tab strip with VoiceOver, text scaling, keyboard traversal, detach, reordering and restoration before relying on it. These readings establish implementation precedents only.

### SUR-04 · Font rights and cost

**S13 P.** Inspected the font binaries, METADATA.pb and OFL.txt under each linked Google Fonts directory at revision `ff5f6bca9517e1875f133deba6cc680c1212a936`. Each includes SIL Open Font License 1.1. Use these as candidate pins for repeatable sizing. Ship verified local assets, never third-party runtime requests. The terminal uses the person's font.

| Family and license directory | Inspected file | Version | Raw bytes | X subset gzip bytes |
| --- | --- | --- | ---: | ---: |
| [Inter](https://github.com/google/fonts/tree/ff5f6bca9517e1875f133deba6cc680c1212a936/ofl/inter) | `Inter[opsz,wght].ttf` | 4.001 | 876576 | 77057 |
| [Geist Mono](https://github.com/google/fonts/tree/ff5f6bca9517e1875f133deba6cc680c1212a936/ofl/geistmono) | `GeistMono[wght].ttf` | 1.701 | 171948 | 24700 |
| [Instrument Serif](https://github.com/google/fonts/tree/ff5f6bca9517e1875f133deba6cc680c1212a936/ofl/instrumentserif) | `InstrumentSerif-Regular.ttf` | 1.000 | 70012 | 24240 |

**D.** Include all three in Mac package sizing, 1,118,536 raw bytes before notices and packaging. Include the complete respective notices and OFL texts in Mac distribution and in accessible web legal resources accompanying the fonts. Preserve embedded notices. The headers name The Inter Project Authors (2020), The Geist Project Authors (2024) and The Instrument Serif Project Authors (2022). Keep Inter's separate embedded 2016 copyright too. No Reserved Font Name was declared in those license headers. Review every pin before modifying. Treat subsetting as modification, retain OFL on the font, comply with any reserved name restrictions, use no endorsement and never sell the font alone. This does not license the surrounding program or other artwork. M inventory the actual outputs, source hashes, license files, copyright and name records. H verify permissions and accessible notices for each redistribution before release.

**X.** In scratch on Linux, name each downloaded source `inter.ttf`, `geistmono.ttf`, `instrumentserif.ttf` respectively. Used fontTools 4.61.1 and gzip 1.13. Reproduce the provisional web measurement with the following commands.

```sh
for f in inter geistmono instrumentserif
do
  pyftsubset "$f.ttf" --output-file="$f-latin.ttf" \
    --unicodes=U+0020-007E,U+00A0-00FF,U+0192,U+2000-206F \
    --name-IDs=0,1,2,3,4,5,6,13,14
  gzip -n -9 -c "$f-latin.ttf" > "$f-latin.gz"
done
wc -c *-latin.gz
```

Inspected source and subset with `TTFont(path).getBestCmap().get(0x0192)`. Inter and Geist Mono retain the florin glyph. Instrument Serif has no ƒ in this source. Use the approved thin mark alongside the serif equation, with Geist Mono as a literal-text fallback. Verify fallback metrics for scripts outside these ranges, bidirectional text, symbols and combining marks using system fonts. Subsetting warned of a dropped `meta` table. Name IDs 0, 13 and 14 survived. Recheck metadata, shaping, identifiers and license text on final artifacts.

**I.** 125,997 compressed bytes leave 398,291 bytes of the 512 KiB cold web route for everything else. The JavaScript and Wasm ceilings cannot both be spent in full alongside this sample. Minimize the initial graph and measure all headers, notices and delivered assets under PERF-01. This is a Latin-oriented TTF gzip experiment, with no WOFF2, visual quality, render speed, network or full-route result. No fonts are distributed by this research.

### Contrast review

**P.** Used the S11 source for [relative luminance](https://raw.githubusercontent.com/w3c/wcag/1c963c2e30c429e04071ce0d4d564f2382642d29/guidelines/terms/20/relative-luminance.html), [contrast ratio](https://raw.githubusercontent.com/w3c/wcag/1c963c2e30c429e04071ce0d4d564f2382642d29/guidelines/terms/20/contrast-ratio.html) and [pausing movement](https://raw.githubusercontent.com/w3c/wcag/1c963c2e30c429e04071ce0d4d564f2382642d29/guidelines/sc/20/pause-stop-hide.html).

**X.** For each opaque sRGB channel divide its byte by 255. Linearize with `c / 12.92` up to 0.04045 and `((c + 0.055) / 1.055)^2.4` above it. Sum linear RGB weighted by 0.2126, 0.7152 and 0.0722. Compute `(lighter + 0.05) / (darker + 0.05)` before rounding. Values below are ratios to one.

| Foreground | Black | Panel 0a | Raised 14 | Disposition |
| --- | ---: | ---: | ---: | --- |
| #4d4d4d | 2.484 | 2.342 | 2.179 | Fails even meaningful boundaries |
| #5c5c5c | 3.140 | 2.961 | 2.755 | Exclude from information |
| #6b6b6b | 3.941 | 3.715 | 3.457 | Fails normal text |
| #707070 | 4.241 | 3.998 | 3.720 | Fails normal text |
| #858585 | 5.691 | 5.365 | 4.993 | Quiet text minimum |
| #c1c1c1 | 11.666 | 10.998 | 10.234 | Secondary |
| #ededed | 17.937 | 16.911 | 15.736 | Body |
| #ffffff | 21.000 | 19.798 | 18.423 | Focus |
| #a5b4fc | 10.534 | 9.931 | 9.241 | Agent |
| #ff8484 | 8.886 | 8.377 | 7.795 | Urgent and warnings |

The six proposed status colors on raised fill scored 5.920, 10.234, 10.632, 9.907, 10.370 and 9.806 in UX-02 order. Black on white is 21. These measurements cover opaque token pairs only. F test actual compositing, terminal themes, forced colors, focus against adjacent colors and disabled controls with explanatory text. No rendered product or conformance result is implied.
