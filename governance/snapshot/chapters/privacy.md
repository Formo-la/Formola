# Limit access to data

| ID | Scope and reason | Required evidence |
| --- | --- | --- |
| PRIV-01 B | Before a new data flow, specify fields, purpose, legal or operational basis, source, recipient, retention, deletion, failure and who can initiate it. Default to local work and minimum grants when possible. Access for one purpose does not confer another. | H traces device, process, provider and backup copies. M checks denied access and absence of undeclared destinations. |
| PRIV-02 B | Separate service operation from optional feedback and diagnostics. Collect optional data only after specific consent. Disable at source, remove pending copies and explain existing remote retention. Denial must preserve core use. | M compares network and disk on first use, denial, withdrawal and offline operation. H evaluates the choice in plain language. |
| PRIV-03 B | Use closed field types, strict bounds and allowlists before serialization. Exclude secrets, paths, content, free text and persistent identifiers unless independently justified for a necessary flow. Even counts can identify people in small groups. | M rejects extra keys and exercises redaction across failures, logs, metrics and screenshots. H reviews correlation by time, identifiers and rare combinations. |
| PRIV-04 B | Declare trusted endpoints and what each protection covers. Use established protocols and maintained implementations. Specify enrollment, key custody, recovery and revocation limits before claiming confidentiality. | H independent design and implementation review. M runs applicable vectors, denial, state loss and recovery tests. Keep unsupported claims out of releases. |
| PRIV-05 D | Reference secrets through protected stores. Keep them out of commands, inherited environments, source examples, routine diagnostics, build artifacts and public fixtures. Plan removal and rotation. | M checks sanitized fixtures and output. H verifies who can retrieve a reference and how revoked access fails. |

## Trace machine access

Apply PRIV-01 and PRIV-04 separately to the transport, endpoint process, acting principal, authority and onward recipient. Connection credentials can authenticate a peer. Access to data or permission to use a tool requires a scoped decision. Record the effective capability ceiling at each hop. Keep content, secrets and replayable credentials out of routine evidence. Invalidate pending work on revocation and disclose any committed or uncertain effect through a separately authorized read. Verify offline, expired, misdirected and interrupted requests against [SE-09](engineering.md).

## Review a consent surface

Show the proposed action, destination and fields before the grant. Name any persistence, cost and irreversible disclosure. Offer a reduced scope where practical. For example, "Send the error code and app version to support? The report excludes your document. Preview report." Use that copy only if the serialized report proves it. Check the failure path too.

Under PRIV-01 and PRIV-04, trace the application's handoff separately from a supplied tool's ambient access. An application grant limits mediated operations. A process may independently read files, use credentials or contact other services under its operating privileges. Disclose that boundary before launch. Enforce and test any promised isolation separately. Withhold execution when a required boundary cannot be established. Recheck the [delegation grant](interaction.md) after changes.

Review optional diagnostics separately. An analytics outage should never convert a successful edit into an error.
