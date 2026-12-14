# code_execution

Type-checks a TypeScript program, then runs it in a fresh, restricted Deno
process wherever its `ExecutionEnvironment` (`../code_execution_environment/core`)
runs it. `outbound/README.md`: permissions, limits, the program contract. Session auth and execution storage → `crates/ai/code_mode/agent_code_mode`;
SDK bundles and declarations → `crates/ai/code_mode/code_mode_assets`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p code_execution_core -p code_execution_outbound --lib -- --include-ignored` from the repo
  root with Deno available (real-process tests cover permissions and
  cleanup).

## Gotchas

- Cancellation stops the process; it never rolls back API writes already made.
- Every SDK request carries `x-macro-code-execution: 1`, but a program can
  drop it with raw `fetch`: refusals that must hold read the signed claims
  (`macro_authorization::is_program_run`/`is_agent_run`). Only credential-less
  routes (email sign-in, the MCP OAuth broker) rely on the header.
- A POST that only reads must be listed in the generator's `postReads`, or
  dry runs skip it.
- Attended programs are type-checked before taking a process slot; a busy or
  failed checker fails the run, never runs it unchecked. Routine programs are
  checked when saved.
- Runs reach hosts only via their forwarder (`--allow-net` names only it),
  which sets the mark and trace context itself; no direct path, no flag.
- Fill `RunEnvironment::endpoints` with `sdk_endpoints()` (web app origin
  included); without `webAppUrl` the SDK links to prod.
- `DirectLauncher` (in-process Deno) is for local stacks and tests only.
- Timers are banned; blocked node built-ins resolve to
  `outbound/src/deno/unavailable.mjs`. On a `DENO_VERSION` bump run
  `every_node_builtin_but_the_allowed_ones_is_unavailable` and extend
  `NODE_BUILTINS`.
- Keep search concurrency limited (`SEARCHES_IN_FLIGHT`): the search cluster
  queues every user's search behind a program's burst.
- Large attended results are outlined; unattended results are never
  summarized (later routine steps read them whole), so oversize fails the run.
- An early unhandled rejection is reported as the run's error, with the
  warning that started calls may have taken effect.
- `code_execution.process` spans record exit, wall/CPU and RSS from the run's
  `Finished::usage` (direct launcher: `deno/exit.rs`).
- A module's worker (outbound README) has only `net` to its run's proxy. Keep
  secrets out of scratch: module imports can read it.
- Only an `approved_methods` run loads `backstop.mjs` (outbound README); it tells
  program calls from SDK ones by frame file: keep `sdk.mjs`/`bootstrap.mjs`.

## Related

- `crates/ai/code_mode/agent_code_mode/AGENTS.md`, `.agents/rules/sdk.md`
