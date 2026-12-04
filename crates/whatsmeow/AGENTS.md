# whatsmeow

## What it is

A faithful 1:1 Rust port of [whatsmeow](https://github.com/tulir/whatsmeow),
the Go client for WhatsApp's linked-device API, from revision
`b2b1e71d45e2ff171153b025b5a42f475bb30ef8`. Newsletters, calls, status,
business, bots, Messenger/Instagram and the SQL store are not ported (the
Postgres store is `crates/whatsapp_store_pg`).

## Start here

- `src/lib.rs`: module map; one module per Go package, one file per Go file.
- `src/client.rs`: `Client`; its header lists the deliberate deviations from
  Go. Other top-level files add `impl Client` blocks for their Go files.
- `src/signal.rs`: the libsignal boundary; read before porting anything that
  encrypts, decrypts or signs.
- `src/testing.rs`: the fake WhatsApp server and fake Signal (feature
  `testing`), for client and service tests.
- `src/telemetry.rs`: Macro's spans around the ported logic.
- `testdata/generator/README.md`: how Go produces the test vectors.

## Boundaries

- `crates/whatsmeow_signal` implements the `src/signal.rs` traits with
  Signal's AGPL libsignal; protobufs come from `crates/whatsmeow_proto`.
- `SendRequestExtra::no_disconnect_retry`, `ClientConfig::media_base_url` and
  `ClientConfig::dialer` are Macro additions for services and tests.

## Recipes

- Port a Go file: package `<pkg>` → module `<pkg>` with `::` separators,
  `<pkg>/<file>.go` → `src/<pkg>/<file>.rs`, `FuncName` → `func_name`;
  top-level Go files map to `src/<file>.rs`. Start it with the MPL-2.0 header line
  `// Ported from whatsmeow <path> (MPL-2.0, Copyright (c) Tulir Asokan)`.
- Keep Go's logic line by line, even where repo rules prefer otherwise
  (CS-58). Where Go panics, truncates or uses a sentinel, return an error or
  `Option` and say so in the doc comment.
- Test against vectors from Go at the pinned revision, not hand-written
  values: the generators write `testdata/`, read by `src/vectors.rs`.

## Checks

- `cargo test -p whatsmeow -p whatsmeow_proto`
- After changing a generator: `go run -ldflags=-checklinkname=0 ./appstate`
  in `testdata/generator`, then the tests.

## Gotchas

- MPL-2.0 is file-level copyleft (`LICENSE`): keep ported code in these
  crates. Keep Signal's SPDX headers and `NOTICE` in `crates/whatsmeow_signal`.
- Never connect to WhatsApp servers or media hosts or link a real account in
  tests; use `src/testing.rs` over in-memory websockets with
  `#[tokio::test(start_paused = true)]`.
- Never log or put in error messages node XML, JIDs, phone numbers, content
  or keys; `errors/test.rs` asserts no JID. Spans record kinds, counts and
  outcomes, and failed spans set `otel.status_code` declared `Empty`.
- Go writes node attributes in random map order, picks random media keys and
  IVs: compare decoded nodes (`Vectors::node`) and decode encoded patches,
  never bytes. Revert vector files whose only change is that churn.
- Methods that spawn reconnecting work return `BoxFuture`
  (`Client::auto_reconnect`), and Go callbacks awaited in async code become an
  enum or trait (`appstate::PreviousValueMacs`), or futures stop being `Send`.
- `FrameSocket::connect` uses rustls: the binary installs a crypto provider
  first.
- `store::clientpayload` keeps process-wide state like Go; tests use the
  private builders, not the setters, so they don't race.
- A test patch must not set one index twice: Go's `EncodePatch` doesn't look
  for an earlier SET of the same index.

## Related

- [WhatsApp linked devices](../../docs/architecture/whatsapp-linked-devices.md)
- `crates/whatsmeow_proto/AGENTS.md`, `crates/whatsmeow_signal/AGENTS.md`
