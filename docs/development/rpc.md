# Typed RPC services

A service built on `crates/platform/http/macro_rpc` is two layers. Its proto and the tonic +
prost code generated from it stay private to the service's crate. Over them a
hand-written SDK speaks only domain types: a service trait, an adapter from the
generated server trait to it, and a client implementing the same trait. Callers
and service code see only the trait. `crates/clients/services/firecracker_host_rpc` is the
reference service.

## Add a service

1. `proto/<package>/v1/*.proto`, in a package whose first segment is not a Rust
   keyword (`macro.` is).
2. `build.rs` with `protox` + `tonic_prost_build` (no `protoc`), writing the
   descriptor set for reflection; the generated module stays private.
3. `convert.rs`: `From` domain → proto, `TryFrom` proto → domain with
   `macro_rpc::convert`; a round trip and a refusal per message.
4. An `ErrorCodes` impl for the domain's error code.
5. The service trait in domain types; the server adapter (`error_status`,
   `invalid_argument`, `caller_deadline` + `bounded` for streams, `Draining` +
   `end_on_drain` for a stream as long as its caller wants) registered with
   `ServerBuilder::add_service` and the descriptor set; the client implementing
   the trait with `unary` and `bidirectional`, marking only idempotent calls
   `Idempotent`.
6. `COMPRESSION` and message limits on both generated sides.
7. In-process tests: `RpcServer::serve_connection` over `tokio::io::duplex`.
   Tests that watch spans across the wire need a binary of their own (`tests/`):
   tracing caches callsite interest process-wide.

## Add an RPC to the host API

`host.proto` → `convert.rs` (+ round trip and refusal in `convert/test.rs`) →
the trait in `service.rs` → server adapter → client → the agent's
`inbound/grpc.rs` → `src/test.rs` and the agent's contract test
(`services/firecracker_host_service/src/inbound/grpc/test.rs`).
