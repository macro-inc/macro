# macro_rpc

Role model for `rpc-pattern`; keep it exemplary, change the skill when you change the shape.

What every typed RPC service shares: one error model (`ErrorCodes` → gRPC
code + `ErrorInfo`, `RpcError` on the client), deadlines, conversion helpers,
and a gRPC server (`ServerBuilder` → `RpcServer`) and client with pinned mTLS,
health, reflection, limits and tracing. How a service is built on it, and the
steps to add one: [Typed RPC services](../../../../docs/development/rpc.md).

## Gotchas

- A unary deadline covers every attempt. A stream's `grpc-timeout` bounds the
  whole stream, so a long-lived stream sends none; the server's
  `request_timeout` caps only how long a call takes to start answering.
- tonic answers its own timeout `CANCELLED`; the deadline layer answers
  `DEADLINE_EXCEEDED`, and the client reads `CANCELLED` after its own deadline
  as a deadline too.
- No per-connection concurrency limit or load shedding: a caller multiplexes
  every call on one connection. `max_concurrent_streams` bounds a connection;
  a service bounds its own expensive work.
- A stop drains connections: a stream that lasts as long as its caller wants
  must end at `Draining` (`end_on_drain`), or the stop waits on it.
- `RpcServer::set_serving` reports a service's readiness on `grpc.health.v1`.
- A bidirectional call's outgoing stream is wrapped `Sync`; tonic's call
  future is not provably `Send` otherwise.
