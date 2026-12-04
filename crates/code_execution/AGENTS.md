# code_execution

Type-checks a bounded TypeScript program against the SDK, then runs it in a
fresh, restricted Deno process. `README.md` has permissions, limits and the
program contract. Session auth and execution storage → `crates/agent_code_mode`;
SDK bundles and declarations → `crates/code_mode_assets`.

## Checks

- `cargo test -p code_execution --lib -- --include-ignored` from the repo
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
- `Egress::Proxied` runs reach hosts only via the loopback forwarder
  (`--allow-net` names only it), which sets the mark and trace context itself
  and follows no redirects; gated by the fail-closed
  `enable-code-execution-egress-proxy` flag.
- Fill `RunEnvironment::endpoints` (including the web app origin) from
  `macro_service_urls`; without `webAppUrl` the SDK links to prod.
- Timers are banned; blocked node built-ins resolve to
  `src/outbound/deno/unavailable.mjs`. On a `DENO_VERSION` bump run
  `every_node_builtin_but_the_allowed_ones_is_unavailable` and extend
  `NODE_BUILTINS`.
- Keep search concurrency limited (`SEARCHES_IN_FLIGHT`): the search cluster
  queues every user's search behind a program's burst.
- Large attended results are outlined; unattended results are never
  summarized (later routine steps read them whole), so oversize fails the run.
- An early unhandled rejection is reported as the run's error, with the
  warning that started calls may have taken effect.
- `code_execution.process` spans record exit, wall/CPU time and peak RSS
  (`src/outbound/deno/exit.rs`).
- A run with a module (`ExecuteRequest::module`, README "A program with a
  module") starts a Deno worker with only `net` to the run's module proxy,
  which refuses Macro's hosts and non-public addresses; keep the worker's
  permissions all off, the main realm's revoke of the proxy address, the
  frame key and the plain-data copy (`plain.mjs`) in place. A run without a
  module must stay byte-for-byte as before (`--no-npm`, no worker options).
- Never put anything secret in a run's scratch directory: a module's static
  imports load with its read grant before the worker's permissions apply.

## Related

- `crates/agent_code_mode/AGENTS.md`, `.agents/rules/sdk.md`
