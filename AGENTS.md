# Work on Formola

Use the Bible 5.0.0 at `564905ad50e8e2f30082acab28e4683526551183` with [the Formola profile](docs/genesis/README.md) at the approved project commit. Check the [lock and offline snapshot](governance/README.md). Read [BIBLE.md](governance/snapshot/BIBLE.md) and the relevant rules and contract. Start substantial work from the [project tracker](docs/qualification/resume.md). Apply SE-10 to the cost of changing and verifying a real operation. Record the revision, applicable IDs, intended outcome, owned paths and evidence before substantive work.

- Edit project research and decisions under `docs/genesis/`. Submit shared changes to the upstream Bible. Treat `governance/snapshot/` as read-only. Its AGENTS file concerns authors of the upstream repository.
- Preserve unrelated edits. Use isolated checkouts for independent writers. Coordinate shared contracts, pin updates and integration with one owner.
- Every first-party TypeScript package must use Effect. Rust owns domain rules. [Work packages](docs/genesis/work.md) describe later implementation and do not authorize it.
- Check affected links, review privacy and document actual verification. Do not call a proposed product check a passing result.

The systems implementation is authorized separately from Genesis. Only non-visual systems, local testing and private source publication are in scope. Reserve production interfaces for the interface owner. Never deploy, expose a public endpoint, use real data or configure a live integration in these checks. Run `python3 tools/check.py` before changes.

Start from `genesis-v3.0.0` or its reviewed successor. Consult the [parity register](docs/genesis/parity.md), [design authority and limits](docs/genesis/genesis.md), [outstanding canvas work](docs/genesis/handoff.md) and [claims gates](docs/genesis/claims.md). Use the [foundation trace](docs/genesis/foundation.md) for changed authority. Require ARC-06 and QA-07, gate R before a product shell and gate M for delegated access. The separate systems assignment covers W0 and subsequent non-visual packages. A headless integration check permits independent systems work. It leaves the original UI gates open. The site is a design target. Publishing documentation grants no authority to change the canvas, release software, publish marketing, send user data or open enrollment.
