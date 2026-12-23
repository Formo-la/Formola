# Work offline

Use the same executable for scripts and the installed private helper. Build from the repository root with `cargo build --locked --release -p formola-cli`. Use `target/release/formola` or the unpacked `formola` from a verified archive. Set `FORMOLA_HOME` to a private, canonical absolute directory on a local disk. Otherwise the process uses `$XDG_DATA_HOME/formola` or `$HOME/.local/share/formola`. Use an application container shared with the verified helper on macOS. Keep this directory outside synchronized folders.

## Create, change and reopen one issue

Run this example in a new private directory. It uses Python 3 and the executable only. Change the path when using an unpacked archive. The generated operation IDs in this disposable example live in memory. Persist each new ID and its exact input before sending real work.

```python
import json, os, pathlib, subprocess, tempfile, uuid
program = pathlib.Path("target/release/formola").resolve(strict=True)
os.environ["FORMOLA_HOME"] = str(pathlib.Path(tempfile.mkdtemp()).resolve())

def call(*args, data=None):
    p = subprocess.run([program, *args, "--json"], capture_output=True,
        input=b"" if data is None else (json.dumps(data)+"\n").encode(), timeout=10)
    response = json.loads(p.stdout)
    if p.returncode:
        raise RuntimeError(response["error"])
    return response["result"]

def request(method, **params):
    return call("request", data={"v":2,"method":method,"params":params,"id":uuid.uuid4().hex})

workspace = call("workspace","create",data={"name":"Core"})["workspace"]
call("workspace","select",workspace)
caps = call("capabilities")
assert {"issue.create","issue.update","issue.get","operation.get"} <= set(caps["operations"])
issue, op = str(uuid.uuid4()), str(uuid.uuid4())
inc = caps["incarnation"]
request("issue.create",issue=issue,op=op,incarnation=inc,fields={"title":"Book the hall"})
row = request("issue.get",issue=issue)
finish = str(uuid.uuid4())
request("issue.update",issue=issue,op=finish,incarnation=inc,
        expected=row["revision"],patch={"status":"done"})
assert request("operation.get",op=finish)["durability"] == "local"
assert request("issue.get",issue=issue)["status"] == "done"
print(workspace, row["key"])
```

For a synthetic workspace use `formola workspace sample --synthetic --json`. Select the returned workspace with `formola workspace select UUID --json` or pass `--workspace UUID` per command. The sample has seven open issues. `formola issue get COR-128 --json` returns an issue in progress with a simulated pull request. `formola issue list --assignee me --priority urgent --limit 10 --json` intersects the filters. Use `--status`, `--show-done`, `--text`, `--label`, `--view`, `--cycle`, `--group-by` and `--sort-by` as needed. `none` selects unassigned or unplanned for assignee and cycle. Pass the opaque `--cursor` unchanged with the same filters. Continue until `next` is null, even after an empty page. A reset needs a new first page.

## Connect a private child

Use an absolute, verified executable and literal arguments `serve --stdio`. Give it dedicated pipes, a minimal environment and a single workspace. Never let a delegated recipient invoke this trusted channel. A local process with the same OS permissions can open user files independently. No network, login, listener or agent is needed.

1. Before showing editable data, send `{"v":2,"id":"a","method":"hello","params":{"workspace":"UUID","maxMinor":0,"require":["issue.get","issue.update","operation.get","changes.list"]}}` with the real workspace UUID. Match the schema ID and SHA-256 to the exact trusted `contracts/local/v2/schema.json`. Reject a different major, unsupported required method or unexpected incarnation. Never fetch a peer-suggested schema. `formola schema --json` returns the parsed contract. Hash the distributed file bytes.
2. Use UTF-8, one object and a final LF, at most 262,144 bytes including LF and depth 16. Send one command at a time. Use unique alphanumeric request IDs up to 64 bytes. Reconnect before 65,536 frames. Use `timeoutMs` between 1 and 30,000. The default is 5,000. Drain both channels. No diagnostic should become a result. A write with no valid response has an unknown outcome.
3. Subscribe by retaining `changeCursor`, invalidating on a receipt, foreground return, manual refresh and advisory file changes. Coalesce notifications. Request `changes.list` with the saved cursor. Rebuild the view on `cursor_reset`. Recheck `workspace.status` before consequential actions. Keep selection by UUID, drafts and their original revisions across invalidation. Never infer consent from a newer read.
4. To interrupt a pending request send `{"v":2,"id":"b","method":"cancel","params":{"requestId":"a"}}` using the target ID. Read the original response. There is no additional reply. Close stdin and reap on exit. A blocked writer loses the session after five seconds. On a broken channel, retain the operation and inputs, reopen and ask `operation.get` with that op. An absent receipt can race an existing writer. Only retry the identical intent with the same op. Never retry a changed intent automatically.
5. For export, call `workspace.export` with an empty object. Pass the returned job to `job.get` with decimal string ordinals starting at `"0"`. Decode at most 128 KiB per chunk, verify the final `integrity.sha256` and decimal byte count, then atomically publish the chosen file. Use `job.stop` to discard it. An idle job expires after 30 seconds, a transfer after ten minutes. A stopped transfer needs a new snapshot.

### Internal native option

Only the [matching signed parent](../mac/README.md) should select `serve --stdio --device-v1` on its own pipes. The flag selects the interface at launch. It grants no OS permissions. Keep this channel private from delegated clients. Public `serve --stdio` denies device packets and no local v2 method accepts them.

After the same workspace handshake, the parent can send a separate object with exactly `device` equal to 1, unique `id`, `action` and object `input`. It shares the frame, in-flight and response rules above with a 30-second deadline. Actions `draft`, `copy-preview`, `prepare-undo` and `kept` take the same inputs as the standalone trusted commands. `commit` takes only `issue`, `incarnation`, `generation` and `op` for a previously armed draft. Acknowledgment returns the durable receipt and private checkpoint together. On any uncertainty preserve the operation and reconcile the original workspace. See [negative controls and measurements](../../docs/qualification/runs/simplify-hosts.md).

## Recover safely

Use `workspace list` to reconcile a lost creation result and `workspace verify` to check the current store. Keep the database, continuity file and live sidecars under engine control. Use `workspace backup ABSOLUTE_NEW_PATH` for a backup or `workspace export ABSOLUTE_NEW_PATH` for a portable copy. Protect both as plaintext. Import with `workspace restore BACKUP_PATH` or `workspace import EXPORT_PATH`. Each creates a separate workspace. Verify its contents before selecting it. A restored copy has independent identity. It cannot rejoin an encrypted group as an old device. Two commands serve a host that runs encrypted sync, with `--json` only. `workspace register SLOT --workspace UUID` shows a complete store the private worker left in that unused slot, and is safe to repeat. `workspace separate --workspace UUID` keeps a copy that can't follow its group any more as a new workspace in the same place of the list, with every local change and the same person. Close its sessions first. Asking again finishes an interrupted attempt. For the limited earlier fixture format use `workspace migrate-v1 PATH`.

For larger portable copies, use `formola workspace export-archive ABSOLUTE_NEW_PATH --workspace UUID --json` and `formola workspace import-archive ARCHIVE_PATH --json`. The archive profile permits up to 1 GiB in the same sensitive plaintext v2 format. Standard export and import retain their 128 MiB ceiling. Archive export needs an explicit workspace UUID. Import creates a separate identity. Review it before selection. Exports refuse to overwrite an existing destination. A cancelled export job cannot resume from an unconfirmed page. Start a fresh snapshot.

For a registered SQLite layout 1, 2 or 3, stop other clients and identify its UUID with `workspace list`. Run `formola --workspace UUID workspace upgrade ABSOLUTE_NEW_BACKUP_PATH --json`. The CLI uses the selected workspace when the UUID is omitted. It takes an exclusive lease, saves and integrity-checks a private SQLite backup without overwriting a file, migrates in place to layout 4 and reopens for verification. New databases use layout 4 with incremental encrypted pages. Layout 3 remains usable with embedded encrypted state until explicit backup and upgrade. Only the upgraded layout can migrate that state to pages. Keep the plaintext backup safe. If interrupted, check `workspace verify` and inspect the backup before another attempt. Restore into a separate workspace for recovery. Do not replace a live database or its continuity files. The private helper cannot trigger upgrades.

Machine responses contain exactly one result or error. Handle `outcome` before considering a retry. Exit 2 means invalid, limited or unsupported, 3 absent, 4 conflict, stale revision, reused op or cursor reset, 5 denied or read-only, 6 temporary failure or cancellation and 7 incompatibility, exhausted keys, storage or internal failure. Inspect the code and recovery action. A signal, partial frame or unparseable result requires reconciliation for writes.

The source tree includes a runnable helper client in `tests/headless.py`, a direct Rust writer in `crates/formola-store/examples/independent.rs` and a Swift client in `apps/mac`. Use `formola access capabilities --json` without a workspace to inspect the build. The inventory reveals no active grants or workspace contents. Default builds report `disabled` and refuse optional Powers. The qualified local target reports `requires_grant` when compiled with Powers. The verified machine hello supplies the actual methods and scope. The CLI always disables remote access. See `integrations/powers/README.md` for separate opt-in and peer control.

## Evaluate a selected backlog

Use an authorized local JSON selection from **one** repository or Linear workspace. No connection, login, installation or write to the provider is involved. This is a trial in a new workspace. Repeating the final import creates another independent copy. Keep the original file and check the result before deciding whether to switch.

Use one UTF-8 object containing `issues` with 1–100 rows, at most 2 MiB in total. For GitHub the fields match `gh issue list --json number,title,body,state,stateReason,url --jq '{issues: .}'`. The GitHub tool itself uses the network. The example below needs only a local file. For Linear place the selected issue nodes in the same array, using exactly `identifier`, `title`, `description`, `state` with just `type`, and `url`. These are examples for two separate files.

```json
{"issues":[{"number":1,"title":"Example","body":"Details","state":"OPEN","stateReason":null,"url":"https://github.com/example/demo/issues/1"}]}
```

```json
{"issues":[{"identifier":"DEV-1","title":"Example","description":null,"state":{"type":"started"},"url":"https://linear.app/example/issue/DEV-1"}]}
```

```sh
formola workspace evaluate github --json < selected.json
# Inspect the counts, mapping, exclusions and storage notice. Substitute result.review.
formola workspace evaluate github --confirm DIGEST --archive "$PWD/selected.archive" --json < selected.json
# Only when ready to register a separate workspace
formola workspace import-archive "$PWD/selected.archive" --json
```

Use `linear` instead of `github` for the second shape. A digest binds the provider, mapping version and exact bytes including whitespace. It detects a changed selection and does not authenticate its source. The command rejects duplicate keys or issues, unsupported states, extras and mixed sources. GitHub open maps to Todo, completed to Done and not planned to Canceled. Unexplained closures and duplicate resolutions require review outside this command. Linear backlog, unstarted, started, completed and canceled map to Backlog, Todo, In progress, Done and Canceled.

Only titles, plain source URLs and normalized descriptions survive alongside the mapped status. Use standard ASCII GitHub or Linear issue URLs without parameters. Descriptions may be null. The URL prefix counts toward the engine's 8,192-byte body limit. Oversized text stops the operation. No issue truncation, authorship, labels, original keys as local identifiers, time history, permissions, attachments, comments or provider credentials are imported. Treat copied links and text as untrusted. Inspect content for secrets. A source URL can itself reveal a private project name.

Both runs use a temporary private SQLite workspace. Use a protected local temporary volume and archive destination. An abrupt process or machine failure can leave temporary files. The archive contains plaintext. The destination must be a new absolute path. If export completion is unknown, inspect the destination before retrying. Neither run opens the active registry. Verify with [the real CLI test](../../tests/headless.py).

## Saved views

Use `formola capabilities --workspace "$W" --json` to verify `views.sha256` against the digest of [the published schema bytes](../../contracts/local/v2/views.json). Use `formola schema views --json` for the parsed schema. Require `view.list` and `view.put`. Existing `formola issue list` flags and the base schema stay unchanged.

`formola view list --workspace "$W" --json` reads the catalogs and revisions. The other three subcommands take one v2 params object on stdin and emit one ordinary correlated reply. Run these examples in a disposable local workspace. Each new write needs a fresh lowercase UUIDv4 operation ID. Keep the entire command body for retry.

```sh
printf '%s\n' '{"query":"mine","limit":25}' | formola view run --workspace "$W" --json
printf '%s\n' '{"query":{"where":{"any":[{"priority":["urgent","high"]},{"assignee":["me"]}]},"hide":["done","canceled"]}}' | formola view count --workspace "$W" --json
```

For `formola view put --workspace "$W" --json` replace the three placeholders with the current incarnation, current personal revision and fresh operation ID. Use a new view UUID on creation. The definition is the complete editable value.

```json
{"scope":"personal","id":"07000000-0000-4000-8000-000000000001","incarnation":"INCARNATION","expected":"PERSONAL_REVISION","op":"OP","definition":{"name":"Triage","query":{"where":{"all":[{"priority":["urgent","high"]},{"not":{"status":["done","canceled"]}}]},"groupBy":"priority","order":["status","-latestChange"]},"presentation":{"layout":"list","properties":["priority","assignee"],"density":"compact"}}}
```

Pass `{"query":"personal/07000000-0000-4000-8000-000000000001"}` to run or count. To rename, replace the definition using the receipt revision and a new operation. To delete, send `"definition":null`. To share, check `canShare`, preview all fields and submit a new ID with `"scope":"shared"` and `sharedRevision`. Shared definitions and earlier versions can reach every enrolled member. Deletion cannot recall prior copies. See [semantics](../../docs/genesis/views.md) for limits and transfer behavior.

Trusted automation can also use `formola request --json` or local stdio. The four mappings are `view.list`, `view.put`, `issue.list` and `issue.count`, respectively for list, put, run and count. An issue-scoped [machine grant](../../contracts/machine/v1/README.md) cannot access these operations. Never pass workspace authority to a supervised tool.
