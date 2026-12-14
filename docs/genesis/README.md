# Formola

Keep track of work on the device in front of you. Open the issue list, enter a title, then find, edit or finish the issue without an account. This is the intended experience. Genesis produced research and specifications only.

This profile adopts [the Bible 2.0.0](../../governance/snapshot/BIBLE.md) without exceptions. The [adoption record](../../governance/README.md) identifies the exact upstream commit. Formola maintains this profile in its own repository. The intended domain is `formo.la`. Ownership, availability and registration are unverified.

## Start here

- For a first implementation, use [work packages W0 to W4](work.md), [the process and dependency map](architecture.md), [local contract](contract.md) and [local model](storage.md).
- For interaction review, open the [static comparison](study.html), [task walkthrough](design.md) and [language and recovery matrix](language.md).
- For decisions and scope, see [alternatives and release gates](decisions.md), [performance budgets](budgets.md), [evidence and coverage](genesis.md).
- For later capabilities, read [replication and trust](replication.md), [hosting and cost](hosting.md) or [extensions and privacy](extensions.md).

## Keep the product small

| ID | Commitment and reason | Acceptance |
| --- | --- | --- |
| F-01 B | Keep Formola general-purpose, compact and accessible. Technical setup cannot precede ordinary work. | H complete the community hall scenario without developer terminology. M offline and small-window checks. |
| F-02 B | Provide a Rust library, scriptable CLI, interactive TUI, independent native client and engine, useful offline browser client and public client contract. Preserve an agent path independent of any AI vendor. | M common command fixtures and direct embedding. H demonstrate each task on its intended surface before claiming availability. |
| F-03 B | Local operation stands alone. Offer optional, on-demand end-to-end encrypted hosted sync completely free to users. Capacity can limit admission. No paid feature tier. | M prove full local flow during outage. H review [SY-08](replication.md) evidence and operating capacity before launch. |
| F-04 B | Open source the product and document extension interfaces. Keep extras removable and private by default. | H review source distribution, notices, build instructions and rights. M test a clean build and operation without any integration. |
| F-05 D | Plan MIT OR Apache-2.0 for first-party code, subject to rights review before distribution. Permissive options reduce embedding friction. | M audit resolved inputs and artifacts. H confirm grants, bundled notices and terms for each platform. No license or publication action is implied by this proposal. |
| F-06 B | Apply TS-01 to every first-party TypeScript package. Use Rust by default for systems code. Use cf for the selected Cloudflare workflow. Keep tooling out of user runtimes. | M inspect feature closures, approved runners and release jobs. H trace behavior and portability. |

The competitive hypothesis is that people who find Linear too busy may value quieter capture and review. Borrow the emphasis on fast retrieval. From Notion take only relevant flexibility, beginning with labels and filtering. Evaluate named views later. Omit database builders, arbitrary formulas, AI prompts on every row, plugins by default and an enterprise role system. Software projects can add Git context deliberately.

[Research on product fit](research/engines.md) supports testing this position. It establishes neither a migration trend nor a speed advantage. Use neutral language and a real demonstration if launch work is authorized later. No launch claims here.

## Assign the first proof

A contract owner and a validation owner should establish W0 together. On the first successful slice, a new issue survives a disconnected restart, an external client can close it conditionally, a stale edit is rejected with the draft intact and an interactive terminal shows the same result. Desktop is the primary intended human experience. The terminal is the shortest first test of a complete independent interaction loop. Other surfaces stay on the delivery path.
