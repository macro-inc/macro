# connector_client

## What it is

The connector service's private API over HTTP: `ConnectorClient` implements
`Connect`, `Connections` and `Proxy` with reqwest, and `events::verify_delivery`
checks the service's webhook signatures. Macro-agnostic: Macro's integration
and the `connector client` CLI both use it. Family guide:
[`connector`](../connector/AGENTS.md); routes and errors in
`connector_inbound`'s crate docs.

## Scope

- Owns: request building, the `connector-error` mapping, streaming proxy
  bodies, the webhook signature check.
- Not here: minting tokens (`BearerTokens` is the caller's: Macro's KMS
  signer, the CLI's local key → `connector_token`); the service URL (the
  caller passes it).

## Checks

- `cargo test -p connector_client`: unit tests, and `tests/suites.rs`, the
  testkit's `service_suites!` and `caller_suite!` through the client over
  a localhost socket.

## Gotchas

- Proxy paths go byte for byte: a path `url::Url` would rewrite (dot
  segments, raw or encoded; characters it percent-encodes) is refused, since
  the rewritten path can name another route on the service.
- No redirects followed, no decompression, no overall timeout on proxied
  bodies (only `idle_timeout` between reads): the provider's answer streams
  back as sent.
- `tests/suites.rs` runs server and client on their own runtime (a
  `start_paused` case would fire its timeouts while a request waits on the
  socket) and paces the fake vendor's frames (back-to-back frames coalesce
  on a socket). Keep both when adding cases.
