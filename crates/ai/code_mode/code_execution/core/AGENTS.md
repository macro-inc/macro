# code_execution_core

Part of agent code mode: the domain half of bounded JavaScript execution. It decides whether a run is admitted, cancels it, and defines the request, outcome and failure types plus the ports a runner implements. The Deno runner is `crates/ai/code_mode/code_execution/outbound`. Family guide: [`code_execution`](../AGENTS.md).

## Start here

- `src/service.rs`: admission, concurrency limits and cancellation.
- `src/ports.rs`: `ProgramExecutor` (implemented by `ExecutionService`), and
  the `CodeRunner` and `ProgramChecker` ports the Deno runner implements.
- `src/models.rs`: `ExecuteRequest`, `RunEnvironment`, `Limits`, `Outcome`.
- `src/operations.rs`: the generated operation catalog (labels, routes, read or
  write) and the SDK fingerprint.

## Boundaries

  declarations. No process, filesystem or network code.

## Checks

- `cargo test -p code_execution_core`
- Runner behaviour is tested in `code_execution_outbound`; see its `AGENTS.md`.
