# Authorize the peer independently

18 December 2026 · MA-01 to MA-03 · [Proposed device profile](../access.md). These are design inputs and a laboratory observation. No Formola network service exists.

## Which boundary can carry the request?

| Route | Capability and constraint | Decision |
| --- | --- | --- |
| Direct embedding or private child | No GUI or network needed. Same-user callers can often read files directly. | Keep local v2 for trusted programs. Restrict a delegate through separate descriptors and a checked grant. |
| MCP | [Stdio and Streamable HTTP](https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/22b2c1a040990fbc07743a758002a72a278d3c33/docs/specification/2025-11-25/basic/transports.mdx) describe delivery and HTTP origin defenses. [Cancellation](https://raw.githubusercontent.com/modelcontextprotocol/modelcontextprotocol/22b2c1a040990fbc07743a758002a72a278d3c33/docs/specification/2025-11-25/basic/utilities/cancellation.mdx) is a notification with races. A client may still receive a result. | Choose local tools for [OpenCode and peers](opencode.md). A general HTTP server adds identity, browser, consent and operational work. No remote MCP claim. |
| Narrow direct connection | A reachable, awake endpoint can disclose the selected fields and own the local transaction. Mutual TLS authenticates key possession. Neither a private network nor a valid chain identifies which issue a peer may see. | Trial a dedicated private-network adapter. Map the verified certificate to one live grant. Prefer explicit unavailability to forwarding via an opaque relay. |
| General remote shell or hosted execution | A login may confer arbitrary command or filesystem authority. A gateway would need a second authorizer and either a live forwarding endpoint or trusted readable storage. | Exclude both from the product grant. Keep publishing and synchronization separate. No new hosted budget or recovery key. |

A [gRPC deadline](https://raw.githubusercontent.com/grpc/grpc/master/doc/statuscodes.md) can expire after a state change. The [HTTP semantics specification](https://raw.githubusercontent.com/httpwg/http-core/main/rfc9110.xml) limits automatic retries of non-idempotent operations. These precedents (observed source SHA-256 prefixes `98d827f87849` and `22797e1c392d`) motivate application receipts even on a different transport. Stop means close admission and reconcile outstanding effects. Verify the actual target.

## Inspect one candidate

Consider upstream [rustls](https://index.crates.io/ru/st/rustls) 0.23.49, [released crate](https://static.crates.io/crates/rustls/rustls-0.23.49.crate), SHA-256 `4f50569e424c72a5b49c9f321ca3ecde65f8eb362d4e4c97d651575eb6bec11f` matched registry, VCS `b2228364e2f5165f81be82d9d1e8f871a22cf190`, Rust 1.71 minimum, Apache-2.0 OR ISC OR MIT. Inspected package sources. Default features include logging and TLS 1.2. Trial defaults off, `std` and `aws_lc_rs` with explicit provider and TLS 1.3 only, in an optional device build. Audit aws-lc-rs, native aws-lc-sys build and binaries, webpki, root handling, notices, target and store-key integration before adopting. No new engine dependency.

- `src/server/builder.rs` offers `with_client_cert_verifier`. The constructed configuration disables early data but allows two TLS 1.3 tickets. Set ticket count to zero and disable client and server resumption. `src/server/server_conn.rs` warns about sharing session state across different authentication policies. Never reuse configuration or tickets from sync or another grant.
- `src/webpki/client_verifier.rs` supports revocation lists. Supply and verify current operator evidence in both directions, including issuer scope and expiry. Check the agreed SHA-256 of the complete leaf DER after chain validation. Refuse unavailable revocation information or key access. An offline peer cannot require the product to skip verification.

## Reproduce the distinction

Disposable Linux test, Python 3.12.14 `ssl` with OpenSSL 3.5.8 and OpenSSL CLI 3.5.7. Generate a one-day P-256 test CA and three distinct signed keys with matching DNS SANs under `.invalid`, one serverAuth and two clientAuth. Pass bytes between fresh `SSLContext.wrap_bio` pairs in memory, only that CA, TLS 1.3, CERT_REQUIRED both ways, client hostname checks on, zero server tickets. Complete both handshakes and check no session reuse. Hash the server's DER peer certificate. Repeat with the first peer, then substitute the second, omit the certificate and change the server name. No sockets or retained keys.

Both clients completed. The repeated fingerprint matched and the second differed. The missing client failed with `PEER_DID_NOT_RETURN_A_CERTIFICATE`, the wrong server name with `CERTIFICATE_VERIFY_FAILED`. A grant scoped to the first fingerprint must reject the second even though TLS accepted it. This measured certificate behavior only. W10 still owes Rust target builds, real trust-store and revocation tests, application authorization, timing, isolation, cancellation and receipt tests under [gate M](../work.md).
