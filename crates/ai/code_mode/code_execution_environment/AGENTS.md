# code_execution_environment

## What it is

Where code-mode programs run, as a port and its adapters:

- `core` (`code_execution_environment_core`): the `ExecutionEnvironment`
  port (`run` streams `Frame`s, `check` type-checks) and its wire-friendly
  types, plus `testing::ScriptedEnvironment` (feature `test-support`), the
  fake callers' tests use. `code_execution_core` and every call site
  (sessions' `ExecuteCode`, the public MCP, routine steps) hold only
  `Arc<dyn ExecutionEnvironment>`.
- `outbound` (`code_execution_environment_outbound`): what a composition
  root picks with `connect(Placement)`: `Remote` (the code execution
  service, bubblewrap sandboxes, over `code_execution_rpc`'s mTLS client) or
  `InProcess` (`code_execution_outbound`'s Deno on its direct launcher,
  local stacks and tests only); `testing::ChecksOnly` for hosts' tests.
- No `inbound`: the service serves the port with `code_execution_rpc::server`
  (the wire crate keeps proto, client and server together,
  [Typed RPC services](../../../../docs/development/rpc.md)).

## Scope

- Owns: the port, `RunRequest`/`RunLimits`/`Frame`/`Finished`,
  `CheckRequest`, the outcome types core re-exports (`Outcome`,
  `ExecutionFailure`, ...), and the choice of placement.
- Not here: admission, deadlines' policy, SDK types (SDK concepts appear
  only as opaque runtime inputs), the operation catalog → `code_execution/core`;
  the Deno runtime → `code_execution/outbound`; bwrap, seccomp, cgroups →
  `code_execution_sandbox`; the wire → `code_execution_rpc`.

## Checks

- `just rust-test -p code_execution_environment_core -p code_execution_environment_outbound`

## Gotchas

- Keep `core` free of `code_mode_assets`, `sdk_catalog`, tokio runtime and
  host types: every implementation, a remote one included, depends on it.
- Every type must cross a wire: no `Instant`, channels or closures. Deadlines
  are durations left, trace context comes from the current span.
- `RunToken`'s `Debug` hides it and `RunContext` is not `Serialize`; read the
  token only with `expose()` where it is handed to the program.
- A run's stream ends in exactly one `Frame::Finished`, after its processes are
  reaped; a dropped stream kills the run and sends none.
- Only composition roots depend on `outbound`; nothing there falls back from
  `Remote` to running a program in the host process.
