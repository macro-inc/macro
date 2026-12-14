# document_storage_rpc

The document storage service's internal cleanup and search APIs as gRPC
services on `crates/platform/http/macro_rpc`.
`proto/document_storage/v1/internal.proto` is the wire; `convert/` is the one
place proto and domain types meet. Callers and the service see only the
`Cleanup` and `Search` traits, the server adapter (`server::add_services`), and
`client::DocumentStorageRpcClient`. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p document_storage_rpc`

## Gotchas

- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  pairs `CallerService` with an exhaustive `match` over the generated `Rpc`
  enum inside `macro_rpc::server::SpiffePolicy`, enforced by generated
  `AuthorizedCleanup` and `AuthorizedSearch` before any handler runs.
  `Cleanup` allows only `authentication-service`; `Search` allows only
  `agent-harness-service` (DSS ChannelBot runs search in-process). Adding an
  RPC to `.proto` fails compilation until its allowlist is updated.
- `DeleteUserItems`, `DeleteTeamPasswords`, `SearchUnified`, and
  `SearchChannelNames` use `Idempotency::Idempotent`; `PurgeOwnedEntity` and
  `InitializeStarterDocs` use `Idempotency::Once`.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
