# connector_inbound

The axum edge of the connector service over `connector_core::ports::inbound`.
Family guide: [`connector`](../AGENTS.md). Routes, headers and error mapping
are documented in `src/lib.rs`'s crate docs; keep them current.

## API (for the binary)

- `EdgeState::new(service, tokens)`: every port from one `ConnectorService`
  plus `MacroTokens`; public fields, `max_request_bytes` caps a proxied body.
- `ClientMetadata`: the Client ID Metadata Document (no inbound port carries
  it); implemented here for `ConnectorService`.
- `private_router(state)` on the listener only Macro's network reaches;
  `public_router(state)` on the internet-facing one. Build both inside a tokio
  runtime. Never merge them: the private routes must never face the internet.

## Gotchas

- The user comes only from `Authorization: Bearer <Macro token>`. A missing or
  refused token is 401 (`Invalid` body); only `Unavailable` from
  `MacroTokens::verify` is answered as itself.
- The proxy route is a nest so the provider path keeps the caller's encoding;
  `/proxy/` needs its own route (`call_root`).
- A redirect answering a form post is a meta-refresh page, not a 303:
  browsers hold it to the form page's `form-action 'self'`.
- `HostedFlow::callback` answering with a form is `Unavailable`: the callback
  URL names no session to post it back to.
- The CSP allows the one stylesheet (`templates/page.css`) by its sha256;
  a test checks the rendered `<style>` matches.
- Never record the user (an email), tokens, bodies, the callback query or a
  session ID in spans; routes name it `{session_code}` so `url.path` redacts it.
- The housekeeping trigger is not here yet.

## Checks

- `cargo test -p connector_inbound` (in process with `oneshot`; stub ports in
  `src/test.rs`)
