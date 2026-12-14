# outlook_emulator

A stateful fake of the Microsoft Graph mail and calendar APIs and the Microsoft
identity platform, so the Outlook adapter, email and calendar services,
FusionAuth's `microsoft` provider and the Outlook link run without Microsoft
accounts. Gmail is `crates/testing/gmail_emulator`. Design:
`docs/design/outlook-email-support.md`.

## Checks

- `just rust-test -p outlook_emulator`; standalone, `cargo run -p outlook_emulator
  -- --seed <file>` (local stacks run it as a sidecar).

## Gotchas

- Point services at it with `OVERRIDE_MICROSOFT_GRAPH_URL`,
  `OVERRIDE_MICROSOFT_LOGIN_URL` and `OVERRIDE_MICROSOFT_LOGIN_PAGE_URL`; pass
  `--public-url` and `--browser-url` when services and the browser reach it
  at different addresses.
- A new Graph endpoint: a `Route` in `src/fault.rs`, an arm in `src/graph.rs`
  calling `ctx.enter(route)` first, a handler in `src/graph/`, and a test in
  `src/test/` with the real client.
- Responses are Graph's shapes (`src/render.rs`), never `models_email` types.
- Unknown query options, `$filter`/`$expand`/`$select` forms and paths answer
  400: add support rather than loosening this, or new queries pass silently.
- `POST`/`PATCH` without a length answers 411, as Graph does.
- It mirrors Graph quirks: attachment `size` exceeds the file length, written
  subjects cut at 255 characters, paging links stay on the emulator's origin,
  and an owner's read-state change keeps the message's change key and ETag.
- Delete for good as Exchange does: move to `recoverableitemsdeletions` (no
  listing shows it, Graph reads it by id). `DELETE` removes it outright (404).
- Event times take IANA zones only; a Windows zone name is 400.
- Seeds don't create guest copies of a meeting: seed each mailbox's copy with
  the same `iCalUId` and `organizer`.
- Subscriptions need HTTPS notification URLs unless started with
  `--allow-http-notification-urls`.
- ID tokens name Microsoft's issuer (FusionAuth accepts only that) and use the
  real clock; everything else follows the emulator's clock. The signing key is
  generated per emulator; never commit one.
- The authentication-service stand-in (`src/authentication.rs`) implements
  `authentication_service_rpc`'s traits and answers like the real service
  (`NotFound` unknown link, `ReauthorizationRequired` revoked grant);
  `authentication_rpc_server` builds its gRPC server, which the caller serves
  over CA-signed mTLS (`email_e2e` does) at `OVERRIDE_AUTH_SERVICE_RPC_URL`:
  `authentication::authority` issues, under `macro_rpc`'s throwaway
  `test_support` CA per run, the stand-in's leaf and each caller's (`spiffe://macro.com/local/<service>`);
  the server refuses a caller its leaf doesn't allow. The standalone binary
  does not serve it.
- Listen only where told (`127.0.0.1` default); never give it real mail or
  tokens. Wait with `wait_for_notifications`, never sleep loops.
