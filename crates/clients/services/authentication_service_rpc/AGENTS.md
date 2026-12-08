# authentication_service_rpc

The authentication service's internal API as a gRPC service on
`crates/platform/http/macro_rpc`, laid out like `firecracker_host_rpc`.
`proto/authentication_service/v1/internal.proto` is the wire; `convert.rs` is
the one place proto and the `api` types meet. Callers and the service see only
the `ProviderTokens`, `AccountLinks` and `AiBilling` traits, the server adapter
(`server::add_services`) and `client::AuthRpcClient`. Browser-facing routes stay
HTTP on the service. Adding an RPC: [Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `cargo test -p authentication_service_rpc`

## Gotchas

- Callers authenticate with mTLS only: no internal key travels. `caller.rs`
  maps a certificate's `spiffe://macro.com/<env>/<service>` SAN to a
  `CallerService` and lists who may make each RPC; a new caller or RPC needs a
  row there.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
- RPCs with replacement-safe effects may use `Idempotency::Idempotent`.
  `RemoveLink` uses `Idempotency::Once` because a reconnect may replace the grant.
- Keep tokens out of spans and logs. `GithubLink` omits its token from
  `Debug`. Never format a Google access token.
- `DeleteGithubLink` deletes only the link id `GetGithubLink` answered, so a
  retry after the user linked again leaves the new link alone.
