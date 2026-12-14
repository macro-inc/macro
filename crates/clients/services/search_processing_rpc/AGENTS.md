# search_processing_rpc

The search processing service's internal backfill API as a gRPC service on
`crates/platform/http/macro_rpc`.
`proto/search_processing/v1/internal.proto` is the wire; `convert.rs` is the
one place proto and domain types meet. Callers and the service see only the
`Backfill` trait, the server adapter (`server::add_service`) and
`client::SearchProcessingRpcClient`. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p search_processing_rpc`

## Gotchas

- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  pairs `CallerService` with an exhaustive `match` over the generated `Rpc`
  enum inside `macro_rpc::server::SpiffePolicy`, enforced by generated
  `AuthorizedBackfill` before any handler runs. Only `slack-import-worker` is
  allowed; adding an RPC to `.proto` fails compilation until its allowlist is
  updated.
- `StartChannelBackfill` uses `Idempotency::Once` because each call starts a
  new job; `GetBackfillJob` uses `Idempotency::Idempotent`.
- `ChannelScope` enforces 1 to 50 non-sentinel channel UUIDs so no caller can
  trigger an unbounded deployment-wide backfill over RPC.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
