# firecracker_host_rpc

Role model for `rpc-pattern`; keep it exemplary, change the skill when you change the shape.

## What it is

Macro computers on Firecracker: the host agent's API
(`crates/firecracker_host_api`) as a service. The agent serves it over gRPC
beside REST; the control plane's `FirecrackerFleet` and the
`firecracker-host client` CLI call it through its traits.

## How it works

`proto/firecracker_host/v1/host.proto` is the wire's source of truth;
`build.rs` compiles it with `protox` into a private `generated` module. The
SDK on top speaks only `firecracker_host_api` types: the `HostControl` and
`HostMoves` traits, the server adapters (`server::add_control`,
`server::add_moves`), and `client::HostRpcClient`, which implements both
traits. `convert.rs` is the one place proto and API types meet. The shared
plumbing (errors, deadlines, server, client) is `crates/macro_rpc`'s.

Feature `rest`: `rest::RestHost` implements the traits over the REST
`HostClient`, and `Either` picks one of two implementations at run time.
Both go away with the REST API.

## Start here

- `proto/firecracker_host/v1/host.proto`: the API.
- `src/service.rs`: the traits.
- `src/convert.rs`: proto ↔ API types.
- `src/server.rs`, `src/client.rs`: the two sides.
- `src/errors.rs`: `ErrorCode` ↔ gRPC code + `ErrorInfo` reason.

## Boundaries

- Depends on: `firecracker_host_api`, `macro_rpc`.
- Used by: `services/firecracker_host_service` (`inbound/grpc.rs`, the CLI),
  `hosted_runtimes` (`outbound/firecracker_fleet/transport.rs`).

## Recipes

- Add an RPC: `host.proto` → `convert.rs` (+ round trip and refusal in
  `convert/test.rs`) → the trait in `service.rs` → server adapter → client
  → `rest.rs` and `either.rs` → the agent's `inbound/grpc.rs` → `src/test.rs`
  and the agent's contract test (`inbound/grpc/test.rs`).

## Checks

- `cargo test -p firecracker_host_rpc --features rest`
- `cargo test -p firecracker_host` (the contract test over gRPC)

## Gotchas

- Proto field changes must stay wire compatible: hosts and control planes
  upgrade separately. Add fields with new numbers; never reuse one.
- Exec's request stream ending is a half-close: the program runs on. Input
  out of protocol (malformed, a second start, a frame over 1 MiB) fails the
  call with `INVALID_ARGUMENT`; that, its deadline, the agent stopping, or
  the caller dropping the output ends the call and kills the program.
- `trace_id` of an exec never travels; the agent stamps its own from the
  call's `traceparent`.
