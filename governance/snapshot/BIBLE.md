# the Bible

## Start a change

Read this page at the project's pinned revision, then its local adoption profile and the assigned contract. Confirm the revision, applicable IDs, intended effect and evidence before editing. Read the relevant rows below only when their scope applies. An optional "Amen" carries no authority.

| ID · binding invariant | What to protect and why | Acceptance |
| --- | --- | --- |
| CORE-01 | Start with the human outcome and apply [Journey Before Implementation](chapters/interaction.md#journey-before-implementation) to user-facing features and consequential workflows. Name one owner for each fact. Preserve valid work and make failure recoverable. Two implementations can silently disagree. | H traces a success and an interruption to the same contract. M compares consumers against fixtures. |
| CORE-02 | Use the least authority and information needed. Explain consequential effects, destinations and limits at the choice. A grant cannot be inferred from access. | H inspects the decision surface. M exercises denial and redaction. |
| CORE-03 | Treat language, accessible interaction and delegation as part of correctness. A false success or unreachable action breaks the feature. | H reviews real states and completes the task. M exercises state and focus transitions. |
| CORE-04 | Find an existing solution before adding a capability. Measure the cost of the whole change. Keep unrelated consumers independent. | H records reuse and rejected costs. M checks dependency closure and affected budgets. |
| CORE-05 | Deliver evidence against the governing revision. Never weaken tests, claims or budgets for a pass. | M compares pins, contracts and results. H checks gaps and independently reviews rule changes. |
| TS-01 | Every first-party TypeScript package uses Effect as its architectural foundation. The [TypeScript chapter](chapters/typescript.md) owns the details and evidence. | Applies to tools and adapters too. No language requirement for projects without TypeScript. |

## Find the governing rule

| Task | Additional reading |
| --- | --- |
| Design a boundary, simplify code, persist data or add a dependency | [Engineering](chapters/engineering.md), including [SE-10](chapters/engineering.md#review-the-cost-of-change), and [privacy](chapters/privacy.md) |
| Write, edit, translate, explain a change | [Language and delivery](chapters/language.md) |
| Build an interface or delegate work | [Interaction and AI](chapters/interaction.md), UI-01 to UI-04, UI-08, UI-09 and AI-01 to AI-03 bind outcomes. UI-05 to UI-07 and UI-10 to UI-11 set defaults. Read language and privacy too. |
| Share semantics across hosts or build machine access | [Engineering](chapters/engineering.md) SE-08 and SE-09, [privacy](chapters/privacy.md) and [validation](chapters/validation.md) QA-07 |
| Change Rust or TypeScript | [Rust](chapters/rust.md) or [TypeScript](chapters/typescript.md) |
| Choose tests, tune performance or run CI | [Validation](chapters/validation.md) and the profile's budgets |
| Divide, resume or integrate work, adopt rules | [Agents and revisions](chapters/agents.md) and [AG-05 recovery templates](chapters/agents.md#tracker-template) for substantial work |

## Interpret a rule

GOV-01 (B). Keep the core independently adoptable. Bind each ID to one canonical section. Its scope includes the section's instructions and examples where applicable. Examples illustrate behavior. They confer no authority. The rule's reason and evidence belong alongside it. A heading or table may group related tests under one ID. Preserve IDs through moves. Retire with a dated replacement link and never reuse. Review the diff and run an ID and link check on every revision so a pin has stable meaning.

- B binds all work in scope. A change requires an explicit core revision for a core invariant. Profiles can strengthen these rules.
- D is an adopted default. Deviate in a reviewed profile decision with reason, replacement evidence, owner and revisit condition.
- P is a parameter or provisional selection. Use the declared value within its trial boundary. Confirm it against the named evidence before wider use.
- R is advice. Adopt it when its stated risk applies.

GOV-02 (B). Distinguish adoption from implementation. Rules here govern design now. All product checks are specified until the product records a run. M means a mechanical check can supply evidence. H needs review by someone accountable for the outcome. Record the revision, tool or reviewer role, inputs, observed result and limitations. Block on a failed applicable binding check. Resolve conflicts by authority, then specificity within the allowed scope. Stop the affected operation if safety or compatibility cannot be established. Continue independent work.

In research, P means primary source, X an experiment, I inference, D decision, U unresolved and F deferred. Use these labels in evidence fields separately from rule status. A documented capability does not prove field performance.
