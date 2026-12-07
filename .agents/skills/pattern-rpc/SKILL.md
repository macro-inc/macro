---
name: pattern-rpc
description: How one Rust service calls another here: a proto-defined service in its own `<name>_rpc` crate, generated tonic/prost code kept private, a hand-written SDK in domain types used by both sides, and the shared plumbing in `macro_rpc`. Load before adding or changing an internal service-to-service call or stream, an `/internal/*` route, or a `*_service_client` crate.
---

# RPC pattern

An internal call between two Rust services is an RPC, not a hand-written HTTP
route. Each service has its own `<name>_rpc` crate with two layers:
1. A `.proto`, which is the wire contract, and the tonic/prost code generated from it. Both stay private to the crate.
2. A small hand-written SDK over them that speaks only the domain's own types.

The server and the client both use that SDK. `macro_rpc` holds everything
that is the same for every service: errors, deadlines, mTLS, caller identity,
health, reflection, compression, tracing and the drain on shutdown;
`macro_rpc_build` is every service's build script. gRPC is the first
transport, not the contract: callers see traits and newtypes, never `tonic` or
`prost`.

The step-by-step recipe (add a service, add an RPC) is
[Typed RPC services](../../../docs/development/rpc.md). This skill is the
convention around it.

## Role model

`crates/clients/services/firecracker_host_rpc`, on top of
`crates/platform/http/macro_rpc`. It is the model because it is the full
shape for a real service:
- proto, private generated code, conversions, a service trait and a server adapter;
- a client that implements the same trait;
- a bidirectional stream (Exec);
- a contract test that exercises the real service over gRPC.

It replaced the host's REST API in one cutover, with no REST fallback.

## Today vs. new calls

- **Today:**
  - About 25 hand-written `reqwest` clients call `/internal/*` routes with
    `x-internal-auth-key`, through the `*_service_client` crates.
  - Each one repeats the route, the auth header and the status mapping.
  - Some duplicate their structs, and utoipa doesn't cover them.
  - Ad hoc request/reply also runs over Redis pub/sub and line protocols on
    unix sockets.
- **New Rust-to-Rust request/response or stream:** use an `<name>_rpc` crate
  on `macro_rpc`. Don't add a new `/internal/*` route or `reqwest` client.
  When you touch an existing `/internal/*` caller, migrate it the way the
  host agent did: replace the route with gRPC in one change and delete the
  old client. The server must be deployed before its callers.
- **Not RPC:**
  - Fire-and-forget work and commands go on a queue (`sqs_worker`,
    `crates/platform/events/macro_queues`).
  - Facts other services react to are Kafka events.
  - Anything the browser, SDK or MCP calls stays HTTP.

## How we do it

- **Crate.** `crates/clients/services/<name>_rpc` contains:
  - `proto/<name>/v1/<name>.proto`. The package must not start with `macro`,
    because that is a Rust keyword and prost would write `r#macro`.
  - `build.rs`: `macro_rpc_build::build()`, nothing else.
  - A private `generated` module (`include_proto!`), and its descriptor set
    as `include_bytes!(env!("MACRO_RPC_DESCRIPTOR_SET"))`.
- **SDK.**
  - `service.rs`: the trait or traits, in domain types.
  - `convert.rs`: the only place proto and domain types meet.
  - `server.rs`: the `add_*` adapters, generated server → trait.
  - `client.rs`: a client that implements the same trait.
  - `errors.rs`: an `ErrorCodes` impl that maps the domain `ErrorCode` to a
    gRPC code (an exhaustive match). The code derives strum `Display`,
    `IntoStaticStr` and `EnumString` in `SCREAMING_SNAKE_CASE`, which is its
    `google.rpc.ErrorInfo` reason: no reason tables.
- **Conversions.**
  - Build full struct literals, so the compiler catches a dropped field.
  - Proto3 has no required fields, so check them with `required!(message.field)`
    (or `required_into!`; `narrow!` and `date_time!` likewise), which labels a
    failure with the field's name.
  - Use `enumeration` for enums, so an unknown value is refused, and `narrow`
    for integer widths.
  - A bad message is answered with `INVALID_ARGUMENT` (`error::invalid_argument`).
- **Server.**
  - Build with `macro_rpc::server::ServerBuilder`, then `RpcServer::serve_tls`
    on the service's `TaskTracker`.
  - Set message limits and `macro_rpc::COMPRESSION` on each generated service.
  - Mark a stream that lasts as long as its caller wants with `end_on_drain`,
    so a shutdown never waits on it.
  - A service inside Macro's network authorizes each method by its caller's
    `PeerIdentity` (the client leaf's URI SAN), with its own exhaustive
    policy.
- **Client.**
  - `macro_rpc::client::channel` over `Credentials::Pinned` (Firecracker
    hosts) or `Credentials::CaSigned` (services, checking the server's URI
    SAN), then `traced` for `traceparent` and the `rpc.client` span.
  - Mark each method's `Idempotency`; only idempotent calls are retried.
  - Every call carries a deadline.
- **Evolution.** Servers and callers deploy separately:
  - Only add fields, each under a new number.
  - Never reuse or renumber a field.
  - Bump to `v2` only for a real break, and serve both until callers move.

## Rules

- Trace context on every hop, plus spans at boundaries
  ([observability rule](../../rules/observability.md)). `macro_rpc` already
  does both; don't add a second layer.
- Addresses come from `service_urls`, never from an env var
  ([config rule](../../rules/config-and-service-urls.md)).
- The domain and adapter split is hexagonal: the RPC server is an inbound
  adapter, and the client is an outbound adapter that implements a domain
  port.
- No silent fallback to the old transport. A failing RPC fails.

## Gotchas

- A server past the deadline may answer `CANCELLED`. `macro_rpc::error::RpcError`
  maps that to `DeadlineExceeded` when the caller's own deadline has passed.
- A connection lost after the request was sent is also `UNAVAILABLE`, so a
  retried call may run twice. Retry only idempotent calls.
- `cargo shear` can't see generated code. List `prost`, `prost-types` and `tonic-prost`
  under `[package.metadata.cargo-shear] ignored`, with a comment.
- After any `Cargo.toml` change, run `cargo x deps`.
- A new port needs both the NixOS firewall and the infra firewall. The infra
  change is a separate deploy.

## Test

- `convert/test.rs`: a round trip plus a refusal for every message.
- `errors/test.rs`: every code's reason round trip and an unknown reason.
- `src/test.rs`: the client against the server adapter over a real in-process
  gRPC server, with a fake trait implementation.
- The serving service gets a contract test over gRPC
  (`services/firecracker_host_service/src/inbound/grpc/test.rs`).
- `macro_rpc` has its own tests for deadlines, errors, TLS and drain. Don't
  re-test them per service.
