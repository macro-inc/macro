# agent_harness_rpc

The agent harness service's internal replica-to-replica command-forwarding gRPC
contract on `crates/platform/http/macro_rpc`.
`proto/agent_harness/v1/internal.proto` is the wire; `convert.rs` is the one
place proto and SDK types meet. Callers and the service use the
`CommandForwarding` trait, `server::add_service`, and
`client::AgentHarnessRpcClient`. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p agent_harness_rpc`

## Gotchas

- Replica-to-replica calls dial peer tasks directly over private VPC IPs on TCP
  `:8449` (`DEFAULT_INTERNAL_RPC_PORT`) with mTLS — no NLB or extra ECS target
  group.
- `caller.rs` allows only `agent-harness-service` via `SpiffePolicy` enforced
  by generated `AuthorizedCommandForwarding`. Every other SPIFFE identity or
  missing identity gets bare `PERMISSION_DENIED` (`details_len=0`).
- `ForwardCommand` uses `Idempotency::Once` at the transport layer; domain
  routing retries once on `ErrorCode::NotOwner` after re-reading ownership.
- Internal-only harness commands (`Turn`, `SessionStopped`, `RuntimeCredential`)
  have no `CommandKind` variant and must never cross the wire.
