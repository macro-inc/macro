# Typed RPC services

A service built on `crates/platform/http/macro_rpc` is two layers. Its proto and the tonic +
prost code generated from it stay private to the service's crate. Over them a
hand-written SDK speaks only domain types: a service trait, an adapter from the
generated server trait to it, and a client implementing the same trait. Callers
and service code see only the trait. The first service on it is the
Firecracker host agent's (`firecracker_host_rpc`, #12888).

## Add a service

1. `proto/<package>/v1/*.proto`, in a package whose first segment is not a Rust
   keyword (`macro.` is).
2. `build.rs` is `macro_rpc_build::build()` (a build-dependency on
   `macro_rpc_build`): it compiles every proto under `proto/` with `protox`
   (no `protoc`), generates the tonic + prost code and writes the descriptor
   set for reflection. The generated module stays private (`include_proto!`),
   and `include_bytes!(env!("MACRO_RPC_DESCRIPTOR_SET"))` is the set.
3. `convert.rs`: `From` domain → proto, `TryFrom` proto → domain with
   `macro_rpc::convert` (`required!(message.field)`, `required_into!`,
   `narrow!`, `date_time!`, which label a failure with the field's name);
   a round trip and a refusal per message.
4. An `ErrorCodes` impl for the domain's error code, which derives strum's
   `Display`, `IntoStaticStr` and `EnumString` in `SCREAMING_SNAKE_CASE`: its
   string form is the `ErrorInfo` reason, so there is no reason table.
5. The service trait in domain types; the server adapter (`error_status`,
   `invalid_argument`, `caller_deadline` + `bounded` for streams, `Draining` +
   `end_on_drain` for a stream as long as its caller wants) registered with
   `ServerBuilder::add_service` and the descriptor set; the client implementing
   the trait with `unary` and `bidirectional`, marking only idempotent calls
   `Idempotent`.
6. `COMPRESSION` and message limits on both generated sides.
7. In-process tests: `RpcServer::serve_connection` over `tokio::io::duplex`;
   a per-method policy test serves the connection as a given caller with
   `serve_connection_from(io, Some(PeerIdentity::new(...)), ...)`. Tests that watch spans across the wire need a binary of their own (`tests/`):
   tracing caches callsite interest process-wide.

## Transport security

Every connection is mTLS (`client::Credentials`). Firecracker hosts pin
self-signed certificates (`Pinned`). Services inside Macro's network hold
leaves of their environment's private CA (`CaSigned`, `macro_rpc::tls`): the
leaf's URI SAN is the service's identity (`spiffe://macro.com/<env>/<service>`),
the client checks the server's, and the server hands each request the
caller's as a `PeerIdentity` for the service's own per-method policy. Report
the leaf's expiry at startup (`report_certificate_expiry`) and keep the value
it returns for the service's life: dropping it stops the expiry gauge. Behind
a layer-4 load balancer, set `max_connection_age` so connections re-spread.
An aged connection is dropped `max_connection_age_grace` (30 s by default)
after its GOAWAY, streams in flight included, and `bidirectional` does not
reopen a stream: a service with long-lived streams sets the grace to cover
them, or its client reopens (and resumes) a stream the drop ends. Server
shutdown uses the same grace to bound how long a connection can stay open,
including when a client stops reading responses.

## Add an RPC

The proto → `convert.rs` (+ a round trip and a refusal in its tests) → the
service trait → the server adapter → the client → the service's
implementation → an over-the-wire test through the client.
