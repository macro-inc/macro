# whatsmeow

A faithful 1:1 Rust port of whatsmeow, the Go client for WhatsApp's
linked-device API, from revision `b2b1e71d45e2ff171153b025b5a42f475bb30ef8`:
one module per Go package, one file per Go file. `src/client.rs`'s header
lists the deliberate deviations; `src/signal.rs` is the libsignal boundary
(implemented by `crates/comms/whatsapp/whatsmeow_signal`). Newsletters, calls, status,
business, bots and the SQL store are not ported.

## Gotchas

- Keep Go's logic line by line, even where repo rules prefer otherwise
  (CS-58). Where Go panics, truncates or uses a sentinel, return an error or
  `Option` and say so in the doc comment.
- MPL-2.0 is file-level copyleft (`LICENSE`): keep ported code in these
  crates, and start each ported file with
  `// Ported from whatsmeow <path> (MPL-2.0, Copyright (c) Tulir Asokan)`.
- Test against vectors Go generates at the pinned revision
  (`testdata/generator/README.md`), never hand-written values. Go writes
  attributes in random order and picks random keys and IVs: compare decoded
  nodes (`Vectors::node`), never bytes, and revert vector churn.
- Never connect to WhatsApp servers or media hosts or link a real account in
  tests; use `src/testing.rs` (feature `testing`) over in-memory websockets
  with `#[tokio::test(start_paused = true)]`.
- Never log or put in errors node XML, JIDs, phone numbers, content or keys;
  `errors/test.rs` asserts no JID. Failed spans set `otel.status_code`
  declared `Empty`.
- Methods that spawn reconnecting work return `BoxFuture`, and Go callbacks
  awaited in async code become an enum or trait, or futures stop being
  `Send`.
- `FrameSocket::connect` uses rustls: the binary installs a crypto provider
  first.
- `store::clientpayload` keeps process-wide state like Go; tests use the
  private builders, not the setters, so they don't race.
- A test patch must not set one index twice: Go's `EncodePatch` doesn't look
  for an earlier SET of the same index.
- `no_disconnect_retry`, `media_base_url` and `ClientConfig::dialer` are Macro
  additions for services and tests.

## Checks

- After changing a generator: `go run -ldflags=-checklinkname=0 ./appstate` in
  `testdata/generator`, then `just rust-test -p whatsmeow -p whatsmeow_proto`.

Design: [WhatsApp linked devices](../../../../docs/architecture/whatsapp-linked-devices.md).
