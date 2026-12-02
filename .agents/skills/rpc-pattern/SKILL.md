---
name: rpc-pattern
description: How one Rust service calls another here: a proto-defined service in its own `<name>_rpc` crate, generated tonic/prost code kept private, a hand-written SDK in domain types used by both sides, and the shared plumbing in `macro_rpc`. Load before adding or changing an internal service-to-service call or stream, an `/internal/*` route, or a `*_service_client` crate.
---

# RPC pattern

An internal call between two Rust services is an RPC, not a hand-written HTTP
route. Each service has its own `<name>_rpc` crate with two layers:
1. A `.proto`, which is the wire contract, and the tonic/prost code generated from it. Both stay private to the crate.
2. A small hand-written SDK over them that speaks only the domain's own types.

The server and the client both use that SDK. `macro_rpc` holds everything
that is the same for every service: errors, deadlines, mTLS, health,
reflection, compression, tracing and the drain on shutdown. gRPC is the first
transport, not the contract: callers see traits and newtypes, never `tonic` or
`prost`.

## Role model

`crates/firecracker_host_rpc`, on top of `crates/macro_rpc` (PR #12888).
It is the model because it is the full shape for a real service:
- proto, private generated code, conversions, a service trait and a server adapter;
- a client that implements the same trait;
- a bidirectional stream (Exec);
- a contract test that exercises the real service over gRPC;
- a rollout that runs gRPC beside REST.

Don't copy its `rest.rs` / `either.rs` (`rest` feature) or
`hosted_runtimes`' `firecracker_fleet/transport.rs`. They exist only while the
REST API is being retired, and a new service has no REST API to retire.

## Today vs. new calls

- **Today:**
  - About 25 hand-written `reqwest` clients call `/internal/*` routes with
    `x-internal-auth-key`, through the `*_service_client` crates
    ([http-pattern](../http-pattern/SKILL.md)).
  - Each one repeats the route, the auth header and the status mapping.
  - Some duplicate their structs, and utoipa doesn't cover them.
  - Ad hoc request/reply also runs over Redis pub/sub and line protocols on
    unix sockets.
- **New Rust-to-Rust request/response or stream:** use an `<name>_rpc` crate
  on `macro_rpc`. Don't add a new `/internal/*` route or `reqwest` client.
  When you touch an existing `/internal/*` caller, migrate it the way #12888
  did: gRPC beside the old route, a logged switch, then delete the old route.
- **Not RPC:**
  - Fire-and-forget work and commands go on a queue
    ([queues-pattern](../queues-pattern/SKILL.md)).
  - Facts other services react to are Kafka events.
  - Anything the browser, SDK or MCP calls stays HTTP
    ([http-pattern](../http-pattern/SKILL.md)).

## How we do it

- **Crate.** `crates/<name>_rpc` contains:
  - `proto/<name>/v1/<name>.proto`. The package must not start with `macro`,
    because that is a Rust keyword and prost would write `r#macro`.
  - `build.rs`, which runs `protox` (no `protoc` binary) and then
    `tonic_prost_build`, and writes the descriptor set for reflection.
  - A private `generated` module.
- **SDK.**
  - `service.rs`: the trait or traits, in domain types.
  - `convert.rs`: the only place proto and domain types meet.
  - `server.rs`: the `add_*` adapters, generated server → trait.
  - `client.rs`: a client that implements the same trait.
  - `errors.rs`: the domain `ErrorCode` ↔ a gRPC code plus a `google.rpc.ErrorInfo` reason.
- **Conversions.**
  - Build full struct literals, so the compiler catches a dropped field.
  - Proto3 has no required fields, so check them with `macro_rpc::convert::required`.
  - Use `enumeration` for enums, so an unknown value is refused, and `narrow`
    for integer widths.
  - A bad message is answered with `INVALID_ARGUMENT` (`error::invalid_argument`).
- **Server.**
  - Build with `macro_rpc::server::ServerBuilder`, then `RpcServer::serve_tls`
    on the service's `TaskTracker`.
  - Set message limits and `macro_rpc::COMPRESSION` on each generated service.
  - Mark a stream that lasts as long as its caller wants with `end_on_drain`,
    so a shutdown never waits on it.
- **Client.**
  - `macro_rpc::client::channel` gives a pinned-certificate mTLS channel, and
    `traced` adds `traceparent` and the `rpc.client` span.
  - Mark each method's `Idempotency`; only idempotent calls are retried.
  - Every call carries a deadline.
- **Evolution.** Hosts and callers deploy separately:
  - Only add fields, each under a new number.
  - Never reuse or renumber a field.
  - Bump to `v2` only for a real break, and serve both until callers move.

## Rules

- Trace context on every hop, plus spans at boundaries:
  [observability rule](../../rules/observability.md) and
  [observability-pattern](../observability-pattern/SKILL.md). `macro_rpc`
  already does both; don't add a second layer.
- Addresses come from `macro_service_urls`, never from an env var: see
  [config-pattern](../config-pattern/SKILL.md).
- The domain and adapter split follows [hex-pattern](../hex-pattern/SKILL.md).
  The RPC server is an inbound adapter, and the client is an outbound adapter
  that implements a domain port.
- No silent fallback to the old transport. A failing RPC fails.

## Gotchas

- A server past the deadline may answer `CANCELLED`. `macro_rpc::error::RpcError`
  maps that to `DeadlineExceeded` when the caller's own deadline has passed.
- A connection lost after the request was sent is also `UNAVAILABLE`, so a
  retried call may run twice. Retry only idempotent calls.
- `cargo shear` can't see generated code. List `prost-types` / `tonic-prost`
  under `[package.metadata.cargo-shear] ignored`, with a comment.
- After any `Cargo.toml` change, run `just hakari` and `cargo x deps`.
- A new port needs both the NixOS firewall and the infra firewall. The infra
  change is a separate deploy.

## Test

- `convert/test.rs`: a round trip plus a refusal for every message.
- `src/test.rs`: the client against the server adapter over a real in-process
  gRPC server, with a fake trait implementation.
- The serving service gets a contract test over gRPC
  (`services/firecracker_host/src/inbound/grpc/test.rs`).
- `macro_rpc` has its own tests for deadlines, errors and drain. Don't
  re-test them per service.
