# macro_rpc

Role model for the `pattern-rpc` skill; keep it exemplary, change the skill when you change the shape.

What every typed RPC service shares: one error model (`ErrorCodes` → gRPC
code + `ErrorInfo`, `RpcError` on the client), deadlines, conversion helpers,
SPIFFE caller parsing and per-RPC policies (`policy`, re-exported from
`server`), `include_proto!` for generated bindings, and a gRPC server
(`ServerBuilder` → `RpcServer`) and client with mTLS (pinned self-signed
certificates for Firecracker hosts, or leaves of a private CA, `tls`), health,
reflection, limits and tracing. How a service is built on it, and the steps to
add one: [Typed RPC services](../../../../docs/development/rpc.md).

## Gotchas

- A unary deadline covers every attempt. A stream's `grpc-timeout` bounds the
  whole stream, so a long-lived stream sends none; the server's
  `request_timeout` caps only how long a call takes to start answering.
  `caller_deadline` reads the deadline from when the call arrived, and
  `bounded` drops the stream at that deadline even if the client stops reading.
- tonic answers its own timeout `CANCELLED`; the deadline layer answers
  `DEADLINE_EXCEEDED`, and the client reads `CANCELLED` after its own deadline
  as a deadline too.
- No per-connection concurrency limit or load shedding: a caller multiplexes
  every call on one connection. `max_concurrent_streams` bounds a connection;
  a service bounds its own expensive work.
- A stop drains connections: a stream that lasts as long as its caller wants
  should end promptly at `Draining` (`end_on_drain`).
  The server ends its built-in health watches and reflection streams on drain.
  It drops any connection still open after `max_connection_age_grace`
  (30 seconds by default). The same grace applies to aged connections.
- `RpcServer::set_serving` reports a service's readiness on `grpc.health.v1`.
- A bidirectional call's outgoing stream is wrapped `Sync`; tonic's call
  future is not provably `Send` otherwise.
- A CA-signed client checks the server's URI SAN (`server_identity`), never
  the URL's host; leaves need server and client use. A handler reads its
  caller with `PeerIdentity::of`: a leaf with no URI SAN, or several, names
  nobody.
- Enforce caller allowlists via generated `Authorized<Service>` + `SpiffePolicy`
  (no manual per-method `authorize` calls); rejections stay bare
  `PERMISSION_DENIED` (no `ErrorInfo`). `AllowAll` is test-only;
  `PinnedPeerPolicy` is for `pinned_tls` servers only.
- Keep `report_certificate_expiry`'s value for the service's life: dropping
  it stops the expiry gauge.
- Load CA-signed credentials only in `services/**` entry points via
  `tls::InternalRpcCredentials::load` (enforced by ast-grep), inject into
  `crates/**`, and declare the binary under `internal_rpc` in
  `.github/services-config.json`. Use `test-support` for in-memory test CAs.
