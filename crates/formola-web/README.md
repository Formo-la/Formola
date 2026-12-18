# Browser ABI

This crate is the trusted storage adapter's internal, synchronous boundary.
Use [the browser client](../../apps/web) from the shell. Only that client
waits for a transaction outcome. A Wasm decision, including any prospective
durability field in a reply, must never escape before transaction completion.

The generated JavaScript transfers ownership. `Batch.hydrate` consumes the
entire batch and checks the workspace, incarnation and sequence. `Batch.browse`
creates a partial view for the query methods selected by `can_browse`. This
view refuses writes and exports. `Batch.push_verified` checks format 2 records
before unpacking receipt and event pairs and history pages.
`history_length` checks the final history record before deriving its logical count. The legacy `push` path is for
full hydration before a v1 workspace changes format. `Row.take`
consumes a record. Free every remaining handle once. The adapter never exposes
an API for arbitrary untrusted row injection. The only public data transfer
format is the canonical JSON Lines codec shared with the installed engine.

Test on the native target with `cargo test --locked -p formola-web`. Build
and exercise the real Wasm through `npm test` in `apps/web`. The browser
test binds the schema digest to the exact checked-in schema and replays
the shared protocol vectors against a real IndexedDB origin.
