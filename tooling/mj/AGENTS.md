# mj

Heavy `just` recipes use `mj --name <key> -- <command>`. The local executor
preserves output, exit codes and signals. It sends wall time, CPU, peak memory,
IO, pressure, kache hits and outcome as a span and OTLP metrics to the devbox
collector for the Builds dashboard (`docker/lgtm/dashboards/builds.json`).
A future cluster executor will implement `core::measurement::Executor` beside
`outbound::process::LocalExecutor`.

## How it works

1. On Linux with user systemd, the outer run uses an unlimited
   `systemd-run --user --scope --unit mj-<key>-<id>` (`src/outbound/scope.rs`).
   Elsewhere it spawns a plain child.
2. The run spawns the command with `TRACEPARENT` (its span) and `MJ_ACTIVE`, so
   an mj inside it is `nested`: a child span, no scope, no metrics.
3. After exit it reads the scope's cgroup files (or `getrusage`) and exports
   within 200 ms (`src/outbound/telemetry.rs`).

## Start here

The crate is split hexagonally: `inbound/` (clap and choosing the mode),
`core/` (the measurement use case, its ports and the report; no IO), and
`outbound/` (process, systemd scope, host readings, kache, telemetry). `main.rs`
only wires them.

- `src/core/measurement.rs`: the run sequence and its ports.
- `src/inbound/dispatch.rs`: scope, plain or nested, and what describes a run.
- `src/core/report.rs`: every span attribute and metric, and the bounded label set.

## Recipes

- Wrap a recipe line: `mj --name <dir>-<recipe> -- <command>`, after any
  `VAR=value` prefix. Names are stable keys (`[a-z0-9._-]`, ≤ 64), never built
  from arguments. Wrap build, check, lint and test commands and `run_local` /
  `stack` (one span for the whole stack session, its processes in the scope),
  not dev servers or one-off tools.
- New metric label: only values from a small fixed set; free text goes on the
  span (`Report::span`).

## Checks

- Run `cargo test` in `tooling/mj` (core tests use fake ports) or `nix build .#checks.x86_64-linux.mj`.
- Local collector check: `OVERRIDE_MJ_COLLECTOR_URL=http://localhost:4318 mj --name x -- true`.

## Gotchas

- Metrics are OTLP delta temporality; Prometheus stores them only with
  `--enable-feature=otlp-native-delta-ingestion` (the `lgtm` compose service sets
  it). Query with `sum_over_time`, not `rate`/`increase`.
- Use `nix develop` for recipes. The shell provides `mj` via `nix/cloud-storage.nix`.
- After a failed export mj skips exporting for 5 minutes (`~/.local/state/mj`)
  and counts drops; the next export that gets through reports them.
- kache counts are the compiles whose workspace root is in the run's
  worktree, so two builds at once in one worktree each count both.
- Pyroscope links filter on `cgroup_path`, which a cgroup-aware profiler must
  set (none feeds the local Pyroscope yet).
