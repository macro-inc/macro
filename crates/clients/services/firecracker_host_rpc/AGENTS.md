# firecracker_host_rpc

Role model for the `pattern-rpc` skill; keep it exemplary, change the skill when you change the shape.

The Firecracker host agent's only API: `crates/clients/services/firecracker_host_api` as a gRPC
service on `crates/platform/http/macro_rpc`. `proto/firecracker_host/v1/host.proto` is the
wire; `convert.rs` is the one place proto and API types meet. The SDK speaks
only API types: the `HostControl` and `HostMoves` traits, the server adapters
(`server::add_control`, `add_moves`, `report_ready`) used by
`services/firecracker_host_service`, and `client::HostRpcClient`, used by
`hosted_runtimes`' `FirecrackerFleet` and `firecracker-host client`. Adding an
RPC: [Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `cargo test -p firecracker_host` (the agent's contract test over gRPC)

## Gotchas

- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
- Exec's request stream ending is a half-close: the program runs on. Input out
  of protocol (malformed, a second start, a frame over 1 MiB) fails the call
  with `INVALID_ARGUMENT`; that, its deadline, the agent stopping, or the
  caller dropping the output ends the call and kills the program.
- `trace_id` of an exec never travels; the agent stamps its own from the
  call's `traceparent`.
