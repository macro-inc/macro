# authentication_service_rpc

The authentication service's internal API as a gRPC service on
`crates/platform/http/macro_rpc`.
`proto/authentication_service/v1/internal.proto` is the wire; `convert.rs` is
the one place proto and the `api` types meet. Callers and the service see only
the `ProviderTokens`, `AccountLinks`, `AiBilling`, and `TeamAgentOperations`
traits, the server adapter (`server::add_services`) and `client::AuthRpcClient`.
Browser-facing routes stay HTTP on the service. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p authentication_service_rpc`

## Gotchas

- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  pairs `CallerService` with an exhaustive `match` over the generated `Rpc`
  enum inside `macro_rpc::server::SpiffePolicy`, enforced by generated
  `Authorized<Service>` wrappers; adding an RPC to `.proto` fails compilation
  until its caller allowlist is updated.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
- RPCs with replacement-safe effects use `Idempotency::Idempotent`.
  `RemoveLink`, `FinishAgentRemoval`, `IssueAgentEnrollment`, and
  `RedeliverAgentEnrollment` use `Idempotency::Once`.
- Keep tokens and enrollment environments out of spans and logs. `GithubLink`,
  `MicrosoftAccessToken`, and `AgentEnrollment` omit secrets from `Debug`, and
  `AgentEnrollment` zeroizes its environment values on drop. Never format a
  Google access token.
- `DeleteGithubLink` deletes only the link id `GetGithubLink` answered, so a
  retry after the user linked again leaves the new link alone.
