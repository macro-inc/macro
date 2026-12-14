# code_execution_core

Part of agent code mode: the domain half of bounded JavaScript execution. It decides whether a run is admitted, type-checks it, cancels it, and defines the request, outcome and failure types and the SDK hosts a program reaches. Where programs run is an `Arc<dyn code_execution_environment::ExecutionEnvironment>`: the Deno runtime in `crates/ai/code_mode/code_execution/outbound`, or the code-execution service. Family guide: [`code_execution`](../AGENTS.md).

## Start here

- `src/service.rs`: admission, concurrency limits and cancellation; builds a
  `RunRequest`, pumps the environment's frames into events, and backstops a
  stuck environment 2 s past the deadline or a cancellation.
- `src/ports.rs`: `ProgramExecutor` (implemented by `ExecutionService`).
- `src/endpoints.rs`: `SdkHost` and `sdk_endpoints()`, the SDK hosts every
  host (the harness, the code-execution service) computes the same way.
- `src/models.rs`: `ExecuteRequest`, `RunEnvironment`, `Limits` (and
  `run_limits`), `SDK_IMPORTS`; `Outcome`,
  `ExecutionFailure` and the check types are re-exported from
  `code_execution_environment_core`.
- `src/operations.rs`: the generated operation catalog (labels, routes, read or
  write) and the SDK fingerprint.

## Boundaries

- No process, filesystem or network code. Reading the service URLs
  (`endpoints.rs`) is its only configuration.

## Checks

- `just rust-test -p code_execution_core`
- Tests use `code_execution_environment_core::testing::ScriptedEnvironment`.
- Runtime behaviour is tested in `code_execution_outbound`; see its `AGENTS.md`.
