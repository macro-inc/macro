# macro_rpc

Role model for `rpc-pattern`; keep it exemplary, change the skill when you change the shape.

## What it is

What every typed RPC service shares, whatever its transport: one error
model, deadlines, conversion helpers, and a gRPC server and client with
pinned mTLS, health, reflection, limits and tracing. First used by the
Firecracker host agent (`crates/firecracker_host_rpc`).

## How it works

A service is two layers. Its proto and the tonic + prost code generated from
it stay private to the service's crate. Over them its hand-written SDK speaks
only domain types: a service trait, an adapter from the generated server
trait to it, and a client implementing the same trait. Callers and service
code see only the trait. This crate is everything else.

## Start here

- `src/error.rs`: `ErrorCodes` (one impl per service, on a marker type)
  maps a domain code to a gRPC code plus an `ErrorInfo` reason; clients get
  `RpcError`.
- `src/deadline.rs`: `grpc-timeout`, the server's deadline layer, `bounded`
  for a stream's whole-call deadline.
- `src/server.rs`: `ServerBuilder` → `RpcServer::serve_tls` (accept loop
  on the caller's `TaskTracker`) or `serve_connection` (tests);
  `RpcServer::set_serving` reports a service's readiness on
  `grpc.health.v1`.
- `src/client.rs`: `channel` (pinned mTLS), `unary`, `bidirectional`.
- `src/telemetry.rs`: `rpc.server` / `rpc.client` spans, `traceparent`.

## Recipes

- Add a service (see `crates/firecracker_host_rpc` for every step):
  1. `proto/<package>/v1/*.proto`; a package whose first segment is not a
     Rust keyword (`macro.` is).
  2. `build.rs` with `protox` + `tonic_prost_build` (no `protoc`), writing
     the descriptor set for reflection; the generated module stays private.
  3. `convert.rs`: `From` domain → proto, `TryFrom` proto → domain with
     this crate's `convert` helpers; a round trip and a refusal per message.
  4. An `ErrorCodes` impl for the domain's error code.
  5. The service trait in domain types; the server adapter
     (`error_status`, `invalid_argument`, `caller_deadline` + `bounded` for
     streams, `Draining` + `end_on_drain` for a stream as long as its
     caller wants) registered with `ServerBuilder::add_service` and the
     descriptor set; the client implementing the trait with `unary` and
     `bidirectional`, marking only idempotent calls `Idempotent`.
  6. Apply `COMPRESSION` and message limits on both generated sides.
  7. In-process tests: `RpcServer::serve_connection` over
     `tokio::io::duplex`.

## Checks

- `cargo test -p macro_rpc`

## Gotchas

- A unary deadline covers every attempt. A stream's `grpc-timeout` bounds
  the whole stream, so a long-lived stream sends none; the server's
  `request_timeout` caps only how long a call takes to start answering.
- tonic answers its own timeout `CANCELLED`; this crate's deadline layer
  answers `DEADLINE_EXCEEDED`, and the client reads `CANCELLED` after its
  own deadline as a deadline too.
- No per-connection concurrency limit or load shedding: a caller
  multiplexes every call on one connection, so a limit would refuse its
  short calls behind its long ones. `max_concurrent_streams` bounds a
  connection; a service bounds its own expensive work.
- A stop drains connections: calls in flight finish, so a stream that lasts
  as long as its caller wants must end at `Draining` (`end_on_drain`), or
  the stop waits on it.
- A bidirectional call's outgoing stream is wrapped `Sync`; tonic's call
  future is not provably `Send` otherwise.
- Tests that watch spans across the wire need a binary of their own
  (`tests/`): tracing caches callsite interest process-wide, so other tests
  running at the same time disable the spans for a thread-local subscriber.
