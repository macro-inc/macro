# code_execution_rpc

## What it is

The code execution service's API as gRPC on `crates/platform/http/macro_rpc`:
`proto/code_execution/v1/code_execution.proto` is the wire, `convert.rs` the
one place proto and `code_execution_environment_core` types meet. The service
serves any `Arc<dyn ExecutionEnvironment>` with `server::router` (and
`server::settings()`); the harness holds `client::RemoteEnvironment`, which
implements `ExecutionEnvironment` over the wire. Adding an RPC:
[Typed RPC services](../../../../docs/development/rpc.md).

## Checks

- `just rust-test -p code_execution_rpc` (unit, over-the-wire, and the
  `tests/trace.rs` binary for the cross-wire span parent)

## Gotchas

- Only `agent-harness-service` may call either RPC (`caller.rs`); anything
  else gets a bare `PERMISSION_DENIED`, which the client reports as
  unavailable. The service runs attacker code: never widen the allowlist.
- `RemoteEnvironment` never falls back to anything local. Every transport
  failure, deadline or status without a domain code is
  `StartError::Unavailable` / `CheckError::Unavailable`; only the service's
  `BUSY` and `INVALID_REQUEST` keep their meaning. A `BUSY` is tried once
  more on the next of its channels (lazily connected, used in turn so a
  load balancer spreads one harness over hosts).
- A run's input stream stays open until the client's frames end or drop:
  the service reads a closed input as nothing, never as a cancel. Dropping
  the frames ends the input and resets the stream; the server then cancels
  the run's token and drops its frames (kill and reap). Cancel is the
  `Cancel` input, sent when the caller's token is cancelled.
- When the stream breaks before `Finished`, the client finishes the run
  itself: `Cancelled` if the caller cancelled, `TimedOut` past the deadline,
  else `Failed{Internal}` with "code execution is unavailable; run it again
  shortly".
- Both sides bound a run at its `limits.deadline` plus `RUN_DEADLINE_GRACE`
  (5 s); the server takes the caller's `grpc-timeout` if sooner.
- The token crosses only in `Context.token`; no field here is ever logged
  or put on a span. Spans: `code_execution.service.run` (`run_id`,
  `outcome`, `frames`) and `code_execution.service.check`, children of the
  call's `rpc.server` span, which adopted the caller's `traceparent`.
- Proto fields stay wire compatible: add fields with new numbers, never reuse
  one.
