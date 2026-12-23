# Build TypeScript with Effect

TS-01 (binding). Every first-party TypeScript package uses Effect as its architectural foundation. This includes web views, services, integrations, scripts, build tools and tests. Projects without TypeScript acquire no dependency. Third-party internals remain upstream. Keep generated bindings behind adapters. Never add a dummy effect to pure code.

The review starts at a real user action. Trace its dependencies, failure channel, lifetime and result to the entry point. Reject a promise chain wrapped as one large effect. A manifest check alone misses that design. If a package contains only pure work, show its role in the enclosing Effect program and verify that it performs no I/O.

## Follow one operation

These rules apply to first-party TypeScript. B is binding and D is the selected default. Checks are specifications. M means automated evidence and H means review.

| Rule | Required behavior and reason | Acceptance evidence |
| --- | --- | --- |
| TS-02 B, orchestration | Compose `Effect.Effect<Success, Error, Requirements>` with combinators or `Effect.gen`. Use plain functions for pure calculations and rendering. Keep I/O lazy until a documented runner starts it. This makes ownership visible. | M strict type check, collect runner and direct I/O sites. H verify TS-01 on each changed path, including event handlers. |
| TS-03 B, dependencies | Declare shared capabilities with `Context.Service`, implement them with `Layer`, compose at the root. Use plain parameters for data. Validate settings with `Config` and an explicit provider or decode host bindings at entry. Protect secret values with `Config.Redacted` where applicable. This keeps ambient state out of decisions. | M substitute a fixture layer, reject bad settings before writes, type-check that no service requirement remains at execution. H check lifetime and privilege. |
| TS-04 B, boundaries | Bound bytes before parsing. Decode unknown inputs with `Schema.decodeUnknownEffect`. Enforce the versioned field policy explicitly. Reject excess keys on closed commands. Allow documented additive fields on extensible responses. Decode shape here and delegate domain decisions to their owner. | M run shared valid, oversized, missing-field, wrong-version and extra-field examples. H check forward compatibility and that generated types never substitute for decoding. |
| TS-05 B, failures | Return expected failures in the error channel. Use tagged variants such as `Data.TaggedError`, map foreign failures at entry and recover selectively with `Effect.catchTag`. Preserve defects and interruption through cleanup. Inspect the full `Exit` at the shell so a finalizer defect or unknown outcome cannot become success. | M distinguish invalid input, temporary failure, defect, cancellation and mixed failure in tests. H check that each public result offers truthful recovery. |
| TS-06 B, resources | Enclose resources with `Effect.scoped` and `Effect.acquireRelease`. Bound acquisition and cleanup independently. Acquisition is protected from interruption by default. Keep child work in scope with `Effect.forkScoped` when needed. Dispose retained runtimes. | M interrupt during I/O and after acquisition. Observe abort, one release per acquired resource and no callbacks to a disposed view. H audit operations the underlying API cannot cancel. |
| TS-07 B, load | Pick finite concurrency for independent tasks using `Effect.forEach`. Serialize dependent writes. Apply a total deadline with `Effect.timeout`, including retry waits. Retry only classified transient, replay-safe work with a finite schedule, jitter and any server delay. Bound `Stream` queues by items and bytes. Backpressure or stop and resume from a cursor when a consumer falls behind. | M exercise slow consumers, retries, deadlines and interruption using test time. Assert peak in-flight count, retry count and identical operation identity. H assess the overflow policy. |
| TS-08 D, size | Import shipped namespaces from public subpaths such as `effect/Schema`. Keep platform packages out of shared logic. Pin one compatible release family per runtime. This reduces accidental bundling and version drift. | M record dependency tree and minified, compressed and parsed cost by target. H inspect bundle changes before accepting an exception. See EX-1. |
| TS-09 B, observability | Replace default sinks via `Logger.layer` and restrict trace export separately. Pass fixed event names and approved fields to logging and span APIs. Scrub before emission. Avoid raw causes, schema issues, input, URLs, tokens and high-cardinality labels. Error messages can contain data. | M seed distinctive fake values in failures and assert absence from logs, spans and diagnostics. H inspect framework and host defaults, including uncaught errors. |

## Locate the runners

TS-02 and TS-06 place the runner where the host owns the lifetime.

- For a tool or request, provide the layer and await `Effect.runPromiseExit(program, { signal })` at the outer callback. Keep request resources, timers and fibers within their host lifetime. On a request-bound runtime, a shared fiber can stall once its originating timer disappears.
- For a persistent client, create one `ManagedRuntime.make(layer)` per application lifetime when services must be retained. Dispatch through a documented bridge, pass the event's abort signal, observe the exit and await `dispose()` on controlled teardown. Never depend on teardown for durability.
- In a promise adapter, wrap one foreign operation in `Effect.tryPromise`. Forward the provided signal if supported, map known rejections and preserve unexpected defects. A rejected network operation can leave a committed write. Inspect state before repeating it. Use a callback adapter with explicit unsubscribe for event sources. `Stream.callback` defaults to unbounded buffering.
- A pure component renders state and emits intent. A framework callback may return the host-required promise through the bridge. Keep retries, writes and error translation outside the component. Test runners use scoped services.

## Validate a change

TS-10 D. Use the pinned tools below in each applicable workspace. Keep exact tool versions, runner images and lockfile in review. These proposed gates combine independent signals because any one can miss unsafe boundaries.

| Check | Proposed invocation and failure evidence |
| --- | --- |
| Static | `tsc -p tsconfig.json --noEmit` with `strict`. Use target-specific libs and module resolution. `biome ci .` checks format and lint. Set `style/noRestrictedImports` for forbidden SDK and host imports outside adapters. Keep a failing fixture proving a forbidden import is caught. |
| Effect | Run `effect-tsgo tsc@7.0.2 -p tsconfig.json --noEmit` as an additional diagnostic check. Set the plugin name to `@effect/language-service` in compiler options. Verify a discarded effect fails with `floatingEffect` before gating. Review `duplicatePackage`, `missingEffectContext` and `promiseInEffectSuccess`. Keep the stock compiler intact. |
| Behavior | `vitest run` with `it.effect`, fixture layers and `TestClock` for time. Exercise one real host adapter with abort and cleanup. A virtual clock cannot prove platform behavior. |
| Review | List new runners, network calls, raw promises, throws, unsafe casts, detached tasks, suppression comments and generated files in the diff. Verify the owning boundary and lifecycle. Aliases, global APIs and wrappers can evade lint. |

## Select compatible releases

Primary evidence checked 2026-12-13. The hosted Effect docs returned HTTP 403 here. The official [website source](https://codeload.github.com/Effect-TS/website/tar.gz/9e7f39017a9461a425a14547adc206e122da93c3) supplied the v4 guides. The [release source](https://codeload.github.com/Effect-TS/effect/tar.gz/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b) corresponds to `effect@4.2.1` via `git ls-remote https://github.com/Effect-TS/effect.git refs/tags/effect@4.2.1`. Registry links give release times, peers and tarball integrity. These selections implement TS-08 and TS-10.

| Evidence | Observed in primary sources | Decision |
| --- | --- | --- |
| EP-1 | [Registry](https://registry.npmjs.org/effect) stable 4.2.1 published December 6, previous line 3.22.6. [README](https://raw.githubusercontent.com/Effect-TS/effect/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b/packages/effect/README.md) states 4.x LTS, at least three years of bug and security fixes, TypeScript 5.9+, Node 22.19+ when used. No direct runtime dependencies declared. Package unpacked size 79,001,483 bytes. | Adopt 4.2.1. Follow v4 examples only. Reject [standalone platform 0.97.2](https://registry.npmjs.org/@effect/platform), which requires Effect ^3.22.2. A second major fragments shared types and upgrades. |
| EP-2 | Website v4 [layers](https://raw.githubusercontent.com/Effect-TS/website/9e7f39017a9461a425a14547adc206e122da93c3/apps/web/src/content/docs/v4/requirements-management/layers.mdx), [schema](https://raw.githubusercontent.com/Effect-TS/website/9e7f39017a9461a425a14547adc206e122da93c3/apps/web/src/content/docs/v4/schema/getting-started.mdx), [timeout](https://raw.githubusercontent.com/Effect-TS/website/9e7f39017a9461a425a14547adc206e122da93c3/apps/web/src/content/docs/v4/error-management/timing-out.mdx) document provision, excess fields and typed timeout. Release files under `packages/effect/src` checked for Effect, ManagedRuntime, Logger, Schedule, Config and Stream contracts. [Tests](https://raw.githubusercontent.com/Effect-TS/effect/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b/packages/effect/test/Effect.test.ts) cover abort on interruption, release and retry after a finalizer defect. | Adopt stable primitives. Inspect pinned source and tests on changes. Upstream tests were read, never counted as executed. |
| EP-3 | [Scheduler](https://raw.githubusercontent.com/Effect-TS/effect/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b/packages/effect/src/Scheduler.ts) warns about request-owned timers. The Fetch client, [browser IndexedDB](https://registry.npmjs.org/@effect/platform-browser) and [Node runtime](https://registry.npmjs.org/@effect/platform-node) modules carry unstable markers in release source. Both platform packages at 4.2.1 peer on ^4.2.1. Node also pulls shared platform code and undici. | Integrate a platform module only behind a replaceable adapter where its capabilities justify the cost. Prefer a narrow Web API adapter for a single host call. Verify lifecycle on the target. |
| EP-4 | [TypeScript 7.0.2](https://registry.npmjs.org/typescript), [Effect tools guide](https://raw.githubusercontent.com/Effect-TS/website/9e7f39017a9461a425a14547adc206e122da93c3/apps/web/src/content/docs/v4/getting-started/devtools.mdx), [tsgo 0.78.0 support and commands](https://raw.githubusercontent.com/Effect-TS/tsgo/fa7d89b8d26ee423ae63be00a4daa3b110c3bf63/README.md). [Linux x64 companion](https://registry.npmjs.org/@effect/tsgo-linux-x64) reports 340,735,028 unpacked bytes. [Legacy plugin](https://raw.githubusercontent.com/Effect-TS/language-service/cb91d700a10e86de46d57b94261d4dcc9c92fc20/README.md) redirects TypeScript 7 users. | Adopt compiler 7.0.2 and Node 24.22.3 for build hosts. Integrate tsgo 0.78.0 in development checks only. Cache by version and platform. |
| EP-5 | [Biome 2.6.11](https://registry.npmjs.org/@biomejs/biome), [rule source](https://raw.githubusercontent.com/biomejs/biome/522d2c6b2754ca231033724e250a231de2c1bd87/crates/biome_js_analyze/src/lint/style/no_restricted_imports.rs) and local CLI help confirm formatting and module restrictions. [typescript-eslint 8.75.0](https://registry.npmjs.org/typescript-eslint) requires TypeScript below 6.1. | Adopt Biome 2.6.11. Reject that parser pairing until peer ranges align. |
| EP-6 | [Effect test kit 4.2.1](https://registry.npmjs.org/@effect/vitest) peers on Effect ^4.2.1 and Vitest 5. [Vitest 5.1.2](https://registry.npmjs.org/vitest) accepts [Vite 8.4.2](https://registry.npmjs.org/vite) and Node 24. Release `packages/vitest/test/timeout.test.ts` checks cleanup ordering. | Integrate this test family in development. Peer agreement needs a full runner check before adoption in a checkout. |

[MIT terms](https://raw.githubusercontent.com/Effect-TS/effect/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b/LICENSE) permit bundling with copyright and permission notice retained. Include applicable [third-party notices](https://raw.githubusercontent.com/Effect-TS/effect/97bb35b0d030a3423dd7ddb3517adfe7a1e4592b/packages/effect/THIRD_PARTY_NOTICES.md) for bundled content, including BSD terms for covered descriptors. Development-only tools stay out of shipped bundles. If redistributing tools, review their complete archives including TypeScript Apache-2.0 notices, Biome's MIT option and bundled licenses. Verify the resolved graph before release.

For upgrades, inspect the changelog and stability markers, update peers together, rerun EX-1 and the target checks. Retain the last compatible lockfile. Send a minimized failing case upstream before considering a fork. Replacing Effect requires a core revision.

## Reproduce the probe

EX-1, isolated research on Linux x64, 2026-12-13. The [import guide](https://raw.githubusercontent.com/Effect-TS/website/9e7f39017a9461a425a14547adc206e122da93c3/apps/web/src/content/docs/v4/getting-started/importing-effect.mdx) describes bundler-dependent elimination of unused code. The experiment checked whether import style changed the cost of validating one setting and whether a closed command needed explicit rejection of excess fields.

Use an empty scratch directory with Node 24.22.3. Save the following as `paths.mts`. Duplicate it as `probe.mts`, replacing the six imports with `import { Context, Data, Effect, Exit, Layer, Schema } from "effect"`.

```ts
import * as Context from "effect/Context"
import * as Data from "effect/Data"
import * as Effect from "effect/Effect"
import * as Exit from "effect/Exit"
import * as Layer from "effect/Layer"
import * as Schema from "effect/Schema"

const Message = Schema.Struct({ enabled: Schema.Boolean })
class InvalidInput extends Data.TaggedError("InvalidInput") {}
class Settings extends Context.Service<Settings, {
  readonly read: Effect.Effect<unknown>
}>()("example/Settings") {}

const load = Effect.gen(function* () {
  const settings = yield* Settings
  const raw = yield* settings.read
  return yield* Schema.decodeUnknownEffect(Message)(raw, {
    onExcessProperty: "error"
  }).pipe(Effect.mapError(() => new InvalidInput()))
})

for (const raw of [{ enabled: false }, { enabled: false, extra: 1 }]) {
  const fixture = Layer.succeed(Settings, { read: Effect.succeed(raw) })
  const strict = await Effect.runPromiseExit(load.pipe(Effect.provide(fixture)))
  const ordinary = await Effect.runPromiseExit(Schema.decodeUnknownEffect(Message)(raw))
  console.log(Exit.isSuccess(strict), Exit.isSuccess(ordinary))
}
```

The probe used the listed npm tarballs unpacked at their normal paths under `node_modules`, verifying SHA-512 against registry integrity. An equivalent scratch setup is `npm install --no-save --ignore-scripts effect@4.2.1 typescript@7.0.2 @esbuild/linux-x64@0.28.2`. The compiler resolves its native companion [7.0.2](https://registry.npmjs.org/@typescript/typescript-linux-x64). The [bundler](https://registry.npmjs.org/@esbuild/linux-x64) is specific to this probe. The following groups the commands used for repetition.

```sh
set -eu
for f in paths probe
do
  node node_modules/typescript/bin/tsc --strict --target es2022 --module nodenext --noEmit "$f.mts"
  node_modules/@esbuild/linux-x64/bin/esbuild "$f.mts" --bundle --platform=browser --format=esm --minify --target=es2022 --outfile="$f.mjs"
  node "$f.mjs"
  wc -c "$f.mjs"
  gzip -n -9 -c "$f.mjs" | wc -c
done
```

Both type checks passed. Both bundles printed `true true` then `false true`. The default decoder accepted the additional field. The explicit policy rejected it. The subpath build produced 83,667 bytes, 28,531 with gzip 1.13. The root import produced 372,612 bytes, 122,423 compressed. A repeat yielded the same sizes. These are fixture bytes. They establish neither a product budget nor browser or hosted compatibility.

EX-2, same environment. To test whether a direct host import could be gated, the probe used unpacked copies of Biome 2.6.11 and its [Linux binary](https://registry.npmjs.org/@biomejs/cli-linux-x64). In `biome.json`, set `linter.rules.style.noRestrictedImports` to `{"level":"error","options":{"paths":{"node:fs":"Use an injected file reader."}}}`. With `import "node:fs"` as the sole line of `negative.mts`, `node node_modules/@biomejs/biome/bin/biome lint negative.mts` reported one restricted import. This covers a literal import. It cannot establish architectural compliance.
