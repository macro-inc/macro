# code_execution_outbound

The Deno runtime for code-mode programs: `DenoEnvironment<L: Launcher>` implements `code_execution_environment_core::ExecutionEnvironment`, and a launcher decides where its process runs (`DirectLauncher` in this process, for local stacks and tests). Family guide: [`code_execution`](../AGENTS.md).

## Map

- `deno`: the run's protocol (frames, redaction, audit, dry-run catalog) and type checks.
- `deno/launch`: the launcher seam, `deno_argv`, `runtime_files`, `write_check_types`; `deno/direct`: the in-process launcher.
- `deno/egress`, `deno/module_egress`, `deno/npm_egress`: the SDK forwarder (every run's only way to the hosts), a module's proxy and a sandbox's npm tunnel, on TCP or Unix listeners.

## Gotchas

- A sandbox launcher must keep `runtime_files` and the per-run file names (`main.ts`, `module.ts`, `module_config.json`) in sync with `bootstrap.mjs`; `start` carries only per-run files.
- `Launched::finish` on the normal path: the direct launcher gives a process that closed its streams 250 ms to exit; a killed process that answered still counts as answered.
- Feature `test-support` adds `deno::testing::ChecksOnly` (real checks, runs that all succeed) for callers' tests.

Details: [README.md](README.md).
