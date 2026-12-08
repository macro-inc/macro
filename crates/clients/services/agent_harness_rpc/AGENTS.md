# agent_harness_rpc

The agent harness service's internal API as a gRPC service on
`crates/platform/http/macro_rpc`, laid out like `authentication_service_rpc`.
`proto/agent_harness/v1/internal.proto` is the wire; `convert.rs` is the one
place proto and the `api` types meet. Callers and the harness see only the
`AgentRepos` and `OwnedEntities` traits, the server adapter
(`server::add_services`) and `client::HarnessRpcClient`. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `cargo test -p agent_harness_rpc`

## Gotchas

- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  maps a certificate's `spiffe://macro.com/<env>/<service>` SAN to a
  `CallerService` and lists who may make each RPC; a new caller or RPC needs
  a row there. Policy is per service: processes that share a Doppler project
  share its leaf and identity.
- A client crate depends on no domain crate, so the `api` types are this
  crate's own; the harness maps them to `agent_git_core` and the session,
  routine and connector domains, which validate what only they know (voice
  model shape, repo token format) and answer `InvalidRequest`.
- Proto fields stay wire compatible: add fields with new numbers, never
  reuse one.
- `CreateRepo` rotates the repo token and uses `Idempotency::Once`. The other
  RPCs use `Idempotency::Idempotent` and can be retried on transport failure.
- `RepoToken` is a secret and redacts `Debug`; the generated messages that
  carry it (`CreateRepoResponse`, `EnsureRepoRequest`) do not, so never
  format them.
- The operator-only brain migration reads (`agent_git` CLI) stay on HTTP.
