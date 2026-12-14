# email_service_rpc

The email service's internal API as a gRPC service on
`crates/platform/http/macro_rpc`, built with `macro_rpc_build` codegen
(`Authorized*` server wrappers, typed `*RpcClient` stubs, and generated `Rpc`
method enum). `proto/email_service/v1/internal.proto` is the wire; `convert.rs`
is the one place proto and the `api` types meet. Callers and the service see
only the `RecentMail`, `AgentMailboxes`, `MailAdmin` and `DraftReplies` traits,
the server adapter (`server::add_services`) and `client::EmailRpcClient`.
Adding an RPC: [Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p email_service_rpc`

## Gotchas

- A client crate may not depend on domain crates, so the agent mailbox and
  `mail` admin types here mirror `agent_mailbox_core`'s: email_service and each
  caller convert at their edge. A field added there is added here too.
- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  enforces per-RPC SPIFFE allowlists through `macro_rpc::server::SpiffePolicy`
  over the generated `Rpc` enum; adding an RPC fails compilation until its
  caller allowlist is updated. The Focus worker and the pub/sub workers share
  the email service's Doppler config and so its certificate: they call as
  `EmailService`.
- `AgentMailboxes.Provision`, `MailAdmin.Run`, and `DraftReplies.DraftAhead`
  are not retried (`Idempotency::Once`); reads and `AgentMailboxes.Release` are
  retried while the service is unreachable (`Idempotency::Idempotent`). A
  client deadline longer than 120 s outlives the server's connection-age grace
  and shutdown drain (`email_service::rpc`).
- User ids are email addresses and messages are untrusted mail: no span or
  error records either.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
